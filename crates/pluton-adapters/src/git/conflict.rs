//! Un archivo en conflicto por trozos. Se parte de los tres lados del índice, no de lo que haya en el disco, con los
//! temporales propios; al guardar se comprueba que nada haya cambiado.

use std::fmt::Write as _;
use std::fs::{self, DirBuilder};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use pluton_domain::git::names::MAX_CONFLICT;
use pluton_domain::git::tools::{ConflictBlock, ConflictPiece};
use pluton_domain::git::{ConflictFile, GitProblem, GitResult, Operation};
use pluton_domain::mask;
use sha2::{Digest, Sha256};

use super::act::{marked_text, refused};
use super::guard::{MAX_READ, read_small, read_text, same_shape, write_whole};
use super::read::one_line;
use super::{Call, GitCli};
use crate::github::secret_file;

/// Lo que hay de un archivo sin resolver: `[base, nuestro, suyo]` con modo y sha.
type Stages = [Option<(String, String)>; 3];

/// Una carpeta temporal propia, solo de la persona; se borra al soltarla.
pub(super) struct Scratch(pub(super) PathBuf);

impl Scratch {
    pub(super) fn new() -> GitResult<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder = std::env::temp_dir().join(format!(
            "pluton-scratch-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::remove_dir_all(&folder).ok();
        DirBuilder::new()
            .mode(0o700)
            .create(&folder)
            .map_err(|_| GitProblem::Failed)?;
        Ok(Self(folder))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// La marca más larga que ya haya a principio de línea, para que las propias no se confundan.
fn marker_size(contents: &[&str]) -> usize {
    contents
        .iter()
        .flat_map(|content| content.lines())
        .map(|line| {
            let first = line.chars().next().unwrap_or(' ');
            if matches!(first, '<' | '>' | '|' | '=') {
                line.chars().take_while(|&c| c == first).count()
            } else {
                0
            }
        })
        .max()
        .unwrap_or(0)
        .saturating_add(32)
}

fn without_eol(text: &mut String) {
    if text.ends_with('\n') {
        text.pop();
        if text.ends_with('\r') {
            text.pop();
        }
    }
}

/// Parte la salida de `merge-file --diff3`; `None` si las marcas no cuadran.
fn pieces(merged: &str, size: usize) -> Option<Vec<ConflictPiece>> {
    let mark = |line: &str, sign: char| {
        let head = line.chars().take_while(|&c| c == sign).count();
        head == size && matches!(line.as_bytes().get(size), None | Some(b' ' | b'\r' | b'\n'))
    };
    let mut found = Vec::new();
    let mut same = String::new();
    let (mut current, mut base, mut incoming) = (String::new(), String::new(), String::new());
    let mut part = 0;
    for line in merged.split_inclusive('\n') {
        match part {
            0 if mark(line, '<') => {
                if !same.is_empty() {
                    found.push(ConflictPiece::Same {
                        text: std::mem::take(&mut same),
                    });
                }
                part = 1;
            }
            0 => same.push_str(line),
            1 if mark(line, '|') => part = 2,
            1 => current.push_str(line),
            2 if mark(line, '=') => part = 3,
            2 => base.push_str(line),
            _ if mark(line, '>') => {
                let base = std::mem::take(&mut base);
                found.push(ConflictPiece::Conflict {
                    current: std::mem::take(&mut current),
                    base: (!base.is_empty()).then_some(base),
                    incoming: std::mem::take(&mut incoming),
                });
                part = 0;
            }
            _ => incoming.push_str(line),
        }
    }
    if !same.is_empty() {
        found.push(ConflictPiece::Same { text: same });
    }
    (part == 0).then_some(found)
}

fn has_credential(pieces: &[ConflictPiece]) -> bool {
    let leaks = |text: &str| text.lines().any(mask::known_credential);
    pieces.iter().any(|piece| match piece {
        ConflictPiece::Same { text } => leaks(text),
        ConflictPiece::Conflict {
            current,
            base,
            incoming,
        } => leaks(current) || base.as_deref().is_some_and(leaks) || leaks(incoming),
    })
}

impl GitCli {
    fn stages(&self, repo: &Path, path: &str) -> GitResult<Stages> {
        let listed = self.read(Call::new(repo, ["ls-files", "-u", "-z"]).paths([path]))?;
        let mut stages: Stages = [None, None, None];
        for record in listed.stdout.split(|&byte| byte == 0) {
            let record = String::from_utf8_lossy(record);
            let Some((meta, name)) = record.split_once('\t') else {
                continue;
            };
            if name != path {
                continue;
            }
            let mut parts = meta.split(' ');
            if let (Some(mode), Some(sha), Some(stage)) = (parts.next(), parts.next(), parts.next())
                && let Ok(stage @ 1..=3) = stage.parse::<usize>()
            {
                stages[stage - 1] = Some((mode.to_owned(), sha.to_owned()));
            }
        }
        if stages.iter().all(Option::is_none) {
            return refused(GitProblem::Changed);
        }
        Ok(stages)
    }

    /// Cambia si lo hace cualquiera de los tres lados o lo que hay en el disco.
    fn version(repo: &Path, path: &str, stages: &Stages) -> String {
        let mut hash = Sha256::new();
        for stage in stages {
            hash.update(stage.as_ref().map_or("-", |(_, sha)| sha.as_str()));
            hash.update([0]);
        }
        match read_small(&repo.join(path), MAX_READ) {
            Some(bytes) => hash.update(bytes),
            None => hash.update([0, 1]),
        }
        let mut version = String::with_capacity(32);
        for byte in hash.finalize().iter().take(16) {
            // Escribir en un `String` no falla.
            write!(version, "{byte:02x}").ok();
        }
        version
    }

    /// Un commit con su título, para saber de dónde sale un lado.
    fn describe(&self, repo: &Path, revision: &str) -> Option<String> {
        let args = ["log", "-1", "--format=%h %s", revision, "--"];
        let output = self.look(Call::new(repo, args)).ok()?;
        output.ok().then(|| one_line(&output.line()))
    }

    /// `(la persona, lo que llega)`.
    fn labels(&self, repo: &Path) -> GitResult<(String, String)> {
        let branch = self.current_branch(repo)?.map(|name| mask::path(&name));
        let here = || branch.clone().or_else(|| self.describe(repo, "HEAD"));
        let (current, incoming) = match Self::operation(repo) {
            // Al recolocar, lo propio es lo que se está aplicando, y lo que llega, la base.
            Some(Operation::Rebase) => {
                let name = Self::git_dir(repo).map(|dir| {
                    read_text(&dir.join("rebase-merge/head-name"), 4096)
                        .trim()
                        .trim_start_matches("refs/heads/")
                        .to_owned()
                });
                let name = name
                    .filter(|name| !name.is_empty() && name != "detached HEAD")
                    .map(|name| mask::path(&name));
                (
                    name.or_else(|| self.describe(repo, "REBASE_HEAD")),
                    self.describe(repo, "HEAD"),
                )
            }
            Some(Operation::Merge) => (here(), self.describe(repo, "MERGE_HEAD")),
            Some(Operation::CherryPick) => (here(), self.describe(repo, "CHERRY_PICK_HEAD")),
            Some(Operation::Revert) => (here(), self.describe(repo, "REVERT_HEAD")),
            None => (here(), None),
        };
        Ok((
            current.unwrap_or_else(|| "HEAD".to_owned()),
            incoming.unwrap_or_else(|| "Cambios que llegan".to_owned()),
        ))
    }

    /// Junta los tres contenidos (lo propio, la base y lo que llega) con marcas que no se confundan.
    fn merge_sides(&self, contents: &[String]) -> GitResult<Vec<ConflictPiece>> {
        let size = marker_size(&[&contents[0], &contents[1], &contents[2]]);
        let scratch = Scratch::new()?;
        for (name, content) in ["current", "base", "incoming"].iter().zip(contents) {
            fs::write(scratch.0.join(name), content).map_err(|_| GitProblem::Failed)?;
        }
        let marker = format!("--marker-size={size}");
        let args = [
            "merge-file",
            "-p",
            "--diff3",
            &marker,
            "-L",
            "current",
            "-L",
            "base",
            "-L",
            "incoming",
            "current",
            "base",
            "incoming",
        ];
        let merged = self.look(Call::new(&scratch.0, args).cap(MAX_CONFLICT * 4))?;
        // Sale con el número de conflictos.
        if !merged.code.is_some_and(|code| (0..128).contains(&code)) || merged.truncated {
            return Err(self.failure(&merged));
        }
        let text = String::from_utf8(merged.stdout).map_err(|_| GitProblem::Failed)?;
        let mut found = pieces(&text, size).ok_or(GitProblem::Failed)?;
        // `merge-file` pone el salto que falta antes de cada marca: al final del archivo se quita otra vez.
        if let Some(ConflictPiece::Conflict {
            current,
            base,
            incoming,
        }) = found.last_mut()
        {
            let ends_open = |content: &str| !content.ends_with('\n');
            if ends_open(&contents[0]) {
                without_eol(current);
            }
            if let Some(base) = base
                && ends_open(&contents[1])
            {
                without_eol(base);
            }
            if ends_open(&contents[2]) {
                without_eol(incoming);
            }
        }
        Ok(found)
    }

    /// Si en el disco se guarda de otra forma (cifrado, LFS, otra codificación): escribir el texto tal cual lo estropearía.
    fn converted(&self, repo: &Path, path: &str) -> GitResult<bool> {
        let args = ["check-attr", "-z", "filter", "working-tree-encoding"];
        let found = self.read(Call::new(repo, args).paths([path]))?;
        // `ruta\0atributo\0valor\0`.
        let fields: Vec<&[u8]> = found.stdout.split(|&byte| byte == 0).collect();
        Ok(fields
            .as_chunks::<3>()
            .0
            .iter()
            .any(|[_, _, value]| !matches!(*value, b"unspecified" | b"unset")))
    }

    /// Los trozos, o por qué no se puede arreglar aquí.
    fn conflict_pieces(
        &self,
        repo: &Path,
        path: &str,
        stages: &Stages,
    ) -> GitResult<Result<Vec<ConflictPiece>, ConflictBlock>> {
        if secret_file(path) {
            return Ok(Err(ConflictBlock::Sensitive));
        }
        let [base, ours, theirs] = stages;
        let (Some(ours), Some(theirs)) = (ours, theirs) else {
            return Ok(Err(ConflictBlock::Deleted));
        };
        let plain = |mode: &str| matches!(mode, "100644" | "100755");
        let target = repo.join(path);
        let odd = target
            .symlink_metadata()
            .is_ok_and(|found| !found.is_file());
        if odd
            || !same_shape(repo, path)
            || !Self::inside(repo, path)
            || ![Some(ours), Some(theirs), base.as_ref()]
                .into_iter()
                .flatten()
                .all(|(mode, _)| plain(mode))
        {
            return Ok(Err(ConflictBlock::Special));
        }
        if self.converted(repo, path)? {
            return Ok(Err(ConflictBlock::Special));
        }
        if target
            .metadata()
            .is_ok_and(|found| found.len() > MAX_CONFLICT as u64)
        {
            return Ok(Err(ConflictBlock::TooBig));
        }
        // Lo de la persona primero: al recolocar, git lo llama «suyo».
        let rebasing = Self::operation(repo) == Some(Operation::Rebase);
        let (current, incoming) = if rebasing {
            (theirs, ours)
        } else {
            (ours, theirs)
        };
        let mut contents = Vec::new();
        for side in [Some(current), base.as_ref(), Some(incoming)] {
            let Some((_, sha)) = side else {
                contents.push(String::new());
                continue;
            };
            let size = self.read(Call::new(repo, ["cat-file", "-s", sha]))?;
            if size
                .line()
                .parse::<usize>()
                .map_or(true, |size| size > MAX_CONFLICT)
            {
                return Ok(Err(ConflictBlock::TooBig));
            }
            let blob = self.read(Call::new(repo, ["cat-file", "blob", sha]))?;
            if blob.stdout.contains(&0) {
                return Ok(Err(ConflictBlock::Binary));
            }
            let Ok(text) = String::from_utf8(blob.stdout) else {
                return Ok(Err(ConflictBlock::Encoding));
            };
            contents.push(text);
        }
        let found = self.merge_sides(&contents)?;
        if has_credential(&found) {
            return Ok(Err(ConflictBlock::Sensitive));
        }
        Ok(Ok(found))
    }

    pub(super) fn read_conflict(&self, repo: &Path, path: &str) -> GitResult<ConflictFile> {
        let stages = self.stages(repo, path)?;
        let (current_label, incoming_label) = self.labels(repo)?;
        let (pieces, block) = match self.conflict_pieces(repo, path, &stages)? {
            Ok(pieces) => (pieces, None),
            Err(block) => (Vec::new(), Some(block)),
        };
        Ok(ConflictFile {
            path: path.to_owned(),
            version: Self::version(repo, path, &stages),
            pieces,
            current_label,
            incoming_label,
            block,
        })
    }

    pub(super) fn save_conflict(
        &self,
        repo: &Path,
        path: &str,
        version: &str,
        text: &str,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        // Antes que nada: lo que otro programa guarde desde aquí se nota al final.
        let target = repo.join(path);
        let before = read_small(&target, MAX_READ);
        let stages = self.stages(repo, path)?;
        if Self::version(repo, path, &stages) != version {
            return refused(GitProblem::Changed);
        }
        if self.conflict_pieces(repo, path, &stages)?.is_err() {
            return refused(GitProblem::NotPossible);
        }
        if marked_text(text.as_bytes()) {
            return refused(GitProblem::Conflicts);
        }
        // Un cuadro de texto convierte CRLF en LF: se devuelve lo que tenía el archivo.
        let windows = before.as_deref().is_some_and(|bytes| {
            let lines = bytes.split_inclusive(|&byte| byte == b'\n');
            let lines = lines.filter(|line| line.ends_with(b"\n")).count();
            lines > 0 && bytes.windows(2).filter(|pair| pair == b"\r\n").count() == lines
        });
        let content = if windows && !text.contains("\r\n") {
            text.replace('\n', "\r\n")
        } else {
            text.to_owned()
        };
        if before.is_some() {
            // Lo que hubiera a mano queda en los objetos de git.
            let file = format!("./{path}");
            let args = ["hash-object", "-w", "--no-filters", "--", &file];
            self.write(Call::new(repo, args).cancel(cancel))?;
        }
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder).map_err(|_| GitProblem::Failed)?;
        }
        let runs = stages.iter().flatten().any(|(mode, _)| mode == "100755");
        write_whole(
            &target,
            before.as_deref(),
            content.as_bytes(),
            if runs { 0o755 } else { 0o644 },
        )?;
        self.apply_to(repo, ["add"], [path], cancel)
    }
}

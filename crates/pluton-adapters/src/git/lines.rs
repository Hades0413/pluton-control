//! Bloques y líneas sueltas: se construye el contenido aquí, en la posición exacta y con los bytes de git (no el texto
//! tapado). Nunca se busca el texto en otro sitio.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use pluton_domain::git::parse;
use pluton_domain::git::{Area, FileState, GitFile, GitProblem, GitResult};

use super::act::refused;
use super::guard::{read_small, same_shape, write_whole};
use super::read::hunk_id;
use super::{Call, GitCli, MAX_OUTPUT, RepoConfig};

/// Una línea de un bloque con su signo; sin salto si es la última de un archivo que no lo tiene.
struct Line<'a> {
    sign: u8,
    text: &'a [u8],
}

/// Un bloque de un parche: dónde empieza en cada lado y sus líneas.
struct Hunk<'a> {
    old_start: usize,
    new_start: usize,
    lines: Vec<Line<'a>>,
}

impl<'a> Hunk<'a> {
    fn side(&self, without: u8) -> Vec<&'a [u8]> {
        self.lines
            .iter()
            .filter(|line| line.sign != without)
            .map(|line| line.text)
            .collect()
    }

    fn before(&self) -> Vec<&'a [u8]> {
        self.side(b'+')
    }

    fn after(&self) -> Vec<&'a [u8]> {
        self.side(b'-')
    }
}

/// `-a[,b]`: inicio y recuento.
fn range(text: &str) -> Option<(usize, usize)> {
    let (start, count) = text
        .get(1..)?
        .split_once(',')
        .unwrap_or((text.get(1..)?, "1"));
    Some((start.parse().ok()?, count.parse().ok()?))
}

fn read_hunk(bytes: &[u8]) -> Option<Hunk<'_>> {
    let mut all = bytes.split_inclusive(|&byte| byte == b'\n');
    let head = String::from_utf8_lossy(all.next()?);
    let mut parts = head.split(' ').skip(1);
    let (old_start, old_count) = range(parts.next()?)?;
    let (new_start, new_count) = range(parts.next()?)?;
    let mut lines: Vec<Line<'_>> = Vec::new();
    for line in all {
        let (&sign, text) = line.split_first()?;
        if sign == b'\\' {
            // «Sin salto al final»: se lo quita a la línea de antes.
            let last = lines.last_mut()?;
            last.text = last.text.strip_suffix(b"\n").unwrap_or(last.text);
            continue;
        }
        lines.push(Line { sign, text });
    }
    let hunk = Hunk {
        old_start,
        new_start,
        lines,
    };
    (hunk.before().len() == old_count && hunk.after().len() == new_count).then_some(hunk)
}

/// `content` con `from` cambiado por `to` justo en la línea `start`; `None` si allí no está `from`. Sin buscar en
/// ningún otro sitio: en un archivo con bloques repetidos, buscar acierta en el que no es.
fn replace_at(content: &[u8], start: usize, from: &[&[u8]], to: &[&[u8]]) -> Option<Vec<u8>> {
    let lines: Vec<&[u8]> = content.split_inclusive(|&byte| byte == b'\n').collect();
    // Sin líneas que quitar, `start` es la línea detrás de la que se pone.
    let at = if from.is_empty() {
        start
    } else {
        start.checked_sub(1)?
    };
    let end = at.checked_add(from.len())?;
    if end > lines.len() || lines.get(at..end)? != from {
        return None;
    }
    let out = [&lines[..at], to, &lines[end..]].concat();
    let windows = content.windows(2).any(|pair| pair == b"\r\n");
    let mut joined = Vec::with_capacity(content.len());
    for (number, line) in out.iter().enumerate() {
        joined.extend_from_slice(line);
        // La que era la última sin salto y ahora tiene otra detrás.
        if number + 1 < out.len() && !line.ends_with(b"\n") {
            joined.extend_from_slice(if windows { b"\r\n" } else { b"\n" });
        }
    }
    Some(joined)
}

/// El lado nuevo (o el viejo, al quitar de lo preparado) con solo las líneas elegidas cambiadas.
fn chosen<'a>(hunk: &Hunk<'a>, lines: &[u32], reverse: bool) -> GitResult<Vec<&'a [u8]>> {
    let picked: Vec<usize> = lines
        .iter()
        .map(|&line| usize::try_from(line).unwrap_or(usize::MAX))
        .collect();
    let valid = picked.iter().all(|&at| {
        hunk.lines
            .get(at)
            .is_some_and(|line| matches!(line.sign, b'+' | b'-'))
    });
    if !valid {
        return refused(GitProblem::Invalid);
    }
    // Lo que ya está en el lado de partida: lo quitado al preparar, lo añadido al quitar de lo preparado.
    let present = if reverse { b'+' } else { b'-' };
    Ok(hunk
        .lines
        .iter()
        .enumerate()
        .filter(|(at, line)| match line.sign {
            b' ' => true,
            sign if sign == present => picked.binary_search(at).is_err(),
            _ => picked.binary_search(at).is_ok(),
        })
        .map(|(_, line)| line.text)
        .collect())
}

impl GitCli {
    /// El bloque con ese id tal como está ahora, y el archivo.
    fn current_hunk(
        &self,
        repo: &Path,
        config: &RepoConfig,
        area: Area,
        path: &str,
        wanted: &str,
    ) -> GitResult<(GitFile, Vec<u8>)> {
        if area == Area::Unstaged && self.locally_filtered(repo, config, path)? {
            return refused(GitProblem::NotPossible);
        }
        let file = self.listed(repo, config, area, path)?;
        let raw = self.raw_diff(repo, config, area, &file, true)?;
        let found = parse::files(&raw.bytes)
            .into_iter()
            .next()
            .and_then(|section| {
                parse::patch(section)
                    .hunks
                    .into_iter()
                    .find(|hunk| hunk_id(path, area, hunk) == wanted)
            });
        match found {
            Some(hunk) => Ok((file, hunk.to_vec())),
            None => refused(GitProblem::Changed),
        }
    }

    /// Deja en el índice `from` cambiado por `to`.
    fn write_index(
        &self,
        repo: &Path,
        path: &str,
        start: usize,
        from: &[&[u8]],
        to: &[&[u8]],
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let entry = format!(":0:{path}");
        let current = self.read(Call::new(repo, ["cat-file", "blob", &entry]))?;
        let content = replace_at(&current.stdout, start, from, to)
            .filter(|_| !current.truncated)
            .ok_or(GitProblem::Changed)?;
        let listed = self.read(Call::new(repo, ["ls-files", "-s", "-z"]).paths([path]))?;
        let mode = String::from_utf8_lossy(&listed.stdout)
            .split(' ')
            .next()
            .filter(|mode| matches!(*mode, "100644" | "100755"))
            .map(str::to_owned)
            .ok_or(GitProblem::Changed)?;
        let args = ["hash-object", "-w", "--stdin", "--no-filters"];
        let blob = self
            .write(Call::new(repo, args).input(content).cancel(cancel))?
            .line();
        let info = format!("{mode},{blob},{path}");
        self.apply(repo, ["update-index", "--cacheinfo", &info], cancel)
    }

    pub(super) fn stage_hunk(
        &self,
        repo: &Path,
        path: &str,
        wanted: &str,
        area: Area,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let config = self.config(repo)?;
        let (_, hunk) = self.current_hunk(repo, &config, area, path, wanted)?;
        let hunk = read_hunk(&hunk).ok_or(GitProblem::Changed)?;
        if area == Area::Staged {
            self.write_index(
                repo,
                path,
                hunk.new_start,
                &hunk.after(),
                &hunk.before(),
                cancel,
            )
        } else {
            self.write_index(
                repo,
                path,
                hunk.old_start,
                &hunk.before(),
                &hunk.after(),
                cancel,
            )
        }
    }

    pub(super) fn stage_lines(
        &self,
        repo: &Path,
        path: &str,
        wanted: &str,
        area: Area,
        lines: &[u32],
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let config = self.config(repo)?;
        let (file, hunk) = self.current_hunk(repo, &config, area, path, wanted)?;
        if file.status != FileState::Modified {
            return refused(GitProblem::NotPossible);
        }
        let hunk = read_hunk(&hunk).ok_or(GitProblem::Changed)?;
        if area == Area::Staged {
            let to = chosen(&hunk, lines, true)?;
            self.write_index(repo, path, hunk.new_start, &hunk.after(), &to, cancel)
        } else {
            let to = chosen(&hunk, lines, false)?;
            self.write_index(repo, path, hunk.old_start, &hunk.before(), &to, cancel)
        }
    }

    /// El blob que tendría `content`, sin conversiones.
    fn raw_blob(&self, repo: &Path, content: &[u8]) -> GitResult<String> {
        let args = ["hash-object", "--stdin", "--no-filters"];
        Ok(self
            .write(Call::new(repo, args).input(content.to_vec()))?
            .line())
    }

    /// Quita un bloque del disco, guardando antes una copia del archivo.
    pub(super) fn discard_hunk(
        &self,
        repo: &Path,
        path: &str,
        wanted: &str,
        cancel: &AtomicBool,
    ) -> GitResult<()> {
        let status = self.full_status(repo)?;
        // Con un `git add -N` de por medio git no puede guardar ninguna copia.
        if status
            .unstaged
            .iter()
            .any(|file| file.status == FileState::Added)
            || !status.conflicts.is_empty()
        {
            return refused(GitProblem::NotPossible);
        }
        if !same_shape(repo, path) {
            return refused(GitProblem::DirtyTree);
        }
        let config = self.config(repo)?;
        let (file, hunk) = self.current_hunk(repo, &config, Area::Unstaged, path, wanted)?;
        let target = repo.join(path);
        let regular = target.symlink_metadata().is_ok_and(|found| found.is_file());
        if file.status != FileState::Modified || !regular || !Self::inside(repo, path) {
            return refused(GitProblem::NotPossible);
        }
        let current = read_small(&target, MAX_OUTPUT as u64).ok_or(GitProblem::NotPossible)?;
        // Con conversión de saltos o filtros, lo del disco no es lo que se ve en la diferencia.
        let dotted = format!("./{path}");
        let converted = self
            .write(Call::new(repo, ["hash-object", "--", &dotted]))?
            .line();
        if converted != self.raw_blob(repo, &current)? {
            return refused(GitProblem::NotPossible);
        }
        let hunk = read_hunk(&hunk).ok_or(GitProblem::Changed)?;
        let content = replace_at(&current, hunk.new_start, &hunk.after(), &hunk.before())
            .ok_or(GitProblem::Changed)?;
        let blob = self.raw_blob(repo, &content)?;
        self.keep_change(repo, path, &blob, cancel)?;
        write_whole(&target, Some(&current), &content, 0o644)
    }
}

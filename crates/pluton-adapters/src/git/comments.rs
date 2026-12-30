//! Al volver a hacer un commit git quita las líneas que empiezan por su marca de comentario, y con ellas un
//! `#123 …` de la persona. Se le da una marca que ningún mensaje de los que va a rehacer use: casi siempre, la suya.

use std::path::Path;

use pluton_domain::git::GitResult;

use super::guard::{MAX_READ, read_text};
use super::{Call, GitCli};

/// Las que git prueba con `core.commentChar=auto`.
const MARKS: [char; 9] = ['#', ';', '@', '!', '$', '%', '^', '&', '|'];
/// Si todas están usadas: ningún mensaje escrito por alguien empieza así.
const LAST: char = '\u{1}';

fn setting(mark: char) -> String {
    format!("core.commentChar={mark}")
}

fn free(text: &str) -> char {
    MARKS
        .into_iter()
        .find(|mark| !text.lines().any(|line| line.starts_with(*mark)))
        .unwrap_or(LAST)
}

/// La marca con la que git ya escribió sus propias notas en un mensaje a medias.
fn in_use(text: &str) -> Option<char> {
    text.lines().rev().find_map(|line| {
        let mut rest = line.chars();
        let mark = rest.next()?;
        let rest = rest.as_str();
        (rest == " Conflicts:" || rest.starts_with(" This is a combination of ")).then_some(mark)
    })
}

impl GitCli {
    fn messages(&self, repo: &Path, revisions: &[String], walk: bool) -> GitResult<Option<String>> {
        if revisions.is_empty() {
            return Ok(Some(String::new()));
        }
        let mut args = vec!["log", "--format=%B"];
        if !walk {
            args.push("--no-walk");
        }
        args.extend(revisions.iter().map(String::as_str));
        args.push("--");
        let found = self.read(Call::new(repo, args))?;
        Ok((!found.truncated).then(|| String::from_utf8_lossy(&found.stdout).into_owned()))
    }

    /// Para rehacer esos commits; con `walk`, son rangos.
    pub(super) fn comment_mark(
        &self,
        repo: &Path,
        revisions: &[String],
        walk: bool,
    ) -> GitResult<String> {
        let text = self.messages(repo, revisions, walk)?;
        Ok(setting(text.map_or(LAST, |text| free(&text))))
    }

    /// Para seguir con lo que está a medias, lo empezara quien lo empezara. `None`: la que tenga git.
    pub(super) fn resuming_mark(
        &self,
        repo: &Path,
        pending: &[String],
    ) -> GitResult<Option<String>> {
        let Some(dir) = Self::git_dir(repo) else {
            return Ok(None);
        };
        let text = |name: &str| read_text(&dir.join(name), MAX_READ);
        let written = [
            "rebase-merge/message-squash",
            "rebase-merge/message",
            "MERGE_MSG",
        ]
        .map(text)
        .join("\n");
        if let Some(mark) = in_use(&written) {
            return Ok(Some(setting(mark)));
        }
        // Un plan con comentarios hechos con otra marca dejaría de entenderse.
        if text("rebase-merge/git-rebase-todo")
            .lines()
            .any(|line| line.starts_with(MARKS))
        {
            return Ok(None);
        }
        let messages = self.messages(repo, pending, false)?;
        Ok(Some(setting(messages.map_or(LAST, |messages| {
            free(&format!("{written}\n{messages}"))
        }))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_is_one_nobody_uses() {
        assert_eq!(free("title\n\nbody # here"), '#');
        assert_eq!(free("#1 title\n; other"), '@');
        let all = MARKS.map(String::from).join("\n");
        assert_eq!(free(&all), LAST);
        assert_eq!(in_use("x\n\n; Conflicts:\n;\ta.txt\n"), Some(';'));
        assert_eq!(
            in_use("# This is a combination of 2 commits.\nx"),
            Some('#')
        );
        assert_eq!(in_use("#123 title"), None);
    }
}

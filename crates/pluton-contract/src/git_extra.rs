//! «Git local», lo que rodea al commit: personas, plantilla, petición de fusión por adelantado, imágenes y programas.

use pluton_domain::git::extra::{
    CommitHelp, ImageKind, ImagePair, ImageSide, ImageSource, Person, PullCommit, PullPreview,
    PullTarget,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::git::GitAreaDto;
use crate::git_from::all;
use crate::git_tools::MergePreviewDto;

/// Alguien de los últimos commits. El correo no sale del núcleo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitPerson")]
pub struct GitPersonDto {
    /// Opaco: va en `coAuthors` al guardar.
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "CommitHelp")]
pub struct CommitHelpDto {
    /// La plantilla de commit configurada, sin comentarios.
    pub template: Option<String>,
    pub people: Vec<GitPersonDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PullPreviewCommit")]
pub struct PullPreviewCommitDto {
    pub sha: String,
    pub title: String,
}

/// Las dos ramas tal como se llaman en GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PullTarget")]
pub struct PullTargetDto {
    pub branch: String,
    pub base: String,
    /// Allí está lo mismo que aquí: el pull request llevaría justo lo que se enseña.
    pub in_sync: bool,
    /// Para abrirla en GitHub.
    pub url: String,
}

impl From<PullTarget> for PullTargetDto {
    fn from(target: PullTarget) -> Self {
        Self {
            branch: target.branch,
            base: target.base,
            in_sync: target.in_sync,
            url: target.url,
        }
    }
}

/// Cómo quedaría una petición de fusión de la rama actual.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PullPreview")]
pub struct PullPreviewDto {
    /// Los cambios son los de `start` a `head` (con `compare_commits`).
    pub start: String,
    pub head: String,
    /// El más nuevo primero.
    pub commits: Vec<PullPreviewCommitDto>,
    pub more_commits: bool,
    /// `incoming`: lo que la base tiene y la rama no.
    pub merge: MergePreviewDto,
    /// `null` si alguna de las dos ramas no está en GitHub.
    pub target: Option<PullTargetDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "kind",
    deny_unknown_fields
)]
#[ts(export, rename = "GitImageSource")]
pub enum GitImageSourceDto {
    Area { area: GitAreaDto },
    Commit { sha: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "kind"
)]
#[ts(export, rename = "GitImageSide")]
pub enum GitImageSideDto {
    /// No está en ese lado.
    Missing,
    /// No es una imagen de las que se enseñan.
    Other,
    TooBig,
    Image {
        /// `image/png`, `image/jpeg`, `image/gif` o `image/webp`.
        mime: String,
        /// En base64.
        data: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "GitImages")]
pub struct GitImagesDto {
    pub before: GitImageSideDto,
    pub after: GitImageSideDto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LocalAppKind")]
pub enum LocalAppKindDto {
    Editor,
    Terminal,
}

/// Un programa de este equipo con el que abrir un repositorio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "LocalApp")]
pub struct LocalAppDto {
    pub id: String,
    pub name: String,
    pub kind: LocalAppKindDto,
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let at = |index: usize| u32::from(chunk.get(index).copied().unwrap_or_default());
        let group = at(0) << 16 | at(1) << 8 | at(2);
        for place in 0..4_usize {
            if place > chunk.len() {
                text.push('=');
            } else {
                let index = group >> (18 - 6 * place) & 63;
                text.push(char::from(LETTERS[index as usize]));
            }
        }
    }
    text
}

impl From<ImageSide> for GitImageSideDto {
    fn from(side: ImageSide) -> Self {
        match side {
            ImageSide::Missing => Self::Missing,
            ImageSide::Other => Self::Other,
            ImageSide::TooBig => Self::TooBig,
            ImageSide::Image(image) => Self::Image {
                mime: match image.kind {
                    ImageKind::Png => "image/png",
                    ImageKind::Jpeg => "image/jpeg",
                    ImageKind::Gif => "image/gif",
                    ImageKind::Webp => "image/webp",
                }
                .to_owned(),
                data: base64(&image.bytes),
            },
        }
    }
}

impl From<ImagePair> for GitImagesDto {
    fn from(pair: ImagePair) -> Self {
        Self {
            before: pair.before.into(),
            after: pair.after.into(),
        }
    }
}

impl From<GitImageSourceDto> for ImageSource {
    fn from(source: GitImageSourceDto) -> Self {
        match source {
            GitImageSourceDto::Area { area } => Self::Area(area.into()),
            GitImageSourceDto::Commit { sha } => Self::Commit(sha),
        }
    }
}

impl From<Person> for GitPersonDto {
    fn from(person: Person) -> Self {
        Self {
            id: person.id,
            name: person.name,
        }
    }
}

impl From<CommitHelp> for CommitHelpDto {
    fn from(help: CommitHelp) -> Self {
        Self {
            template: help.template,
            people: all(help.people),
        }
    }
}

impl From<PullCommit> for PullPreviewCommitDto {
    fn from(commit: PullCommit) -> Self {
        Self {
            sha: commit.sha,
            title: commit.title,
        }
    }
}

impl From<PullPreview> for PullPreviewDto {
    fn from(preview: PullPreview) -> Self {
        Self {
            start: preview.start,
            head: preview.head,
            commits: all(preview.commits),
            more_commits: preview.more_commits,
            merge: preview.merge.into(),
            target: preview.target.map(Into::into),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::base64;

    #[test]
    fn base64_pads_like_the_standard() {
        for (bytes, text) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foobar", "Zm9vYmFy"),
            (&[0xfb, 0xff], "+/8="),
        ] {
            assert_eq!(base64(bytes), text);
        }
    }
}

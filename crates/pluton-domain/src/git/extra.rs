//! Lo que rodea al commit: con quién se ha hecho, la petición de fusión antes de abrirla y las imágenes.

use super::{Area, MergePreview};

/// Alguien con quien ya se ha trabajado en el repositorio. Su correo no sale del núcleo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// Opaco; se devuelve al hacer el commit.
    pub id: String,
    pub name: String,
}

/// Para escribir el commit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommitHelp {
    /// `commit.template`, sin los comentarios.
    pub template: Option<String>,
    /// Los de los últimos commits, sin quien usa el equipo.
    pub people: Vec<Person>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullCommit {
    pub sha: String,
    pub title: String,
}

/// Cómo quedaría una petición de fusión de la rama actual.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullTarget {
    pub branch: String,
    pub base: String,
    /// La rama está en GitHub con lo mismo que aquí: lo que se enseña es lo que llevaría.
    pub in_sync: bool,
    /// La página de GitHub para abrirla.
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullPreview {
    /// Donde se separaron: lo que cambia es de aquí a `head`.
    pub start: String,
    pub head: String,
    /// El más nuevo primero.
    pub commits: Vec<PullCommit>,
    pub more_commits: bool,
    /// Qué pasaría al mezclar las dos.
    pub merge: MergePreview,
    /// Las dos ramas tal como se llaman en GitHub, si están allí.
    pub target: Option<PullTarget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl ImageKind {
    /// Por sus primeros bytes: el nombre del archivo no dice la verdad.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            Some(Self::Jpeg)
        } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            Some(Self::Gif)
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            Some(Self::Webp)
        } else {
            None
        }
    }

    /// Ancho y alto según la cabecera; `None` si no se entiende.
    #[must_use]
    pub fn size(self, bytes: &[u8]) -> Option<(u32, u32)> {
        let big = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
        let short = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
        let three = |at: usize| {
            let part = bytes.get(at..at + 3)?;
            Some(u32::from_le_bytes([part[0], part[1], part[2], 0]))
        };
        match self {
            Self::Png => (bytes.get(12..16)? == b"IHDR").then_some((big(16)?, big(20)?)),
            Self::Gif => Some((short(6)?.into(), short(8)?.into())),
            Self::Webp => match bytes.get(12..16)? {
                b"VP8X" => Some((three(24)? + 1, three(27)? + 1)),
                b"VP8L" => {
                    let packed = u32::from_le_bytes(bytes.get(21..25)?.try_into().ok()?);
                    Some(((packed & 0x3fff) + 1, ((packed >> 14) & 0x3fff) + 1))
                }
                b"VP8 " => Some(((short(26)? & 0x3fff).into(), (short(28)? & 0x3fff).into())),
                _ => None,
            },
            Self::Jpeg => jpeg_size(bytes),
        }
    }
}

/// Va de segmento en segmento hasta el que dice las medidas.
fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let two = |at: usize| Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xff {
            return None;
        }
        match *bytes.get(at + 1)? {
            // Relleno entre segmentos.
            0xff => at += 1,
            0x01 | 0xd0..=0xd8 => at += 2,
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                return Some((two(at + 7)?.into(), two(at + 5)?.into()));
            }
            // Empiezan los datos, o se acaba, sin haberlas dicho.
            0xd9 | 0xda => return None,
            _ => at += 2 + usize::from(two(at + 2)?.max(2)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub kind: ImageKind,
    pub bytes: Vec<u8>,
}

/// Un lado de la comparación.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageSide {
    /// El archivo no está en ese lado.
    Missing,
    /// No es una imagen de las que se enseñan.
    Other,
    TooBig,
    Image(Image),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagePair {
    pub before: ImageSide,
    pub after: ImageSide,
}

/// Qué dos versiones se comparan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageSource {
    Area(Area),
    /// Un commit con el anterior.
    Commit(String),
}

#[cfg(test)]
mod tests {
    use super::ImageKind;

    #[test]
    fn the_size_is_read_from_the_header() {
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\xea\x60\0\0\0\x02";
        assert_eq!(ImageKind::Png.size(png), Some((60_000, 2)));
        assert_eq!(ImageKind::Png.size(&png[..20]), None);
        assert_eq!(ImageKind::Gif.size(b"GIF89a\x03\0\x04\x01"), Some((3, 260)));
        let jpeg = [
            0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2, 0xff, 0xff, 0xc2, 0, 11, 8, 0, 5, 1, 0,
        ];
        assert_eq!(ImageKind::Jpeg.size(&jpeg), Some((256, 5)));
        assert_eq!(ImageKind::Jpeg.size(&jpeg[..12]), None);
        assert_eq!(ImageKind::Jpeg.size(&[0xff, 0xd8, 0xff, 0xda, 0, 0]), None);
        let webp = |kind: &[u8], rest: &[u8]| {
            let bytes = [b"RIFF\0\0\0\0WEBP", kind, b"\0\0\0\0", rest].concat();
            ImageKind::Webp.size(&bytes)
        };
        assert_eq!(
            webp(b"VP8X", &[0, 0, 0, 0, 9, 0, 0, 4, 1, 0]),
            Some((10, 261))
        );
        assert_eq!(webp(b"VP8L", &[0x2f, 9, 0, 1, 0]), Some((10, 5)));
        assert_eq!(
            webp(b"VP8 ", &[0, 0, 0, 0x9d, 1, 0x2a, 9, 0, 4, 0]),
            Some((9, 4))
        );
        assert_eq!(webp(b"ALPH", &[0; 20]), None);
    }

    #[test]
    fn an_image_is_known_by_its_bytes() {
        assert_eq!(
            ImageKind::of(b"\x89PNG\r\n\x1a\nrest"),
            Some(ImageKind::Png)
        );
        assert_eq!(
            ImageKind::of(&[0xff, 0xd8, 0xff, 0xe0]),
            Some(ImageKind::Jpeg)
        );
        assert_eq!(ImageKind::of(b"GIF89a.."), Some(ImageKind::Gif));
        assert_eq!(
            ImageKind::of(b"RIFF\0\0\0\0WEBPVP8 "),
            Some(ImageKind::Webp)
        );
        assert_eq!(ImageKind::of(b"<svg onload=x>"), None);
        assert_eq!(ImageKind::of(b""), None);
    }
}

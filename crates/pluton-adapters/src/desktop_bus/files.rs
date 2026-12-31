//! El selector de carpetas y archivos del escritorio (portal `FileChooser`): la persona elige y la ventana no ve rutas.

use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use zbus::{Connection, Proxy};
use zbus::{OwnedVariant, Variant};

use super::{PORTAL, PORTAL_PATH, next};

const FILE_CHOOSER: &str = "org.freedesktop.portal.FileChooser";
const REQUEST: &str = "org.freedesktop.portal.Request";
/// Para que el portal conteste que ha abierto el diálogo.
const OPEN: Duration = Duration::from_secs(20);
/// Lo que se le da a la persona para elegir.
const CHOOSE: Duration = Duration::from_mins(30);

/// No hay portal que enseñe el selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoPicker;

async fn request(bus: &Connection, path: &str) -> Result<Proxy<'static>, NoPicker> {
    Proxy::new(bus, PORTAL, path.to_owned(), REQUEST)
        .await
        .map_err(|_| NoPicker)
}

/// La ruta de una dirección `file://`.
fn local_path(uri: &str) -> Option<PathBuf> {
    let encoded = uri.strip_prefix("file://")?;
    if !encoded.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(encoded.len());
    let mut rest = encoded.bytes();
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let pair = [rest.next()?, rest.next()?];
            let pair = std::str::from_utf8(&pair).ok()?;
            bytes.push(u8::from_str_radix(pair, 16).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    (!bytes.contains(&0)).then(|| PathBuf::from(OsString::from_vec(bytes)))
}

/// Qué se elige.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Folder,
    File,
}

/// Abre el selector; `Ok(None)` si se cierra sin elegir.
///
/// # Errors
///
/// Si el portal no está o no contesta.
pub async fn pick(bus: &Connection, title: &str, what: Pick) -> Result<Option<PathBuf>, NoPicker> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let token = format!(
        "pluton{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let sender = bus
        .unique_name()
        .ok_or(NoPicker)?
        .trim_start_matches(':')
        .replace('.', "_");
    let expected = format!("{PORTAL_PATH}/request/{sender}/{token}");
    // Suscribirse antes de pedir: la respuesta puede llegar enseguida.
    let asked = tokio::time::timeout(OPEN, async {
        let waiting = request(bus, &expected).await?;
        let mut answers = waiting
            .receive_signal("Response")
            .await
            .map_err(|_| NoPicker)?;
        let chooser = Proxy::new(bus, PORTAL, PORTAL_PATH, FILE_CHOOSER)
            .await
            .map_err(|_| NoPicker)?;
        let options = HashMap::from([
            ("handle_token", Variant::from(token.as_str())),
            ("directory", Variant::from(what == Pick::Folder)),
            ("modal", Variant::from(true)),
        ]);
        let handle: zbus::OwnedObjectPath = chooser
            .call("OpenFile", &("", title, options))
            .await
            .map_err(|_| NoPicker)?;
        // Los portales antiguos eligen su propia ruta.
        if handle.as_str() != expected {
            answers = request(bus, handle.as_str())
                .await?
                .receive_signal("Response")
                .await
                .map_err(|_| NoPicker)?;
        }
        Ok::<_, NoPicker>(answers)
    });
    let mut answers = asked.await.map_err(|_| NoPicker)??;
    let Ok(Some(message)) = tokio::time::timeout(CHOOSE, next(&mut answers)).await else {
        return Ok(None);
    };
    let body = message.body();
    let (code, mut results) = body
        .deserialize::<(u32, HashMap<String, OwnedVariant>)>()
        .map_err(|_| NoPicker)?;
    if code != 0 {
        return Ok(None);
    }
    let uris = results
        .remove("uris")
        .and_then(|value| Vec::<String>::try_from(value).ok())
        .ok_or(NoPicker)?;
    Ok(uris.first().and_then(|uri| local_path(uri)))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::local_path;

    #[test]
    fn only_local_files_are_accepted() {
        assert_eq!(
            local_path("file:///srv/a%20b/%C3%B1"),
            Some(PathBuf::from("/srv/a b/ñ"))
        );
        for bad in [
            "https://example.test/a",
            "file://host/a",
            "file:///a%0",
            "file:///a%00",
        ] {
            assert_eq!(local_path(bad), None, "{bad}");
        }
    }
}

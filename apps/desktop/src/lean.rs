//! Dibujar sin la tarjeta gráfica: para listas y texto no aporta, y sus bibliotecas ocupan casi la mitad de la memoria
//! de la aplicación. Medido: de 335 a 180 MB, con la misma fluidez. Y repartir la memoria en menos montones.

use std::env;
use std::ffi::{OsStr, OsString};
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::Command;

/// La lee `WebKitGTK` al arrancar; es el ajuste que documenta Tauri para los problemas gráficos en Linux.
const NO_GPU: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
/// Aun sin usar la gráfica, `WebKitGTK` abre EGL y carga lo de cada fabricante instalado: con NVIDIA, unos 30 MB más.
const EGL_VENDORS: &str = "__EGL_VENDOR_LIBRARY_FILENAMES";
/// El de Mesa, que sabe dibujar sin gráfica. Si no está, no se toca: sin ningún EGL la ventana no abre.
const MESA: &str = "/usr/share/glvnd/egl_vendor.d/50_mesa.json";
/// glibc aparta hasta ocho montones de memoria por núcleo, y lo libre de cada uno no sirve a los demás; aquí se trabaja
/// poco a la vez y bastan dos. Además, lo que sobra se devuelve al sistema en cuanto pasa de 128 KiB. Medido: unos 4 MB
/// menos, con el mismo arranque.
const HEAPS: [(&str, &str); 2] = [
    ("MALLOC_ARENA_MAX", "2"),
    ("MALLOC_TRIM_THRESHOLD_", "131072"),
];
/// Con `1`, se usa la gráfica como antes.
const KEEP_GPU: &str = "PLUTON_GPU";
/// Qué se añadió, para no pasárselo a los programas que se abran desde aquí.
const ADDED: &str = "PLUTON_ADDED";

/// Lo que falta por poner. Lo que la persona haya decidido, aunque sea vacío, no se cambia.
fn missing(
    set: impl Fn(&str) -> Option<OsString>,
    mesa: bool,
) -> Vec<(&'static str, &'static str)> {
    if set(ADDED).is_some() {
        return Vec::new();
    }
    let mut add: Vec<_> = HEAPS
        .into_iter()
        .filter(|(name, _)| set(name).is_none())
        .collect();
    // Quien elige cómo dibuja WebKit también decide con qué.
    if set(KEEP_GPU).is_some_and(|value| value == "1") || set(NO_GPU).is_some() {
        return add;
    }
    add.push((NO_GPU, "1"));
    if mesa && set(EGL_VENDORS).is_none() && set("__EGL_VENDOR_LIBRARY_DIRS").is_none() {
        add.push((EGL_VENDORS, MESA));
    }
    add
}

/// Se vuelve a ejecutar a sí misma, en el mismo proceso, con los ajustes puestos: cambiar el entorno propio ya en
/// marcha no es seguro. Si no se puede, se sigue como estaba.
pub fn restart_lean() {
    let add = missing(|name| env::var_os(name), Path::new(MESA).is_file());
    if add.is_empty() {
        return;
    }
    let Ok(program) = env::current_exe() else {
        return;
    };
    let names: Vec<&str> = add.iter().map(|(name, _)| *name).collect();
    let error = Command::new(program)
        .args(env::args_os().skip(1))
        .envs(add)
        .env(ADDED, names.join(","))
        .exec();
    tracing::warn!(kind = %error.kind(), "the application will use more memory");
}

/// Es solo para esta aplicación: un navegador abierto desde aquí sí quiere la gráfica.
pub fn is_ours(name: &OsStr) -> bool {
    ours(name, env::var_os(ADDED).as_deref())
}

fn ours(name: &OsStr, added: Option<&OsStr>) -> bool {
    let Some(added) = added.and_then(OsStr::to_str) else {
        return false;
    };
    name == ADDED
        || name
            .to_str()
            .is_some_and(|name| added.split(',').any(|each| each == name) && is_known(name))
}

fn is_known(name: &str) -> bool {
    name == NO_GPU || name == EGL_VENDORS || HEAPS.iter().any(|(each, _)| name == *each)
}

#[cfg(test)]
mod tests {
    use super::{ADDED, EGL_VENDORS, KEEP_GPU, NO_GPU, missing, ours};
    use std::ffi::{OsStr, OsString};

    fn add(set: &[(&str, &str)], mesa: bool) -> Vec<&'static str> {
        let find = |name: &str| {
            set.iter()
                .find(|(each, _)| *each == name)
                .map(|(_, value)| OsString::from(value))
        };
        missing(find, mesa)
            .into_iter()
            .map(|(name, _)| name)
            .filter(|name| !name.starts_with("MALLOC_"))
            .collect()
    }

    #[test]
    fn the_heaps_are_limited_also_with_the_graphics_card_unless_already_decided() {
        let heaps = |set: &[(&str, &str)]| {
            let find = |name: &str| {
                set.iter()
                    .find(|(each, _)| *each == name)
                    .map(|(_, value)| OsString::from(value))
            };
            missing(find, true)
                .into_iter()
                .filter(|(name, _)| name.starts_with("MALLOC_"))
                .count()
        };
        assert_eq!(heaps(&[]), 2);
        assert_eq!(heaps(&[(KEEP_GPU, "1")]), 2);
        assert_eq!(heaps(&[("MALLOC_ARENA_MAX", "8")]), 1);
        assert_eq!(heaps(&[(ADDED, "")]), 0);
    }

    #[test]
    fn it_restarts_once_and_only_if_nobody_decided_otherwise() {
        assert_eq!(add(&[], true), [NO_GPU, EGL_VENDORS]);
        assert_eq!(add(&[(KEEP_GPU, "0")], true), [NO_GPU, EGL_VENDORS]);
        // Ya reiniciada, o decidido por la persona (también con `0`).
        assert_eq!(add(&[(ADDED, NO_GPU)], true), [""; 0]);
        assert_eq!(add(&[(NO_GPU, "0")], true), [""; 0]);
        assert_eq!(add(&[(KEEP_GPU, "1")], true), [""; 0]);
    }

    /// Regla: sin Mesa, o con otro EGL elegido, no se limita: la ventana no abriría.
    #[test]
    fn it_never_leaves_the_window_without_a_way_to_draw() {
        assert_eq!(add(&[], false), [NO_GPU]);
        assert_eq!(add(&[(EGL_VENDORS, "/other.json")], true), [NO_GPU]);
        assert_eq!(
            add(&[("__EGL_VENDOR_LIBRARY_DIRS", "/other")], true),
            [NO_GPU]
        );
    }

    #[test]
    fn programs_opened_from_here_do_not_get_what_was_added() {
        let is = |name: &str, added: Option<&str>| ours(OsStr::new(name), added.map(OsStr::new));
        let both = format!("{NO_GPU},{EGL_VENDORS}");

        assert!(is(NO_GPU, Some(&both)) && is(EGL_VENDORS, Some(&both)) && is(ADDED, Some(&both)));
        // Lo que ya traía la persona se conserva.
        assert!(!is(EGL_VENDORS, Some(NO_GPU)));
        assert!(!is(NO_GPU, None));
        assert!(!is("PATH", Some("PATH")));
        assert!(is("MALLOC_ARENA_MAX", Some("MALLOC_ARENA_MAX")));
        assert!(!is("MALLOC_ARENA_MAX", Some(NO_GPU)));
    }
}

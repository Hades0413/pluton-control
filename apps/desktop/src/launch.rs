//! Abrir un repositorio en un programa de la persona. Solo los de esta lista, buscados en su `PATH`; la ventana manda
//! un id y nunca una orden ni una carpeta.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, thread};

use pluton_contract::{LocalAppDto, LocalAppKindDto};

struct App {
    id: &'static str,
    name: &'static str,
    kind: LocalAppKindDto,
    programs: &'static [&'static str],
    /// Lo que va delante de la carpeta en una terminal; vacío: la hereda de donde se lanza.
    folder: &'static [&'static str],
}

const fn editor(id: &'static str, name: &'static str, programs: &'static [&'static str]) -> App {
    App {
        id,
        name,
        kind: LocalAppKindDto::Editor,
        programs,
        folder: &[],
    }
}

const fn terminal(
    id: &'static str,
    name: &'static str,
    programs: &'static [&'static str],
    folder: &'static [&'static str],
) -> App {
    App {
        id,
        name,
        kind: LocalAppKindDto::Terminal,
        programs,
        folder,
    }
}

const APPS: [App; 26] = [
    editor("code", "Visual Studio Code", &["code"]),
    editor("code-insiders", "VS Code Insiders", &["code-insiders"]),
    editor("codium", "VSCodium", &["codium"]),
    editor("cursor", "Cursor", &["cursor"]),
    editor("windsurf", "Windsurf", &["windsurf"]),
    editor("zed", "Zed", &["zed", "zeditor"]),
    editor("sublime", "Sublime Text", &["subl"]),
    editor("idea", "IntelliJ IDEA", &["idea", "idea.sh"]),
    editor("webstorm", "WebStorm", &["webstorm", "webstorm.sh"]),
    editor("phpstorm", "PhpStorm", &["phpstorm", "phpstorm.sh"]),
    editor("pycharm", "PyCharm", &["pycharm", "pycharm.sh"]),
    editor("goland", "GoLand", &["goland", "goland.sh"]),
    editor("rustrover", "RustRover", &["rustrover", "rustrover.sh"]),
    editor("rider", "Rider", &["rider", "rider.sh"]),
    editor("clion", "CLion", &["clion", "clion.sh"]),
    editor(
        "android-studio",
        "Android Studio",
        &["android-studio", "studio", "studio.sh"],
    ),
    editor("kate", "Kate", &["kate"]),
    terminal("ptyxis", "Ptyxis", &["ptyxis"], &["--new-window", "-d"]),
    terminal(
        "gnome-terminal",
        "Terminal de GNOME",
        &["gnome-terminal"],
        &[],
    ),
    terminal("konsole", "Konsole", &["konsole"], &["--workdir"]),
    terminal(
        "xfce4-terminal",
        "Terminal de Xfce",
        &["xfce4-terminal"],
        &[],
    ),
    terminal("kitty", "kitty", &["kitty"], &[]),
    terminal("alacritty", "Alacritty", &["alacritty"], &[]),
    terminal("wezterm", "WezTerm", &["wezterm"], &["start", "--cwd"]),
    terminal("tilix", "Tilix", &["tilix"], &[]),
    terminal("terminal", "Terminal", &["x-terminal-emulator"], &[]),
];

fn runnable(file: &Path) -> bool {
    file.metadata()
        .is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
}

/// En las carpetas absolutas: una relativa dependería de dónde se abrió la aplicación.
fn program(app: &App, path: &OsStr) -> Option<PathBuf> {
    app.programs.iter().find_map(|name| {
        env::split_paths(path)
            .filter(|folder| folder.is_absolute())
            .map(|folder| folder.join(name))
            .find(|file| runnable(file))
    })
}

fn installed_in(path: &OsStr) -> Vec<LocalAppDto> {
    let mut found: Vec<&App> = APPS
        .iter()
        .filter(|app| program(app, path).is_some())
        .collect();
    // La genérica del sistema es una de las otras: solo si no se ha reconocido ninguna.
    let named = |app: &&&App| app.kind == LocalAppKindDto::Terminal && app.id != "terminal";
    if found.iter().any(|app| named(&app)) {
        found.retain(|app| app.id != "terminal");
    }
    found
        .into_iter()
        .map(|app| LocalAppDto {
            id: app.id.to_owned(),
            name: app.name.to_owned(),
            kind: app.kind,
        })
        .collect()
}

pub fn installed() -> Vec<LocalAppDto> {
    installed_in(&env::var_os("PATH").unwrap_or_default())
}

/// En una terminal, solo la carpeta; en un editor, la carpeta y, si lo hay, el archivo.
fn arguments(app: &App, folder: &Path, file: Option<&Path>) -> Vec<OsString> {
    match app.kind {
        LocalAppKindDto::Editor => [Some(folder), file]
            .into_iter()
            .flatten()
            .map(|path| path.as_os_str().to_owned())
            .collect(),
        LocalAppKindDto::Terminal if app.folder.is_empty() => Vec::new(),
        LocalAppKindDto::Terminal => app
            .folder
            .iter()
            .map(OsString::from)
            .chain([folder.as_os_str().to_owned()])
            .collect(),
    }
}

/// Sin intérprete, en su propio grupo (sigue abierto si se cierra la aplicación) y sin lo que esta añadió al entorno.
pub fn open(id: &str, folder: &Path, file: Option<&Path>) -> io::Result<()> {
    let missing = || io::Error::from(io::ErrorKind::NotFound);
    let app = APPS.iter().find(|app| app.id == id).ok_or_else(missing)?;
    let path = env::var_os("PATH").unwrap_or_default();
    let mut command = Command::new(program(app, &path).ok_or_else(missing)?);
    for (name, _) in env::vars_os().filter(|(name, _)| crate::lean::is_ours(name)) {
        command.env_remove(name);
    }
    let mut child = command
        .args(arguments(app, folder, file))
        .current_dir(folder)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Recoger el proceso al acabar, sin esperar aquí.
    thread::spawn(move || child.wait().ok());
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::ffi::OsString;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use super::{APPS, arguments, installed_in};

    #[test]
    fn only_what_is_installed_and_can_run_is_offered() {
        let folder = std::env::temp_dir().join(format!("pluton-apps-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for (name, mode) in [
            ("code", 0o755),
            ("subl", 0o644),
            ("konsole", 0o755),
            ("x-terminal-emulator", 0o755),
        ] {
            fs::write(folder.join(name), "").unwrap();
            fs::set_permissions(folder.join(name), fs::Permissions::from_mode(mode)).unwrap();
        }
        let ids = |path: &str| -> Vec<String> {
            installed_in(&OsString::from(path))
                .into_iter()
                .map(|app| app.id)
                .collect()
        };

        assert_eq!(ids(folder.to_str().unwrap()), ["code", "konsole"]);
        fs::remove_file(folder.join("konsole")).unwrap();
        assert_eq!(ids(folder.to_str().unwrap()), ["code", "terminal"]);
        assert_eq!(ids("relative:."), [""; 0]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_terminal_only_gets_the_folder() {
        let app = |id: &str| APPS.iter().find(|app| app.id == id).unwrap();
        let (folder, file) = (Path::new("/srv/a"), Path::new("/srv/a/x.rs"));
        assert_eq!(
            arguments(app("code"), folder, Some(file)),
            ["/srv/a", "/srv/a/x.rs"]
        );
        assert_eq!(
            arguments(app("konsole"), folder, Some(file)),
            ["--workdir", "/srv/a"]
        );
        assert_eq!(arguments(app("gnome-terminal"), folder, None), [""; 0]);
        let ids: HashSet<_> = APPS.iter().map(|app| app.id).collect();
        assert_eq!(ids.len(), APPS.len());
    }
}

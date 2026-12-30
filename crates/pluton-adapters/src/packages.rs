//! Los paquetes descargados, en una carpeta privada de la caché, y si la aplicación se instaló desde el `.deb`.
//! Todo sin privilegios: aquí no se ejecuta `apt`, `pkexec` ni `sudo`, ni nada.

use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use pluton_application::InstallError;
use pluton_application::ports::{PackageVault, PackageWriter, VaultError};
use sha2::{Digest, Sha256};

/// El ejecutable que instala el paquete.
const INSTALLED: &str = "/usr/bin/pluton-control";
/// La lista de archivos que `dpkg` deja, legible por cualquiera.
const DPKG_LIST: &str = "/var/lib/dpkg/info/pluton-control.list";
/// Como empiezan los paquetes de la aplicación.
const PREFIX: &str = "pluton-control_";
/// Una lista de un paquete con una decena de archivos.
const MAX_LIST: u64 = 64 * 1024;
/// Distingue el archivo a medias de cada intento.
static ATTEMPT: AtomicU64 = AtomicU64::new(0);

/// `$XDG_CACHE_HOME/pluton-control/updates`; si falta o no es absoluto, bajo `~/.cache`.
#[must_use]
pub fn updates_dir(cache_home: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    let base = match cache_home.filter(|path| path.is_absolute()) {
        Some(path) => path.to_owned(),
        None => home.filter(|path| path.is_absolute())?.join(".cache"),
    };
    Some(base.join("pluton-control").join("updates"))
}

/// El nombre que da Debian a la arquitectura para la que se ha compilado.
const fn debian_arch() -> Option<&'static str> {
    if cfg!(target_arch = "x86_64") {
        Some("amd64")
    } else if cfg!(target_arch = "aarch64") {
        Some("arm64")
    } else {
        None
    }
}

/// Si `executable` es el que instaló el paquete, según lo que `dpkg` tiene apuntado.
fn installed_by_dpkg(executable: Option<&Path>, installed: &Path, list: &Path) -> bool {
    let listed = || {
        let mut text = String::new();
        File::open(list)?.take(MAX_LIST).read_to_string(&mut text)?;
        Ok::<_, io::Error>(text.lines().any(|line| Path::new(line) == installed))
    };
    executable == Some(installed) && listed().unwrap_or(false)
}

pub struct LocalPackages {
    dir: Option<PathBuf>,
    packaged: bool,
}

impl LocalPackages {
    /// Mira si el ejecutable en marcha es el del paquete instalado.
    #[must_use]
    pub fn new(dir: Option<PathBuf>, executable: Option<&Path>) -> Self {
        let packaged = installed_by_dpkg(executable, Path::new(INSTALLED), Path::new(DPKG_LIST));
        Self { dir, packaged }
    }

    /// Con la instalación ya decidida; para las pruebas y para quien no empaqueta.
    #[must_use]
    pub fn assume(dir: Option<PathBuf>, packaged: bool) -> Self {
        Self { dir, packaged }
    }
}

/// Un archivo a medias: se borra al soltarlo si no llegó a terminarse.
pub struct PartialPackage {
    file: File,
    part: PathBuf,
    target: PathBuf,
    hash: Sha256,
    done: bool,
}

impl Drop for PartialPackage {
    fn drop(&mut self) {
        if !self.done {
            fs::remove_file(&self.part).ok();
        }
    }
}

fn not_saved(error: &io::Error) -> VaultError {
    tracing::warn!(kind = %error.kind(), "the update could not be written");
    VaultError
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Escribir en un `String` no falla.
        write!(text, "{byte:02x}").ok();
    }
    text
}

impl PackageWriter for PartialPackage {
    fn write(&mut self, chunk: &[u8]) -> Result<(), VaultError> {
        self.hash.update(chunk);
        self.file
            .write_all(chunk)
            .map_err(|error| not_saved(&error))
    }

    fn finish(mut self, expected: &str) -> Result<PathBuf, InstallError> {
        if hex(&std::mem::take(&mut self.hash).finalize()) != expected {
            return Err(InstallError::Unverified);
        }
        self.file
            .sync_all()
            .and_then(|()| fs::rename(&self.part, &self.target))
            .map_err(|error| {
                not_saved(&error);
                InstallError::NotSaved
            })?;
        self.done = true;
        Ok(self.target.clone())
    }
}

/// Un nombre de archivo sin ruta: nada se escribe fuera de la carpeta.
fn is_plain_name(name: &str) -> bool {
    !name.starts_with('.') && !name.contains(['/', '\\'])
}

impl PackageVault for LocalPackages {
    type Writer = PartialPackage;

    fn arch(&self) -> Option<&'static str> {
        debian_arch().filter(|_| self.packaged)
    }

    fn create(&self, name: &str) -> Result<Self::Writer, VaultError> {
        let dir = self.dir.as_deref().ok_or(VaultError)?;
        if !is_plain_name(name) {
            return Err(VaultError);
        }
        let prepare = || {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
            // Solo se guarda un paquete: lo anterior sobra, también un resto a medias. Lo que no sea nuestro no se toca.
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let ours = entry.file_name().to_string_lossy().starts_with(PREFIX);
                if ours && entry.file_type()?.is_file() {
                    fs::remove_file(entry.path())?;
                }
            }
            // Con nombre propio: soltar tarde un intento cancelado no borra lo que baja el siguiente.
            let attempt = ATTEMPT.fetch_add(1, Ordering::Relaxed);
            let part = dir.join(format!("{name}.{}-{attempt}.part", std::process::id()));
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&part)?;
            Ok::<_, io::Error>(PartialPackage {
                file,
                part,
                target: dir.join(name),
                hash: Sha256::default(),
                done: false,
            })
        };
        prepare().map_err(|error| not_saved(&error))
    }

    fn sha256(&self, path: &Path) -> Result<String, VaultError> {
        let read = || {
            // Un enlace puesto en su lugar no es el archivo que se comprobó.
            if !path.symlink_metadata()?.is_file() {
                return Err(io::Error::from(io::ErrorKind::InvalidInput));
            }
            let mut file = File::open(path)?;
            let mut hash = Sha256::default();
            let mut buffer = vec![0; 64 * 1024];
            loop {
                match file.read(&mut buffer)? {
                    0 => return Ok(hex(&hash.finalize())),
                    read => hash.update(buffer.get(..read).unwrap_or_default()),
                }
            }
        };
        read().map_err(|error| not_saved(&error))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use pluton_application::InstallError;
    use pluton_application::ports::{PackageVault, PackageWriter};

    use super::{LocalPackages, installed_by_dpkg, updates_dir};

    /// SHA-256 de `abc`.
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = format!("pluton-packages-{name}-{}", std::process::id());
            let path = std::env::temp_dir().join(dir);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    #[test]
    fn only_a_checked_package_gets_its_name_and_it_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let folder = Folder::new("write");
        let dir = folder.0.join("updates");
        let vault = LocalPackages::assume(Some(dir.clone()), true);
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;

        let mut writer = vault.create("pluton-control_1_amd64.deb").unwrap();
        writer.write(b"abd").unwrap();
        assert_eq!(writer.finish(ABC), Err(InstallError::Unverified));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);

        let mut abandoned = vault.create("pluton-control_1_amd64.deb").unwrap();
        abandoned.write(b"a").unwrap();
        drop(abandoned);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);

        let mut writer = vault.create("pluton-control_1_amd64.deb").unwrap();
        writer.write(b"abc").unwrap();
        let path = writer.finish(ABC).unwrap();
        assert_eq!(path, dir.join("pluton-control_1_amd64.deb"));
        assert_eq!((mode(&dir), mode(&path)), (0o700, 0o600));
        assert_eq!(vault.sha256(&path).as_deref(), Ok(ABC));

        // La siguiente descarga no acumula, y lo que no es un paquete de la aplicación se queda.
        let foreign = dir.join("notes.txt");
        fs::write(&foreign, "x").unwrap();
        drop(vault.create("pluton-control_2_amd64.deb").unwrap());
        assert!(!path.exists());
        assert!(foreign.exists());
        assert!(vault.create("../outside.deb").is_err());
    }

    #[test]
    fn dropping_a_cancelled_attempt_late_keeps_the_new_download() {
        let folder = Folder::new("retry");
        let dir = folder.0.join("updates");
        let vault = LocalPackages::assume(Some(dir.clone()), true);
        let cancelled = vault.create("pluton-control_1_amd64.deb").unwrap();
        let mut retried = vault.create("pluton-control_1_amd64.deb").unwrap();
        retried.write(b"abc").unwrap();

        drop(cancelled);

        assert!(retried.finish(ABC).is_ok());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn a_link_in_place_of_the_package_is_not_accepted() {
        let folder = Folder::new("link");
        let real = folder.0.join("real");
        fs::write(&real, "abc").unwrap();
        let link = folder.0.join("example.deb");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let vault = LocalPackages::assume(Some(folder.0.clone()), true);

        assert!(vault.sha256(&link).is_err());
    }

    #[test]
    fn only_the_executable_that_dpkg_installed_counts() {
        let folder = Folder::new("dpkg");
        let list = folder.0.join("list");
        let installed = Path::new("/usr/bin/example");
        fs::write(&list, "/.\n/usr\n/usr/bin/example\n").unwrap();

        assert!(installed_by_dpkg(Some(installed), installed, &list));
        let built = folder.0.join("example");
        assert!(!installed_by_dpkg(Some(&built), installed, &list));
        assert!(!installed_by_dpkg(None, installed, &list));
        assert!(!installed_by_dpkg(Some(installed), installed, &built));
        fs::write(&list, "/usr/bin/example-other\n").unwrap();
        assert!(!installed_by_dpkg(Some(installed), installed, &list));
        assert_eq!(LocalPackages::assume(None, false).arch(), None);
    }

    #[test]
    fn the_folder_is_in_the_cache() {
        let home = Path::new("/home/example");
        assert_eq!(
            updates_dir(None, Some(home)),
            Some(home.join(".cache/pluton-control/updates"))
        );
        assert_eq!(
            updates_dir(Some(Path::new("relative")), Some(home)),
            updates_dir(None, Some(home))
        );
    }
}

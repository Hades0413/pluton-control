//! «Mi PC»: solo lectura de archivos del sistema. Sin privilegios y sin ejecutar ningún programa.
//!
//! - Discos: `/proc/self/mounts` y `statvfs`, solo sistemas de archivos locales (uno de red podría no responder).
//! - Memoria y tiempo encendido: `/proc/meminfo` y `/proc/uptime`.
//! - Reinicio pendiente: `/var/run/reboot-required`, que crean los paquetes de Debian y Ubuntu.
//! - Actualizaciones: `/var/lib/update-notifier/updates-available`, el texto que escribe `update-notifier-common`
//!   en Ubuntu. Está en el idioma del sistema, así que se muestra tal cual en vez de interpretarlo.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use pluton_application::ports::SystemProbe;
use pluton_domain::pc::{Disk, Memory, PcStatus, UpdatesNotice};
use pluton_domain::time::Timestamp;

/// Lo más que se espera a que responda el disco.
const PATIENCE: Duration = Duration::from_secs(5);
const MAX_FILE: u64 = 64 * 1024;
const MAX_DISKS: usize = 20;
const MAX_LINES: usize = 8;
const MAX_LINE: usize = 200;
const LOCAL_FILESYSTEMS: [&str; 10] = [
    "ext2", "ext3", "ext4", "btrfs", "xfs", "f2fs", "vfat", "exfat", "ntfs3", "fuseblk",
];
const UPDATES: &str = "var/lib/update-notifier/updates-available";
const REBOOT: &str = "var/run/reboot-required";
/// Solo donde hay `dpkg` tiene sentido que falte el aviso de reinicio.
const DPKG: &str = "var/lib/dpkg";

/// Bytes totales y disponibles para quien no es administrador.
type Space = fn(&Path) -> Option<(u64, u64)>;

#[derive(Debug, Clone)]
pub struct LocalSystem {
    root: PathBuf,
    space: Space,
}

impl Default for LocalSystem {
    fn default() -> Self {
        Self::new(PathBuf::from("/"), statvfs)
    }
}

fn statvfs(path: &Path) -> Option<(u64, u64)> {
    let found = rustix::fs::statvfs(path).ok()?;
    Some((
        found.f_blocks.saturating_mul(found.f_frsize),
        found.f_bavail.saturating_mul(found.f_frsize),
    ))
}

impl LocalSystem {
    /// `root` es `/` en la aplicación; en las pruebas, una carpeta falsa.
    #[must_use]
    pub fn new(root: PathBuf, space: Space) -> Self {
        Self { root, space }
    }

    fn text(&self, path: &str) -> Option<String> {
        let mut text = Vec::new();
        File::open(self.root.join(path))
            .ok()?
            .take(MAX_FILE)
            .read_to_end(&mut text)
            .ok()?;
        Some(String::from_utf8_lossy(&text).into_owned())
    }

    fn disks(&self) -> Vec<Disk> {
        let mut seen = HashSet::new();
        let mounts = self.text("proc/self/mounts").unwrap_or_default();
        mounts
            .lines()
            .filter_map(|line| {
                let mut fields = line.split(' ');
                let (device, mount, kind) = (fields.next()?, fields.next()?, fields.next()?);
                // El mismo dispositivo montado dos veces es el mismo disco.
                if !LOCAL_FILESYSTEMS.contains(&kind) || !seen.insert(device.to_owned()) {
                    return None;
                }
                let mount = unescaped(mount);
                let (total, available) =
                    (self.space)(&self.root.join(mount.trim_start_matches('/')))?;
                (total > 0).then(|| Disk {
                    mount: without_names(&mount),
                    total,
                    available: available.min(total),
                })
            })
            .take(MAX_DISKS)
            .collect()
    }

    fn memory(&self) -> Option<Memory> {
        let text = self.text("proc/meminfo")?;
        let kib = |name: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()?
                .checked_mul(1024)
        };
        let total = kib("MemTotal")?;
        let available = kib("MemAvailable")?;
        Some(Memory {
            total,
            available: available.min(total),
        })
    }

    fn uptime_secs(&self) -> Option<u64> {
        let text = self.text("proc/uptime")?;
        let seconds = text.split_whitespace().next()?;
        seconds.split('.').next()?.parse().ok()
    }

    fn reboot_required(&self) -> Option<bool> {
        match self.root.join(REBOOT).try_exists() {
            Ok(true) => Some(true),
            Ok(false) => self.root.join(DPKG).is_dir().then_some(false),
            Err(_) => None,
        }
    }

    fn updates(&self) -> Option<UpdatesNotice> {
        let lines: Vec<String> = self
            .text(UPDATES)?
            .lines()
            .map(|line| {
                line.chars()
                    .filter(|c| !c.is_control())
                    .take(MAX_LINE)
                    .collect::<String>()
                    .trim()
                    .to_owned()
            })
            .filter(|line| !line.is_empty())
            .take(MAX_LINES)
            .collect();
        let written_at = fs::metadata(self.root.join(UPDATES))
            .and_then(|found| found.modified())
            .ok()
            .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
            .and_then(|at| i64::try_from(at.as_secs()).ok())
            .map(Timestamp);
        (!lines.is_empty()).then_some(UpdatesNotice { lines, written_at })
    }

    fn status(&self) -> PcStatus {
        PcStatus {
            disks: self.disks(),
            memory: self.memory(),
            uptime_secs: self.uptime_secs(),
            reboot_required: self.reboot_required(),
            updates: self.updates(),
        }
    }
}

/// `/proc/self/mounts` escribe los espacios y otros signos en octal (`\040`).
fn unescaped(mount: &str) -> String {
    let mut bytes = Vec::with_capacity(mount.len());
    let mut rest = mount.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        let code = (first == b'\\')
            .then(|| tail.get(..3))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        if let Some(byte) = code {
            bytes.push(byte);
            rest = &tail[3..];
        } else {
            bytes.push(first);
            rest = tail;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Los puntos de montaje de `/media`, `/run/media` y `/home` llevan el nombre de la persona: se quita.
fn without_names(mount: &str) -> String {
    for prefix in ["/run/media/", "/media/"] {
        if let Some(rest) = mount.strip_prefix(prefix) {
            // `/media/<persona>/<disco>` o `/media/<disco>`.
            let shown = rest.split_once('/').map_or(rest, |(_, disk)| disk);
            return format!("{prefix}…/{shown}");
        }
    }
    if let Some(rest) = mount.strip_prefix("/home/") {
        rest.split_once('/')
            .map_or_else(|| "~".to_owned(), |(_, below)| format!("~/{below}"))
    } else {
        mount.to_owned()
    }
}

impl SystemProbe for LocalSystem {
    async fn read(&self) -> PcStatus {
        let system = self.clone();
        let work = tokio::task::spawn_blocking(move || system.status());
        if let Ok(Ok(status)) = tokio::time::timeout(PATIENCE, work).await {
            status
        } else {
            tracing::warn!("the system could not be read in time");
            PcStatus::default()
        }
    }
}

#[cfg(test)]
#[path = "system/tests.rs"]
mod tests;

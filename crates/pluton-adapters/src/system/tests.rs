//! Siempre con una raíz falsa: nunca se mira el equipo donde corren las pruebas.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use pluton_application::ports::SystemProbe;
use pluton_domain::pc::{Memory, PcStatus};

use super::{LocalSystem, unescaped, without_names};

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "pluton-system-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        Self(std::env::temp_dir().join(name))
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn space(path: &Path) -> Option<(u64, u64)> {
    // Fuera de la raíz falsa no hay nada: ninguna prueba mira el equipo.
    path.to_string_lossy()
        .contains("pluton-system-test")
        .then_some((1000, 250))
}

async fn read(folder: &Folder) -> PcStatus {
    LocalSystem::new(folder.0.clone(), space).read().await
}

#[tokio::test]
async fn reads_disks_memory_uptime_reboot_and_the_updates_notice() {
    let folder = Folder::new();
    folder.write(
        "proc/self/mounts",
        "/dev/sda1 / ext4 rw 0 0\n\
         /dev/sda1 /var/snap ext4 rw 0 0\n\
         tmpfs /run tmpfs rw 0 0\n\
         server:/share /mnt/share nfs rw 0 0\n\
         /dev/sdb1 /media/someone/Data\\040Disk ext4 rw 0 0\n",
    );
    folder.write("proc/meminfo", "MemTotal:  2048 kB\nMemAvailable: 512 kB\n");
    folder.write("proc/uptime", "3661.52 100.0\n");
    folder.write("var/run/reboot-required", "");
    folder.write(
        "var/lib/update-notifier/updates-available",
        "\n5 updates can be applied.\n\n2 of them are security updates.\n",
    );

    let status = read(&folder).await;

    let mounts: Vec<&str> = status
        .disks
        .iter()
        .map(|disk| disk.mount.as_str())
        .collect();
    assert_eq!(mounts, ["/", "/media/…/Data Disk"]);
    assert_eq!(
        (status.disks[0].total, status.disks[0].available),
        (1000, 250)
    );
    assert_eq!(
        status.memory,
        Some(Memory {
            total: 2048 * 1024,
            available: 512 * 1024
        })
    );
    assert_eq!(status.uptime_secs, Some(3661));
    assert_eq!(status.reboot_required, Some(true));
    let updates = status.updates.unwrap();
    assert_eq!(
        updates.lines,
        [
            "5 updates can be applied.",
            "2 of them are security updates."
        ]
    );
    assert!(updates.written_at.is_some());
}

#[tokio::test]
async fn what_cannot_be_known_stays_empty_instead_of_saying_all_is_well() {
    let folder = Folder::new();
    folder.write("proc/meminfo", "MemTotal: 2048 kB\n");

    assert_eq!(read(&folder).await, PcStatus::default());

    // Con `dpkg`, que no haya aviso sí significa que no hace falta reiniciar.
    fs::create_dir_all(folder.0.join("var/lib/dpkg")).unwrap();
    assert_eq!(read(&folder).await.reboot_required, Some(false));
}

#[test]
fn mount_points_never_carry_the_name_of_the_person() {
    for (mount, shown) in [
        ("/media/someone/Disk", "/media/…/Disk"),
        ("/run/media/someone/Disk", "/run/media/…/Disk"),
        ("/media/cdrom", "/media/…/cdrom"),
        ("/home/someone", "~"),
        ("/home/someone/data", "~/data"),
        ("/home", "/home"),
        ("/srv/data", "/srv/data"),
    ] {
        assert_eq!(without_names(mount), shown);
    }
    assert_eq!(unescaped("/a\\040b\\134c\\"), "/a b\\c\\");
}

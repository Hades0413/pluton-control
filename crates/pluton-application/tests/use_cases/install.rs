//! Descargar y comprobar el paquete de una versión nueva.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use pluton_application::ports::{FetchError, PackageVault, PackageWriter, VaultError};
use pluton_application::{DownloadUpdate, InstallError, ReadyPackage, verify_package};
use pluton_domain::link::GitHubUrl;
use pluton_domain::release::{MAX_PACKAGE, Package, Release};
use pluton_domain::sync::SyncError;

use crate::fakes::{FakeGitHub, block_on, lock};

const NAME: &str = "pluton-control_9.0.0_amd64.deb";
/// La suma que el almacén falso da a `package`.
const SUM: &str = "0000000000000000000000000000000000000000000000000000000000000007";

/// La «suma» es la longitud: basta para distinguir un contenido de otro.
fn sum(bytes: &[u8]) -> String {
    format!("{:064}", bytes.len())
}

#[derive(Default)]
struct Vault {
    installed_from_elsewhere: bool,
    saved: Mutex<Vec<u8>>,
}

struct Writer<'a>(&'a Vault, Vec<u8>);

impl PackageWriter for Writer<'_> {
    fn write(&mut self, chunk: &[u8]) -> Result<(), VaultError> {
        self.1.extend_from_slice(chunk);
        Ok(())
    }

    fn finish(self, expected: &str) -> Result<PathBuf, InstallError> {
        if sum(&self.1) != expected {
            return Err(InstallError::Unverified);
        }
        *lock(&self.0.saved) = self.1;
        Ok(PathBuf::from("/cache/example.deb"))
    }
}

impl<'v> PackageVault for &'v Vault {
    type Writer = Writer<'v>;

    fn arch(&self) -> Option<&'static str> {
        (!self.installed_from_elsewhere).then_some("amd64")
    }

    fn create(&self, _name: &str) -> Result<Self::Writer, VaultError> {
        Ok(Writer(self, Vec::new()))
    }

    fn sha256(&self, _path: &Path) -> Result<String, VaultError> {
        Ok(sum(&lock(&self.saved)))
    }
}

fn published(version: &str) -> FakeGitHub {
    let github = FakeGitHub::default();
    {
        let mut remote = lock(&github.0);
        remote.release = Some(Ok(Some(Release {
            version: version.to_owned(),
            published_at: None,
            notes: String::new(),
            notes_truncated: false,
            url: GitHubUrl::token_settings(),
        })));
        remote.package = Some(Package {
            version: version.to_owned(),
            name: NAME.to_owned(),
            size: 7,
            digest: Some(SUM.to_owned()),
        });
        remote.sums = format!("{SUM}  {NAME}\n");
        remote.asset = b"package".to_vec();
    }
    github
}

fn download(github: &FakeGitHub, vault: &Vault) -> Result<ReadyPackage, InstallError> {
    let use_case = DownloadUpdate {
        source: github,
        vault: &vault,
        current: "1.0.0",
    };
    block_on(use_case.execute(|_, _| ()))
}

#[test]
fn the_package_is_saved_once_it_matches_the_published_sum() {
    let (github, vault) = (published("9.0.0"), Vault::default());
    let seen = Mutex::new(Vec::new());
    let use_case = DownloadUpdate {
        source: &github,
        vault: &&vault,
        current: "1.0.0",
    };

    let ready = block_on(use_case.execute(|received, total| lock(&seen).push((received, total))));

    assert_eq!(ready.unwrap().sha256, SUM);
    assert_eq!(*lock(&vault.saved), b"package");
    assert_eq!(*lock(&seen), [(0, 7), (3, 7), (7, 7)]);
}

#[test]
fn nothing_is_asked_when_it_was_not_installed_from_the_package() {
    let github = published("9.0.0");
    let vault = Vault {
        installed_from_elsewhere: true,
        ..Vault::default()
    };

    assert_eq!(download(&github, &vault), Err(InstallError::Unsupported));
    assert_eq!(lock(&github.0).calls.len(), 0);
}

#[test]
fn neither_an_equal_nor_an_older_version_is_downloaded() {
    for version in ["1.0.0", "0.9.0"] {
        let github = published(version);
        assert_eq!(
            download(&github, &Vault::default()),
            Err(InstallError::Unavailable)
        );
        assert_eq!(lock(&github.0).calls, ["latest_release"]);
    }
}

#[test]
fn what_does_not_match_is_not_saved() {
    let other = "1".repeat(64);
    let cases: [&dyn Fn(&mut crate::fakes::Remote); 4] = [
        &|remote| remote.sums = format!("{other}  {NAME}\n"),
        &|remote| remote.sums = format!("{SUM}  other.deb\n"),
        &|remote| remote.package.as_mut().unwrap().digest = Some("1".repeat(64)),
        &|remote| remote.asset = b"package and more".to_vec(),
    ];
    for change in cases {
        let (github, vault) = (published("9.0.0"), Vault::default());
        change(&mut lock(&github.0));

        assert_eq!(download(&github, &vault), Err(InstallError::Unverified));
        assert_eq!(lock(&vault.saved).len(), 0);
    }
}

#[test]
fn a_package_over_the_limit_or_a_broken_download_is_not_saved() {
    let (github, vault) = (published("9.0.0"), Vault::default());
    lock(&github.0).package.as_mut().unwrap().size = MAX_PACKAGE + 1;
    assert_eq!(download(&github, &vault), Err(InstallError::Unavailable));

    let github = published("9.0.0");
    let failure = FetchError::Failed(SyncError::Network);
    lock(&github.0).download_error = Some(failure);
    assert_eq!(
        download(&github, &vault),
        Err(InstallError::Source(failure))
    );
    assert_eq!(lock(&vault.saved).len(), 0);
}

#[test]
fn before_opening_it_must_still_be_newer_and_the_same_file() {
    let vault = Vault {
        saved: Mutex::new(b"package".to_vec()),
        ..Vault::default()
    };
    let ready = ReadyPackage {
        version: "9.0.0".to_owned(),
        path: PathBuf::from("/cache/example.deb"),
        sha256: SUM.to_owned(),
    };

    assert_eq!(verify_package(&&vault, "1.0.0", &ready), Ok(()));
    assert_eq!(
        verify_package(&&vault, "9.0.0", &ready),
        Err(InstallError::Unavailable)
    );
    lock(&vault.saved).push(b'!');
    assert_eq!(
        verify_package(&&vault, "1.0.0", &ready),
        Err(InstallError::Unverified)
    );
}

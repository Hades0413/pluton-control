//! Los adaptadores reales, creados una sola vez.

use std::env;
use std::path::PathBuf;

use pluton_adapters::{
    CacheError, GitHubClient, LocalConfig, SecretServiceStore, SqliteRepository, SystemClock,
    cache_path, labels_path,
};
use pluton_contract::ErrorCodeDto;

use crate::backend::{Core, Ports};

pub struct System;

impl Ports for System {
    type GitHub = GitHubClient;
    type Secrets = SecretServiceStore;
    type Data = SqliteRepository;
    type Config = LocalConfig;
    type Clock = SystemClock;
}

fn directory(variable: &str) -> Option<PathBuf> {
    env::var_os(variable).map(PathBuf::from)
}

/// Bloquea (disco y certificados): se llama desde un hilo propio.
pub fn open() -> Result<Core<System>, ErrorCodeDto> {
    let home = directory("HOME");
    let path = cache_path(directory("XDG_DATA_HOME").as_deref(), home.as_deref())
        .ok_or(ErrorCodeDto::CacheUnavailable)?;
    let data = SqliteRepository::open(&path).map_err(|error| {
        tracing::warn!(%error, "the application starts without data");
        match error {
            CacheError::InUse => ErrorCodeDto::CacheInUse,
            CacheError::Unavailable => ErrorCodeDto::CacheUnavailable,
        }
    })?;
    let github = GitHubClient::new().map_err(|_| ErrorCodeDto::StartupFailed)?;
    Ok(Core {
        cache_recreated: data.was_recreated(),
        github,
        secrets: SecretServiceStore::new(),
        data,
        config: LocalConfig::new(labels_path(
            directory("XDG_CONFIG_HOME").as_deref(),
            home.as_deref(),
        )),
        clock: SystemClock,
    })
}

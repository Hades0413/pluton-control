//! «Mi PC»: cómo está este equipo, solo para mirar. Lo que no se puede saber queda en `None`.

use crate::time::Timestamp;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    /// Dónde está montado, sin el nombre de la persona.
    pub mount: String,
    pub total: u64,
    pub available: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub total: u64,
    pub available: u64,
}

/// Lo que dice el aviso de actualizaciones del sistema, tal cual.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdatesNotice {
    pub lines: Vec<String>,
    /// Cuándo se escribió: puede estar atrasado.
    pub written_at: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PcStatus {
    pub disks: Vec<Disk>,
    pub memory: Option<Memory>,
    pub uptime_secs: Option<u64>,
    pub reboot_required: Option<bool>,
    pub updates: Option<UpdatesNotice>,
}

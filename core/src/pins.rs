//! Закреплённые версии ядер. Единственный машиночитаемый источник — `versions.toml`
//! в корне репозитория; тест `pins_match_versions_toml` ловит рассинхрон.
use std::path::Path;
use std::process::Command;

use crate::adapter::AdapterError;

pub const CA_WANT: &str = "0.3.0";
pub const MLOG_WANT: &str = "0.40.1";

/// Строка версии движка: `craft-anything-cli 0.3.0`.
pub fn ca_version(binary: &Path) -> std::io::Result<String> {
    let out = Command::new(binary).arg("--version").output()?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Бинарник без совпадения версии в работу не попадает (ADR: версионный пиннинг).
pub fn ensure_ca_version(binary: &Path) -> Result<(), AdapterError> {
    let line = ca_version(binary).map_err(AdapterError::Io)?;
    match line.split_whitespace().last() {
        Some(got) if got == CA_WANT => Ok(()),
        other => Err(AdapterError::VersionMismatch {
            got: other.unwrap_or("<нет вывода>").to_string(),
            want: CA_WANT.to_string(),
        }),
    }
}

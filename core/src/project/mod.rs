//! Н1.1 (1.9): модель проекта — офлайн-папка с фиксированной структурой.
//! Цели, прогоны, отчёты и входящие вопросы живут отдельно; журнал решений — append-only.
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::adapter::AdapterError;
use crate::pins;

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectMeta {
    pub schema: u8,
    pub name: String,
    pub created: String,
    pub engine_pin: String,
    pub policy_pin: String,
    /// Таксономия, утверждённая человеком (Н1.4): `id@version`; до утверждения — нет.
    #[serde(default)]
    pub taxonomy_pin: Option<String>,
}

pub struct Project {
    pub root: PathBuf,
    pub meta: ProjectMeta,
}

impl Project {
    pub const DIRS: [&'static str; 5] = ["targets", "runs", "reports", "inbox", "cas"];

    pub fn create(root: &Path, name: &str) -> Result<Project, AdapterError> {
        for d in Self::DIRS {
            fs::create_dir_all(root.join(d))?;
        }
        let meta = ProjectMeta {
            schema: 1,
            name: name.to_string(),
            created: today(),
            engine_pin: pins::CA_WANT.to_string(),
            policy_pin: pins::MLOG_WANT.to_string(),
            taxonomy_pin: None,
        };
        let body = toml::to_string(&meta).map_err(|e| AdapterError::Project(e.to_string()))?;
        fs::write(root.join("project.toml"), body)?;
        let log = root.join("decisions.log");
        if !log.exists() {
            fs::write(log, "# Журнал решений проекта (append-only)\n")?;
        }
        Ok(Project { root: root.to_path_buf(), meta })
    }

    pub fn open(root: &Path) -> Result<Project, AdapterError> {
        let raw = fs::read_to_string(root.join("project.toml"))
            .map_err(|_| AdapterError::Project("project.toml не найден".into()))?;
        let meta: ProjectMeta =
            toml::from_str(&raw).map_err(|e| AdapterError::Project(e.to_string()))?;
        if meta.schema != 1 {
            return Err(AdapterError::Project(format!(
                "неподдерживаемая схема {}",
                meta.schema
            )));
        }
        Ok(Project { root: root.to_path_buf(), meta })
    }

    pub fn dir(&self, which: &str) -> PathBuf {
        self.root.join(which)
    }

    /// Append-only журнал решений человека (док. 06 §2.4: journal/).
    pub fn append_decision(&self, line: &str) -> Result<(), AdapterError> {
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.root.join("decisions.log"))?;
        writeln!(f, "{line}")?;
        Ok(())
    }

    /// Записать pin таксономии в project.toml (делает approve(), ворота Н1.4).
    pub fn pin_taxonomy(&self, pin: &str) -> Result<(), AdapterError> {
        let raw = fs::read_to_string(self.root.join("project.toml"))
            .map_err(|_| AdapterError::Project("project.toml не найден".into()))?;
        let mut meta: ProjectMeta =
            toml::from_str(&raw).map_err(|e| AdapterError::Project(e.to_string()))?;
        meta.taxonomy_pin = Some(pin.to_string());
        let body = toml::to_string(&meta).map_err(|e| AdapterError::Project(e.to_string()))?;
        fs::write(self.root.join("project.toml"), body)?;
        Ok(())
    }

    pub fn now_unix() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
}

/// Грегорианская дата из unix-времени (алгоритм Хиннанта), без внешних крейтов.
pub(crate) fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (y, m, d) = unix_to_ymd(secs);
    format!("{y:04}-{m:02}-{d:02}")
}

fn unix_to_ymd(secs: i64) -> (i64, u32, u32) {
    let days = secs.div_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unix_to_ymd_known_dates() {
        assert_eq!(unix_to_ymd(0), (1970, 1, 1));
        assert_eq!(unix_to_ymd(1764374400), (2025, 11, 29));
    }
}

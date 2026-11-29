//! Н1.1 (1.13): золотые фикстуры контракта «адаптер ↔ движок».
//! Снимок tools/list записан с реального бинарного пина; тест сравнивает живой
//! ответ движка с фикстурой — рассинхрон контракта ловится до релиза.
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::adapter::AdapterError;

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolsFixture {
    pub protocol: String,
    pub engine_version: String,
    pub tools: Vec<String>,
}

impl ToolsFixture {
    pub fn load(path: &Path) -> Result<Self, AdapterError> {
        let raw = fs::read_to_string(path)
            .map_err(|_| AdapterError::Project(format!("фикстура не найдена: {}", path.display())))?;
        serde_json::from_str(&raw).map_err(|e| AdapterError::Project(e.to_string()))
    }

    pub fn save(&self, path: &Path) -> Result<(), AdapterError> {
        let body = serde_json::to_string_pretty(self).map_err(|e| AdapterError::Project(e.to_string()))?;
        fs::write(path, body + "\n")?;
        Ok(())
    }
}

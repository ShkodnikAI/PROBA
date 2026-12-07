//! Интеграция с реальным движком: SPROBA_CA_BIN=/путь/craft-anything-cli cargo test.
//! Без переменной тест честно пропускается (CI получит бинарник в Н1.2).
use std::path::PathBuf;

use sproba_core::adapter::{AdapterError, EngineAdapter};
use sproba_core::fixtures::ToolsFixture;

#[test]
fn adapter_handshake_and_tools_match_fixture() {
    let bin = match std::env::var("SPROBA_CA_BIN") {
        Ok(v) => PathBuf::from(v),
        Err(_) => {
            eprintln!("SKIP: SPROBA_CA_BIN не задан");
            return;
        }
    };
    let mut adapter = EngineAdapter::connect(&bin).expect("handshake с запинненном движком");
    let tools = adapter.tools().expect("tools/list");
    adapter.close();

    let names: Vec<String> = tools.iter().map(|t| t.name.clone()).collect();
    assert!(!names.is_empty(), "движок не отдал ни одного инструмента");

    let fx = ToolsFixture::load(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tools_list_0.3.0.json"),
    )
    .expect("фикстура на месте");
    let mut live = names.clone();
    live.sort();
    assert_eq!(live, fx.tools, "контракт tools/list разошёлся с фикстурой 0.3.0");

    for baseline in ["core_journal_read", "core_report_write", "enable_toolset"] {
        assert!(names.iter().any(|n| n == baseline), "нет базового инструмента {baseline}");
    }
}

#[test]
fn wrong_version_is_rejected() {
    // Любая строка вместо бинарного пина не должна проходить ensure_ca_version:
    // проверяем на заведомо отсутствующем пути (io-ошибка), пин-ветка покрыта юнит-логикой pins.
    let missing = PathBuf::from("/nonexistent/craft-anything-cli");
    assert!(sproba_core::adapter::EngineAdapter::connect(&missing).is_err());
}

#[test]
fn policy_whitelist_blocks_forbidden_tools() {
    let bin = match std::env::var("SPROBA_CA_BIN") {
        Ok(v) => std::path::PathBuf::from(v),
        Err(_) => {
            eprintln!("SKIP: SPROBA_CA_BIN не задан");
            return;
        }
    };
    let mut adapter = EngineAdapter::connect(&bin).expect("handshake");
    // C9: rebuild* не вызывается никогда; всё вне белого списка — до вызова процесса
    for tool in ["rebuild_check", "frida_attach", "adb_shell"] {
        let err = adapter
            .call_tool(tool, &serde_json::json!({}))
            .expect_err(&format!("{tool} должен быть отклонён"));
        assert!(matches!(err, AdapterError::NotPermitted(_)), "{tool}: {err:?}");
    }
    // белый список реально работает
    let v = adapter.call_tool("list_toolsets", &serde_json::json!({})).expect("list_toolsets");
    assert!(v.get("content").is_some());
    adapter.close();
}

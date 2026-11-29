//! Пины кода и versions.toml не должны разъезжаться.
use sproba_core::pins;

#[test]
fn pins_match_versions_toml() {
    let raw = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../versions.toml"),
    )
    .expect("versions.toml в корне репозитория");
    assert!(
        raw.contains(&format!("version = \"{}\"", pins::CA_WANT)),
        "versions.toml: версия craft-anything разошлась с pins::CA_WANT"
    );
    assert!(
        raw.contains(&format!("version = \"{}\"", pins::MLOG_WANT)),
        "versions.toml: версия mlog разошлась с pins::MLOG_WANT"
    );
}

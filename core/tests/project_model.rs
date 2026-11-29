use sproba_core::project::Project;

#[test]
fn create_open_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("my-project");
    let p = Project::create(&root, "my-project").expect("создание");
    for d in Project::DIRS {
        assert!(p.dir(d).is_dir(), "нет каталога {d}");
    }
    assert!(root.join("decisions.log").is_file());

    let opened = Project::open(&root).expect("открытие");
    assert_eq!(opened.meta, p.meta);
    assert_eq!(opened.meta.schema, 1);
    assert_eq!(opened.meta.engine_pin, "0.3.0");
}

#[test]
fn open_without_toml_fails() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(Project::open(tmp.path()).is_err());
}

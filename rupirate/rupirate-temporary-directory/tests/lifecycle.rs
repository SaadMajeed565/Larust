use rupirate_temporary_directory::TemporaryDirectory;

#[test]
fn lifecycle_create_use_delete() {
    let path;
    {
        let dir = TemporaryDirectory::new().unwrap();
        path = dir.path().to_path_buf();
        std::fs::write(path.join("a.txt"), "x").unwrap();
        assert!(path.join("a.txt").exists());
    }
    assert!(!path.exists());
}

#[test]
fn keep_preserves_the_directory() {
    let dir = TemporaryDirectory::with_prefix("it-test").unwrap();
    let path = dir.keep();
    assert!(path.is_dir());
    std::fs::remove_dir_all(&path).unwrap();
}

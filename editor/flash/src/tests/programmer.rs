use super::*;

#[test]
fn read_rejects_an_existing_backup_before_touching_the_port() {
    let folder = tempfile::tempdir().unwrap();
    let destination = folder.path().join("backup.bin");
    std::fs::write(&destination, b"existing backup").unwrap();
    let operation = Operation::ReadFlash(destination.clone());

    let error = run(&operation, "", Duration::ZERO, |_| {
        panic!("started serial I/O")
    })
    .unwrap_err();
    assert!(error.to_string().contains("Output already exists"));
    assert_eq!(std::fs::read(destination).unwrap(), b"existing backup");
}

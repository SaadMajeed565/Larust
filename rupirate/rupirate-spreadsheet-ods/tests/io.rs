use rupirate_spreadsheet_ods::{Ods, OdsError};

fn rows() -> Vec<Vec<String>> {
    vec![
        vec!["name".to_string(), "age".to_string()],
        vec!["Ada".to_string(), "36".to_string()],
    ]
}

#[test]
fn ods_round_trip_through_public_api() {
    let path = std::env::temp_dir().join("rupirate-ods-it.ods");
    Ods::write(&path, "People", &rows()).unwrap();
    let sheet = Ods::read(&path).unwrap();
    assert_eq!(sheet.name, "People");
    assert_eq!(sheet.rows, rows());
    let _ = std::fs::remove_file(&path);
}

#[test]
fn invalid_bytes_are_rejected() {
    assert!(matches!(
        Ods::read_bytes(b"not an ods file").unwrap_err(),
        OdsError::Invalid(_)
    ));
}

use rupirate_simple_excel::{Sheet, SimpleExcel};

fn rows() -> Vec<Vec<String>> {
    vec![
        vec!["name".to_string(), "age".to_string()],
        vec!["Ada".to_string(), "36".to_string()],
    ]
}

#[test]
fn csv_round_trip_through_public_api() {
    let path = std::env::temp_dir().join("rupirate-simple-excel-it.csv");
    SimpleExcel::write(&path, &Sheet::new("People", rows())).unwrap();
    let sheet = SimpleExcel::read(&path).unwrap();
    assert_eq!(sheet.rows, rows());
    let _ = std::fs::remove_file(&path);
}

#[test]
fn xlsx_round_trip_through_public_api() {
    let path = std::env::temp_dir().join("rupirate-simple-excel-it.xlsx");
    SimpleExcel::write(&path, &Sheet::new("People", rows())).unwrap();
    let sheet = SimpleExcel::read(&path).unwrap();
    assert_eq!(sheet.rows, rows());
    let _ = std::fs::remove_file(&path);
}

use rupirate_db_dumper::{DbDumperError, Dumper, MysqlDumper, PostgresDumper, SqliteDumper};

#[test]
fn command_lines_do_not_leak_passwords() {
    let cmd = MysqlDumper::new("app")
        .password("hunter2")
        .host("db.internal")
        .command_line();
    assert!(!cmd.iter().any(|a| a.contains("hunter2")));
    assert!(cmd.contains(&"--host=db.internal".to_string()));
}

#[test]
fn postgres_command_line() {
    let cmd = PostgresDumper::new("app").username("pg").command_line();
    assert_eq!(cmd[0], "pg_dump");
    assert!(cmd.contains(&"--username=pg".to_string()));
}

#[test]
fn sqlite_command_line() {
    let cmd = SqliteDumper::new("/tmp/x.db").command_line();
    assert_eq!(cmd[2], ".dump");
}

#[test]
fn missing_binaries_are_reported() {
    assert!(matches!(
        MysqlDumper::new("db")
            .binary("no-such-mysqldump")
            .dump_to_string()
            .unwrap_err(),
        DbDumperError::BinaryNotFound(_)
    ));
    assert!(matches!(
        SqliteDumper::new("/tmp/x.db")
            .sqlite_binary("no-such-sqlite3")
            .dump_to_string()
            .unwrap_err(),
        DbDumperError::BinaryNotFound(_)
    ));
}

#[test]
fn debug_output_redacts_passwords() {
    // QA Phase 4: Debug must never print the database password.
    let mysql = MysqlDumper::new("app")
        .password("hunter2")
        .username("root");
    let debug = format!("{mysql:?}");
    assert!(
        !debug.contains("hunter2"),
        "MysqlDumper Debug leaked password: {debug}"
    );
    let pg = PostgresDumper::new("app").password("hunter2");
    let debug = format!("{pg:?}");
    assert!(
        !debug.contains("hunter2"),
        "PostgresDumper Debug leaked password: {debug}"
    );
}

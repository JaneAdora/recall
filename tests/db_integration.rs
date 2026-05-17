mod fixture;

use rusqlite::Connection;

#[test]
fn fixture_db_has_ten_sessions() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = Connection::open(&path).unwrap();
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 10);
}

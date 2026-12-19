//! End-to-end integration tests: synthetic DBF/FPT files -> SQLite.

mod common;

use common::{
    cleanup, dupes_dbf, foxpro_dbf, foxpro_fpt, normalize_dbf, plain_dbf, ru_date_dbf, temp_path,
    text2int_dbf,
};
use dbf2sqlite::dbf::DbfType;
use dbf2sqlite::{
    Args, CliEncoding, ColumnStat, DbfReader, MemoReader, SqliteWriter, column_uniqueness,
    format_column_stats, run,
};
use rusqlite::Connection;

fn row_count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn plain_dbf_to_sqlite() {
    let dbf_path = temp_path("plain.dbf");
    std::fs::write(&dbf_path, plain_dbf()).unwrap();
    let db_path = temp_path("plain.sqlite");
    let _ = std::fs::remove_file(&db_path);

    let reader = DbfReader::open(dbf_path.to_str().unwrap()).unwrap();
    assert_eq!(reader.header.record_count, 3);
    assert_eq!(reader.fields.len(), 4);

    let mut writer =
        SqliteWriter::new(db_path.to_str().unwrap(), "people", &reader.fields, 100).unwrap();
    let mut imported = 0;
    for rec in reader.records(dbf_path.to_str().unwrap(), None).unwrap() {
        writer.insert_record(&rec.unwrap(), &[]).unwrap();
        imported += 1;
    }
    writer.finish().unwrap();
    assert_eq!(imported, 2); // deleted record is skipped

    let conn = Connection::open(&db_path).unwrap();
    assert_eq!(row_count(&conn, "people"), 2);

    let (name, num, born, active): (String, f64, String, i64) = conn
        .query_row(
            "SELECT name, age, born, active FROM people WHERE rowid = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(name, "ALICE");
    assert_eq!(num, 42.0);
    assert_eq!(born, "1980-01-15");
    assert_eq!(active, 1);

    let (name2, born2, active2): (String, String, i64) = conn
        .query_row(
            "SELECT name, born, active FROM people WHERE rowid = 2",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(name2, "BOB");
    assert_eq!(born2, ""); // 00000000 decodes to None -> empty string
    assert_eq!(active2, 0);

    cleanup(&[dbf_path, db_path]);
}

#[test]
fn foxpro_memo_to_sqlite() {
    let dbf_path = temp_path("memo.dbf");
    let fpt_path = temp_path("memo.fpt");
    std::fs::write(&dbf_path, foxpro_dbf()).unwrap();
    std::fs::write(&fpt_path, foxpro_fpt()).unwrap();
    let db_path = temp_path("memo.sqlite");
    let _ = std::fs::remove_file(&db_path);

    let reader = DbfReader::open(dbf_path.to_str().unwrap()).unwrap();
    assert!(matches!(reader.fields[1].field_type, DbfType::Memo));

    let memo = MemoReader::open(fpt_path.to_str().unwrap(), reader.header.version, None).unwrap();

    let mut writer =
        SqliteWriter::new(db_path.to_str().unwrap(), "notes", &reader.fields, 100).unwrap();
    assert_eq!(writer.memo_fields(), [1]);

    for rec in reader.records(dbf_path.to_str().unwrap(), None).unwrap() {
        let rec = rec.unwrap();
        let block: i32 = rec[1].as_deref().unwrap().parse().unwrap();
        let text = memo.read_memo_packed(block).unwrap();
        writer.insert_record(&rec, &[text]).unwrap();
    }
    writer.finish().unwrap();

    let conn = Connection::open(&db_path).unwrap();
    let note1: String = conn
        .query_row("SELECT note FROM notes WHERE rowid = 1", [], |r| r.get(0))
        .unwrap();
    let note2: String = conn
        .query_row("SELECT note FROM notes WHERE rowid = 2", [], |r| r.get(0))
        .unwrap();
    assert_eq!(note1, "John's note");
    assert_eq!(note2, "Jane's note");

    cleanup(&[dbf_path, fpt_path, db_path]);
}

#[test]
fn two_tables_in_one_database() {
    let dbf_path = temp_path("multi_src.dbf");
    std::fs::write(&dbf_path, plain_dbf()).unwrap();
    let db_path = temp_path("multi.sqlite");
    let _ = std::fs::remove_file(&db_path);

    let reader = DbfReader::open(dbf_path.to_str().unwrap()).unwrap();
    for table in ["t1", "t2"] {
        let mut writer =
            SqliteWriter::new(db_path.to_str().unwrap(), table, &reader.fields, 100).unwrap();
        for rec in reader.records(dbf_path.to_str().unwrap(), None).unwrap() {
            writer.insert_record(&rec.unwrap(), &[]).unwrap();
        }
        writer.finish().unwrap();
    }

    let conn = Connection::open(&db_path).unwrap();
    assert_eq!(row_count(&conn, "t1"), 2);
    assert_eq!(row_count(&conn, "t2"), 2);

    cleanup(&[dbf_path, db_path]);
}

#[test]
fn run_with_drop_table_keeps_single_copy() {
    let dbf_path = temp_path("run.dbf");
    std::fs::write(&dbf_path, plain_dbf()).unwrap();
    let db_path = temp_path("run.sqlite");
    let _ = std::fs::remove_file(&db_path);

    let args = || Args {
        dbf_files: vec![dbf_path.to_string_lossy().into_owned()],
        output: Some(db_path.to_string_lossy().into_owned()),
        table: vec!["people".to_string()],
        memo: Vec::new(),
        encoding: CliEncoding::Cp1251,
        batch_size: 100,
        progress: false,
        drop_table: true,
        index: Vec::new(),
        post_sql: Vec::new(),
        post_jin_sql: Vec::new(),
        post_jin_var: Vec::new(),
        change_type_col_sql: Vec::new(),
        text2int: Vec::new(),
        col_excl: Vec::new(),
        ru_chardate: Vec::new(),
        norm_check: false,
        list_fields: false,
        limit: 0,
    };

    run(args()).unwrap();
    run(args()).unwrap();

    let conn = Connection::open(&db_path).unwrap();
    assert_eq!(row_count(&conn, "people"), 2); // not 4: table was reset

    cleanup(&[dbf_path, db_path]);
}

#[test]
fn run_change_type_col_sql_prints_sql_and_skips_import() {
    let dbf_path = temp_path("sqlgen.dbf");
    std::fs::write(&dbf_path, plain_dbf()).unwrap();
    let db_path = temp_path("sqlgen.sqlite");
    let _ = std::fs::remove_file(&db_path);

    run(Args {
        dbf_files: vec![dbf_path.to_string_lossy().into_owned()],
        output: Some(db_path.to_string_lossy().into_owned()),
        table: vec!["people".to_string()],
        memo: Vec::new(),
        encoding: CliEncoding::Cp1251,
        batch_size: 100,
        progress: false,
        drop_table: false,
        index: Vec::new(),
        post_sql: Vec::new(),
        post_jin_sql: Vec::new(),
        post_jin_var: Vec::new(),
        change_type_col_sql: vec!["age".to_string()],
        text2int: Vec::new(),
        col_excl: Vec::new(),
        ru_chardate: Vec::new(),
        norm_check: false,
        list_fields: false,
        limit: 0,
    })
    .unwrap();

    assert!(
        !db_path.exists(),
        "SQL generation mode must not create the database"
    );
    cleanup(&[dbf_path, db_path]);
}

#[test]
fn norm_check_counts_text_column_uniqueness() {
    let dbf_path = temp_path("dupes.dbf");
    std::fs::write(&dbf_path, dupes_dbf()).unwrap();

    let reader = DbfReader::open(dbf_path.to_str().unwrap()).unwrap();
    let stats = column_uniqueness(dbf_path.to_str().unwrap(), &reader, None).unwrap();
    assert_eq!(
        stats,
        vec![
            ColumnStat {
                name: "town".into(),
                total: 3,
                unique: 2,
                total_chars: 3
            },
            ColumnStat {
                name: "code".into(),
                total: 4,
                unique: 4,
                total_chars: 4
            },
        ]
    );

    let out = format_column_stats(&stats);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], "column, total, unique, unique%, score");
    fn fields(line: &str) -> Vec<&str> {
        line.split(',').map(str::trim).collect()
    }
    assert_eq!(fields(lines[1]), vec!["town", "3", "2", "66.67%", "1.00"]);
    assert_eq!(fields(lines[2]), vec!["code", "4", "4", "100.00%", "0.00"]);

    cleanup(&[dbf_path]);
}

#[test]
fn run_norm_check_skips_import() {
    let dbf_path = temp_path("norm_run.dbf");
    std::fs::write(&dbf_path, plain_dbf()).unwrap();
    let db_path = temp_path("norm_run.sqlite");
    let _ = std::fs::remove_file(&db_path);

    run(Args {
        dbf_files: vec![dbf_path.to_string_lossy().into_owned()],
        output: Some(db_path.to_string_lossy().into_owned()),
        table: Vec::new(),
        memo: Vec::new(),
        encoding: CliEncoding::Cp1251,
        batch_size: 100,
        progress: false,
        drop_table: false,
        index: Vec::new(),
        post_sql: Vec::new(),
        post_jin_sql: Vec::new(),
        post_jin_var: Vec::new(),
        change_type_col_sql: Vec::new(),
        text2int: Vec::new(),
        col_excl: Vec::new(),
        ru_chardate: Vec::new(),
        norm_check: true,
        list_fields: false,
        limit: 0,
    })
    .unwrap();

    assert!(
        !db_path.exists(),
        "--norm-check must not create the database"
    );
    cleanup(&[dbf_path, db_path]);
}

#[test]
fn run_executes_post_sql_files() {
    let dbf_path = temp_path("post.dbf");
    std::fs::write(&dbf_path, plain_dbf()).unwrap();
    let db_path = temp_path("post.sqlite");
    let sql_path = temp_path("post.sql");
    std::fs::write(
        &sql_path,
        "CREATE TABLE summary AS SELECT COUNT(*) AS total FROM people;\n\
         UPDATE people SET name = lower(name);",
    )
    .unwrap();
    let _ = std::fs::remove_file(&db_path);

    run(Args {
        dbf_files: vec![dbf_path.to_string_lossy().into_owned()],
        output: Some(db_path.to_string_lossy().into_owned()),
        table: vec!["people".to_string()],
        memo: Vec::new(),
        encoding: CliEncoding::Cp1251,
        batch_size: 100,
        progress: false,
        drop_table: false,
        index: Vec::new(),
        post_sql: vec![sql_path.to_string_lossy().into_owned()],
        post_jin_sql: Vec::new(),
        post_jin_var: Vec::new(),
        change_type_col_sql: Vec::new(),
        text2int: Vec::new(),
        col_excl: Vec::new(),
        ru_chardate: Vec::new(),
        norm_check: false,
        list_fields: false,
        limit: 0,
    })
    .unwrap();

    let conn = Connection::open(&db_path).unwrap();
    let total: i64 = conn
        .query_row("SELECT total FROM summary", [], |r| r.get(0))
        .unwrap();
    assert_eq!(total, 2);
    let name: String = conn
        .query_row("SELECT name FROM people WHERE rowid = 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(name, "alice");

    cleanup(&[dbf_path, db_path, sql_path]);
}

/// Heavy real-data test; run with `cargo test -- --ignored`.
#[test]
#[ignore = "converts ../card.dbf (14716 records, ~10s in debug)"]
fn card_dbf_real_data() {
    let card = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("card.dbf");
    assert!(card.exists(), "card.dbf not found at {}", card.display());

    let db_path = temp_path("card.sqlite");
    let _ = std::fs::remove_file(&db_path);

    let enc = encoding_rs::WINDOWS_1251;
    let reader = DbfReader::open(card.to_str().unwrap()).unwrap();
    assert_eq!(reader.header.record_count, 16186);

    let mut writer =
        SqliteWriter::new(db_path.to_str().unwrap(), "card", &reader.fields, 1000).unwrap();
    let mut imported = 0;
    for rec in reader.records(card.to_str().unwrap(), Some(enc)).unwrap() {
        writer.insert_record(&rec.unwrap(), &[]).unwrap();
        imported += 1;
    }
    writer.finish().unwrap();
    assert_eq!(imported, 14716); // deleted records skipped

    let conn = Connection::open(&db_path).unwrap();
    let family: String = conn
        .query_row("SELECT family FROM card WHERE rowid = 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(family, "Анисимова"); // CP1251 decoded to UTF-8
    let born: String = conn
        .query_row("SELECT dbirth FROM card WHERE rowid = 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(born, "2014-03-13");

    cleanup(&[db_path]);
}

#[test]
fn run_text2int_converts_columns_to_integer() {
    let dbf_path = temp_path("text2int.dbf");
    std::fs::write(&dbf_path, text2int_dbf(false)).unwrap();
    let db_path = temp_path("text2int.sqlite");
    let _ = std::fs::remove_file(&db_path);

    run(Args {
        dbf_files: vec![dbf_path.to_string_lossy().into_owned()],
        output: Some(db_path.to_string_lossy().into_owned()),
        table: vec!["nums".to_string()],
        memo: Vec::new(),
        encoding: CliEncoding::Cp1251,
        batch_size: 100,
        progress: false,
        drop_table: false,
        index: Vec::new(),
        post_sql: Vec::new(),
        post_jin_sql: Vec::new(),
        post_jin_var: Vec::new(),
        change_type_col_sql: Vec::new(),
        text2int: vec!["num".to_string()],
        col_excl: Vec::new(),
        ru_chardate: Vec::new(),
        norm_check: false,
        list_fields: false,
        limit: 0,
    })
    .unwrap();

    let conn = Connection::open(&db_path).unwrap();
    let decl: String = conn
        .query_row(
            "SELECT type FROM pragma_table_info('nums') WHERE name = 'num'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(decl, "INTEGER");

    let (ty, val): (String, i64) = conn
        .query_row(
            "SELECT typeof(num), num FROM nums WHERE rowid = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(ty, "integer");
    assert_eq!(val, 12_012_100_810_093_321);

    let ty2: String = conn
        .query_row("SELECT typeof(num) FROM nums WHERE rowid = 2", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(ty2, "null"); // empty cell -> NULL

    let (ty3, val3): (String, i64) = conn
        .query_row(
            "SELECT typeof(num), num FROM nums WHERE rowid = 3",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(ty3, "integer");
    assert_eq!(val3, -42);

    cleanup(&[dbf_path, db_path]);
}

#[test]
fn run_text2int_rejects_invalid_values_before_creating_db() {
    let dbf_path = temp_path("text2int_bad.dbf");
    std::fs::write(&dbf_path, text2int_dbf(true)).unwrap();
    let db_path = temp_path("text2int_bad.sqlite");
    let _ = std::fs::remove_file(&db_path);

    let err = run(Args {
        dbf_files: vec![dbf_path.to_string_lossy().into_owned()],
        output: Some(db_path.to_string_lossy().into_owned()),
        table: vec!["nums".to_string()],
        memo: Vec::new(),
        encoding: CliEncoding::Cp1251,
        batch_size: 100,
        progress: false,
        drop_table: false,
        index: Vec::new(),
        post_sql: Vec::new(),
        post_jin_sql: Vec::new(),
        post_jin_var: Vec::new(),
        change_type_col_sql: Vec::new(),
        text2int: vec!["num".to_string()],
        col_excl: Vec::new(),
        ru_chardate: Vec::new(),
        norm_check: false,
        list_fields: false,
        limit: 0,
    })
    .unwrap_err();

    let msg = format!("{err:#}");
    assert!(msg.contains("not a 64-bit signed integer"), "got: {msg}");
    assert!(msg.contains("12x"), "got: {msg}");
    assert!(
        !db_path.exists(),
        "database must not be created on validation error"
    );

    cleanup(&[dbf_path, db_path]);
}

#[test]
fn run_text2int_rejects_non_text_column() {
    let dbf_path = temp_path("text2int_numeric.dbf");
    std::fs::write(&dbf_path, plain_dbf()).unwrap();
    let db_path = temp_path("text2int_numeric.sqlite");
    let _ = std::fs::remove_file(&db_path);

    // AGE is a Numeric field, not a text column
    let err = run(Args {
        dbf_files: vec![dbf_path.to_string_lossy().into_owned()],
        output: Some(db_path.to_string_lossy().into_owned()),
        table: vec!["people".to_string()],
        memo: Vec::new(),
        encoding: CliEncoding::Cp1251,
        batch_size: 100,
        progress: false,
        drop_table: false,
        index: Vec::new(),
        post_sql: Vec::new(),
        post_jin_sql: Vec::new(),
        post_jin_var: Vec::new(),
        change_type_col_sql: Vec::new(),
        text2int: vec!["age".to_string()],
        col_excl: Vec::new(),
        ru_chardate: Vec::new(),
        norm_check: false,
        list_fields: false,
        limit: 0,
    })
    .unwrap_err();

    assert!(
        format!("{err:#}").contains("is not a text column"),
        "got: {err:#}"
    );
    assert!(!db_path.exists());

    cleanup(&[dbf_path, db_path]);
}

#[test]
fn run_col_excl_omits_columns_from_table() {
    let dbf_path = temp_path("colexcl.dbf");
    std::fs::write(&dbf_path, plain_dbf()).unwrap();
    let db_path = temp_path("colexcl.sqlite");
    let _ = std::fs::remove_file(&db_path);

    run(Args {
        dbf_files: vec![dbf_path.to_string_lossy().into_owned()],
        output: Some(db_path.to_string_lossy().into_owned()),
        table: vec!["people".to_string()],
        memo: Vec::new(),
        encoding: CliEncoding::Cp1251,
        batch_size: 100,
        progress: false,
        drop_table: false,
        index: Vec::new(),
        post_sql: Vec::new(),
        post_jin_sql: Vec::new(),
        post_jin_var: Vec::new(),
        change_type_col_sql: Vec::new(),
        text2int: Vec::new(),
        col_excl: vec!["age".to_string(), "active".to_string()],
        ru_chardate: Vec::new(),
        norm_check: false,
        list_fields: false,
        limit: 0,
    })
    .unwrap();

    let conn = Connection::open(&db_path).unwrap();
    let cols: Vec<String> = conn
        .prepare("SELECT name FROM pragma_table_info('people') ORDER BY cid")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert_eq!(cols, vec!["name", "born"]);

    let (name, born): (String, String) = conn
        .query_row("SELECT name, born FROM people WHERE rowid = 1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(name, "ALICE");
    assert_eq!(born, "1980-01-15");
    assert_eq!(row_count(&conn, "people"), 2);

    cleanup(&[dbf_path, db_path]);
}

#[test]
fn run_col_excl_validation_errors() {
    let dbf_path = temp_path("colexcl_bad.dbf");
    std::fs::write(&dbf_path, plain_dbf()).unwrap();

    let cases: [(&str, Vec<String>, Vec<String>, &str); 3] = [
        ("unknown", vec!["nope".to_string()], Vec::new(), "not found"),
        (
            "all",
            vec![
                "name".to_string(),
                "age".to_string(),
                "born".to_string(),
                "active".to_string(),
            ],
            Vec::new(),
            "all columns are excluded",
        ),
        (
            "conflict",
            vec!["name".to_string()],
            vec!["name".to_string()],
            "both --col-excl and --text2int",
        ),
    ];

    for (tag, col_excl, text2int, expected) in cases {
        let db_path = temp_path(&format!("colexcl_{tag}.sqlite"));
        let _ = std::fs::remove_file(&db_path);

        let err = run(Args {
            dbf_files: vec![dbf_path.to_string_lossy().into_owned()],
            output: Some(db_path.to_string_lossy().into_owned()),
            table: vec!["people".to_string()],
            memo: Vec::new(),
            encoding: CliEncoding::Cp1251,
            batch_size: 100,
            progress: false,
            drop_table: false,
            index: Vec::new(),
            post_sql: Vec::new(),
            post_jin_sql: Vec::new(),
            post_jin_var: Vec::new(),
            change_type_col_sql: Vec::new(),
            text2int,
            col_excl,
            ru_chardate: Vec::new(),
            norm_check: false,
            list_fields: false,
            limit: 0,
        })
        .unwrap_err();

        let msg = format!("{err:#}");
        assert!(msg.contains(expected), "{tag}: got {msg}");
        assert!(!db_path.exists(), "{tag}: database must not be created");
        cleanup(&[db_path]);
    }

    cleanup(&[dbf_path]);
}

#[test]
fn run_ru_chardate_converts_dates() {
    let dbf_path = temp_path("rudate.dbf");
    std::fs::write(&dbf_path, ru_date_dbf(false)).unwrap();
    let db_path = temp_path("rudate.sqlite");
    let _ = std::fs::remove_file(&db_path);

    run(Args {
        dbf_files: vec![dbf_path.to_string_lossy().into_owned()],
        output: Some(db_path.to_string_lossy().into_owned()),
        table: vec!["dates".to_string()],
        memo: Vec::new(),
        encoding: CliEncoding::Cp1251,
        batch_size: 100,
        progress: false,
        drop_table: false,
        index: Vec::new(),
        post_sql: Vec::new(),
        post_jin_sql: Vec::new(),
        post_jin_var: Vec::new(),
        change_type_col_sql: Vec::new(),
        text2int: Vec::new(),
        col_excl: Vec::new(),
        ru_chardate: vec!["d".to_string()],
        norm_check: false,
        list_fields: false,
        limit: 0,
    })
    .unwrap();

    let conn = Connection::open(&db_path).unwrap();
    let decl: String = conn
        .query_row(
            "SELECT type FROM pragma_table_info('dates') WHERE name = 'd'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(decl, "DATE");

    let d1: String = conn
        .query_row("SELECT d FROM dates WHERE rowid = 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(d1, "2024-01-15");
    let d2: String = conn
        .query_row("SELECT d FROM dates WHERE rowid = 2", [], |r| r.get(0))
        .unwrap();
    assert_eq!(d2, "2024-02-29");
    let ty3: String = conn
        .query_row("SELECT typeof(d) FROM dates WHERE rowid = 3", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(ty3, "null");

    cleanup(&[dbf_path, db_path]);
}

#[test]
fn run_ru_chardate_validation_errors() {
    let valid_dbf = temp_path("rudate_valid.dbf");
    std::fs::write(&valid_dbf, ru_date_dbf(false)).unwrap();
    let bad_dbf = temp_path("rudate_bad.dbf");
    std::fs::write(&bad_dbf, ru_date_dbf(true)).unwrap();
    let plain = temp_path("rudate_plain.dbf");
    std::fs::write(&plain, plain_dbf()).unwrap();

    struct Case<'a> {
        tag: &'a str,
        dbf: &'a std::path::Path,
        ru_chardate: Vec<String>,
        col_excl: Vec<String>,
        text2int: Vec<String>,
        expected: &'a str,
    }

    let cases = [
        Case {
            tag: "bad",
            dbf: bad_dbf.as_path(),
            ru_chardate: vec!["d".to_string()],
            col_excl: Vec::new(),
            text2int: Vec::new(),
            expected: "not a valid dd.MM.yyyy date",
        },
        Case {
            tag: "excl",
            dbf: valid_dbf.as_path(),
            ru_chardate: vec!["d".to_string()],
            col_excl: vec!["d".to_string()],
            text2int: Vec::new(),
            expected: "both --col-excl and --ru-chardate",
        },
        Case {
            tag: "int",
            dbf: valid_dbf.as_path(),
            ru_chardate: vec!["d".to_string()],
            col_excl: Vec::new(),
            text2int: vec!["d".to_string()],
            expected: "both --text2int and --ru-chardate",
        },
        Case {
            tag: "nontext",
            dbf: plain.as_path(),
            ru_chardate: vec!["age".to_string()],
            col_excl: Vec::new(),
            text2int: Vec::new(),
            expected: "is not a text column",
        },
    ];

    for case in cases {
        let Case {
            tag,
            dbf,
            ru_chardate,
            col_excl,
            text2int,
            expected,
        } = case;
        let db_path = temp_path(&format!("rudate_{tag}.sqlite"));
        let _ = std::fs::remove_file(&db_path);

        let err = run(Args {
            dbf_files: vec![dbf.to_string_lossy().into_owned()],
            output: Some(db_path.to_string_lossy().into_owned()),
            table: vec!["dates".to_string()],
            memo: Vec::new(),
            encoding: CliEncoding::Cp1251,
            batch_size: 100,
            progress: false,
            drop_table: false,
            index: Vec::new(),
            post_sql: Vec::new(),
            post_jin_sql: Vec::new(),
            post_jin_var: Vec::new(),
            change_type_col_sql: Vec::new(),
            text2int,
            col_excl,
            ru_chardate,
            norm_check: false,
            list_fields: false,
            limit: 0,
        })
        .unwrap_err();

        let msg = format!("{err:#}");
        assert!(msg.contains(expected), "{tag}: got {msg}");
        if tag == "bad" {
            assert!(msg.contains("31.04.2024"), "{tag}: got {msg}");
        }
        assert!(!db_path.exists(), "{tag}: database must not be created");
        cleanup(&[db_path]);
    }

    cleanup(&[valid_dbf, bad_dbf, plain]);
}

const JINJA_NORMALIZE_SQL: &str = r#"{% set table = vars.table | default("ibjdata") %}
{% set fields = ["educat", "sent", "src"] %}
{% set dict_prefix = vars.dict_prefix | default("dict_") %}
{% set table_cols = query("PRAGMA table_info('" ~ table ~ "')") %}

PRAGMA foreign_keys = OFF;
BEGIN TRANSACTION;

-- 1. Создаём и заполняем справочники (разделяем по первому пробелу)
{% for field in fields %}
CREATE TABLE IF NOT EXISTS "{{ dict_prefix }}{{ field }}" (
    code TEXT PRIMARY KEY,
    name TEXT
);

INSERT OR IGNORE INTO "{{ dict_prefix }}{{ field }}" (code, name)
SELECT
    CASE
        WHEN INSTR(v, ' ') > 0 THEN SUBSTR(v, 1, INSTR(v, ' ') - 1)
        ELSE v
    END AS code,
    MAX(
        CASE
            WHEN INSTR(v, ' ') > 0 THEN LTRIM(SUBSTR(v, INSTR(v, ' ') + 1))
            ELSE NULL
        END
    ) AS name
FROM (
    SELECT TRIM("{{ field }}") AS v
    FROM "{{ table }}"
    WHERE "{{ field }}" IS NOT NULL
      AND TRIM("{{ field }}") != ''
)
GROUP BY code;
{% endfor %}

-- 2. Создаём новую таблицу с сохранением порядка колонок
CREATE TABLE "{{ table }}__new" (
{% for col in table_cols %}
    {% if col.name in fields %}
    "{{ col.name }}" TEXT REFERENCES "{{ dict_prefix }}{{ col.name }}"(code){% if not loop.last %},{% endif %}
    {% else %}
    "{{ col.name }}" {{ col.type }}{% if col.pk %} PRIMARY KEY{% endif %}{% if not loop.last %},{% endif %}
    {% endif %}
{% endfor %}
);

-- 3. Копируем данные, оставляя в нормализуемых полях только ключ
INSERT INTO "{{ table }}__new"
SELECT
{% for col in table_cols %}
    {% if col.name in fields %}
    CASE
        WHEN "{{ col.name }}" IS NULL OR TRIM("{{ col.name }}") = '' THEN NULL
        WHEN INSTR(TRIM("{{ col.name }}"), ' ') > 0
            THEN SUBSTR(TRIM("{{ col.name }}"), 1, INSTR(TRIM("{{ col.name }}"), ' ') - 1)
        ELSE TRIM("{{ col.name }}")
    END{% if not loop.last %},{% endif %}
    {% else %}
    "{{ col.name }}"{% if not loop.last %},{% endif %}
    {% endif %}
{% endfor %}
FROM "{{ table }}";

-- 4. Подменяем таблицу и создаём индексы
DROP TABLE "{{ table }}";
ALTER TABLE "{{ table }}__new" RENAME TO "{{ table }}";

{% for field in fields %}
CREATE INDEX IF NOT EXISTS "idx_{{ table }}_{{ field }}"
ON "{{ table }}" ("{{ field }}");
{% endfor %}

COMMIT;
PRAGMA foreign_keys = ON; 
"#;

#[test]
fn run_post_jin_sql_normalizes_dictionary() {
    let dbf_path = temp_path("norm.dbf");
    std::fs::write(&dbf_path, normalize_dbf()).unwrap();
    let db_path = temp_path("norm.sqlite");
    let sql_path = temp_path("normalize.sql.j2");
    std::fs::write(&sql_path, JINJA_NORMALIZE_SQL).unwrap();
    let _ = std::fs::remove_file(&db_path);

    run(Args {
        dbf_files: vec![dbf_path.to_string_lossy().into_owned()],
        output: Some(db_path.to_string_lossy().into_owned()),
        table: vec!["people".to_string()],
        memo: Vec::new(),
        encoding: CliEncoding::Cp1251,
        batch_size: 100,
        progress: false,
        drop_table: false,
        index: Vec::new(),
        post_sql: Vec::new(),
        post_jin_sql: vec![sql_path.to_string_lossy().into_owned()],
        post_jin_var: vec!["table=people".to_string()],
        change_type_col_sql: Vec::new(),
        text2int: Vec::new(),
        col_excl: Vec::new(),
        ru_chardate: Vec::new(),
        norm_check: false,
        list_fields: false,
        limit: 0,
    })
    .unwrap();

    let conn = Connection::open(&db_path).unwrap();

    let educat: Vec<(String, Option<String>)> = conn
        .prepare("SELECT code, name FROM dict_educat ORDER BY code")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert_eq!(
        educat,
        vec![
            ("1".to_string(), Some("High".to_string())),
            ("2".to_string(), Some("Middle".to_string())),
        ]
    );
    let sent_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM dict_sent", [], |r| r.get(0))
        .unwrap();
    assert_eq!(sent_count, 1);
    let src_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM dict_src", [], |r| r.get(0))
        .unwrap();
    assert_eq!(src_count, 2);

    let rows: Vec<(String, Option<String>, String, String)> = conn
        .prepare("SELECT id, educat, sent, src FROM people ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert_eq!(
        rows,
        vec![
            ("1".into(), Some("1".into()), "2".into(), "3".into()),
            ("2".into(), Some("2".into()), "2".into(), "1".into()),
            ("3".into(), None, "2".into(), "1".into()),
        ]
    );

    let cols: Vec<String> = conn
        .prepare("SELECT name FROM pragma_table_info('people') ORDER BY cid")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert_eq!(cols, vec!["id", "educat", "sent", "src"]);

    let idx_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name IN \
             ('idx_people_educat','idx_people_sent','idx_people_src')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(idx_count, 3);

    cleanup(&[dbf_path, db_path, sql_path]);
}

#[test]
fn run_post_jin_sql_errors() {
    let dbf_path = temp_path("jinerr.dbf");
    std::fs::write(&dbf_path, plain_dbf()).unwrap();
    let bad_template = temp_path("bad.sql.j2");
    std::fs::write(&bad_template, "{% for %}\nSELECT 1;\n{% endfor %}").unwrap();
    let bad_sql = temp_path("badsql.sql.j2");
    std::fs::write(&bad_sql, "SELECT * FROM missing_table;").unwrap();

    let args_for = |db: &std::path::Path, jin_sql: Vec<String>, jin_var: Vec<String>| Args {
        dbf_files: vec![dbf_path.to_string_lossy().into_owned()],
        output: Some(db.to_string_lossy().into_owned()),
        table: vec!["people".to_string()],
        memo: Vec::new(),
        encoding: CliEncoding::Cp1251,
        batch_size: 100,
        progress: false,
        drop_table: false,
        index: Vec::new(),
        post_sql: Vec::new(),
        post_jin_sql: jin_sql,
        post_jin_var: jin_var,
        change_type_col_sql: Vec::new(),
        text2int: Vec::new(),
        col_excl: Vec::new(),
        ru_chardate: Vec::new(),
        norm_check: false,
        list_fields: false,
        limit: 0,
    };

    // invalid variable format fails before importing
    let db1 = temp_path("jinerr1.sqlite");
    let _ = std::fs::remove_file(&db1);
    let err = run(args_for(&db1, Vec::new(), vec!["oops".to_string()])).unwrap_err();
    assert!(
        format!("{err:#}").contains("expected KEY=VALUE"),
        "got: {err:#}"
    );
    assert!(!db1.exists());

    // template syntax error
    let db2 = temp_path("jinerr2.sqlite");
    let _ = std::fs::remove_file(&db2);
    let err = run(args_for(
        &db2,
        vec![bad_template.to_string_lossy().into_owned()],
        Vec::new(),
    ))
    .unwrap_err();
    assert!(
        format!("{err:#}").contains("failed to render SQL template"),
        "got: {err:#}"
    );

    // SQL error in rendered script
    let db3 = temp_path("jinerr3.sqlite");
    let _ = std::fs::remove_file(&db3);
    let err = run(args_for(
        &db3,
        vec![bad_sql.to_string_lossy().into_owned()],
        Vec::new(),
    ))
    .unwrap_err();
    assert!(
        format!("{err:#}").contains("failed to execute SQL file"),
        "got: {err:#}"
    );

    cleanup(&[dbf_path, bad_template, bad_sql, db1, db2, db3]);
}

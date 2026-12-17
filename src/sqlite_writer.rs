//! SQLite writer for DBF data.

use anyhow::{Context, Result, bail};
use chrono::NaiveDate;
use rusqlite::types::{ToSqlOutput, ValueRef};
use rusqlite::{Connection, ToSql, params_from_iter};

use crate::dbf::{DbfField, DbfType};

/// A value bound to an `INSERT` statement.
enum SqlValue<'a> {
    Null,
    Text(&'a str),
    OwnedText(String),
    Int(i64),
    Real(f64),
}

impl ToSql for SqlValue<'_> {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::Borrowed(match self {
            SqlValue::Null => ValueRef::Null,
            SqlValue::Text(s) => ValueRef::Text(s.as_bytes()),
            SqlValue::OwnedText(s) => ValueRef::Text(s.as_bytes()),
            SqlValue::Int(i) => ValueRef::Integer(*i),
            SqlValue::Real(f) => ValueRef::Real(*f),
        }))
    }
}

/// Per-column storage options for [`SqliteWriter`].
#[derive(Debug, Clone, Default)]
pub struct ColumnOptions {
    /// Indices stored as `INTEGER`; values are parsed as `i64`, blanks become `NULL`.
    pub int_columns: Vec<usize>,
    /// Indices stored as `DATE`; values must be `dd.MM.yyyy` text and are
    /// converted to `yyyy-MM-dd`, blanks become `NULL`.
    pub date_columns: Vec<usize>,
    /// Indices omitted from the table schema and from inserts.
    pub excluded_columns: Vec<usize>,
}

/// Converts a `dd.MM.yyyy` date string to `yyyy-MM-dd`.
/// Returns `None` when the value does not match the pattern or is not a real date.
pub(crate) fn ru_date_to_iso(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[2] != b'.' || bytes[5] != b'.' {
        return None;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(i, b)| i == 2 || i == 5 || b.is_ascii_digit())
    {
        return None;
    }
    let day: u32 = value[0..2].parse().ok()?;
    let month: u32 = value[3..5].parse().ok()?;
    let year: i32 = value[6..10].parse().ok()?;
    let date = NaiveDate::from_ymd_opt(year, month, day)?;
    Some(date.format("%Y-%m-%d").to_string())
}

fn sql_value<'a>(field: &DbfField, text: &'a str) -> SqlValue<'a> {
    match field.field_type {
        DbfType::Integer | DbfType::Logical => text
            .parse::<i64>()
            .map_or(SqlValue::Text(text), SqlValue::Int),
        DbfType::Numeric | DbfType::Float | DbfType::Double | DbfType::Currency => text
            .parse::<f64>()
            .map_or(SqlValue::Text(text), SqlValue::Real),
        _ => SqlValue::Text(text),
    }
}

/// Writes decoded DBF records into a SQLite table.
///
/// The connection runs in WAL mode and inserts are batched; `finish` flushes
/// any pending batch and checkpoints the WAL.
pub struct SqliteWriter {
    conn: Connection,
    table_name: String,
    fields: Vec<DbfField>,
    memo_fields: Vec<usize>,
    options: ColumnOptions,
    batch_size: usize,
    current_batch: usize,
    columns_sql: String,
    insert_sql: String,
}

impl SqliteWriter {
    /// Opens `db_path`, creates `table_name` if missing, and prepares the
    /// `INSERT` statement for `fields`.
    pub fn new(
        db_path: &str,
        table_name: &str,
        fields: &[DbfField],
        batch_size: usize,
    ) -> Result<Self> {
        Self::new_with_column_options(
            db_path,
            table_name,
            fields,
            batch_size,
            &ColumnOptions::default(),
        )
    }

    /// Like [`SqliteWriter::new`], but declares the columns at indices in
    /// `int_columns` as `INTEGER`; values for them are parsed as `i64` and
    /// blank values are stored as `NULL`.
    pub fn new_with_int_columns(
        db_path: &str,
        table_name: &str,
        fields: &[DbfField],
        batch_size: usize,
        int_columns: &[usize],
    ) -> Result<Self> {
        let options = ColumnOptions {
            int_columns: int_columns.to_vec(),
            ..ColumnOptions::default()
        };
        Self::new_with_column_options(db_path, table_name, fields, batch_size, &options)
    }

    /// Like [`SqliteWriter::new`], with per-column storage options.
    pub fn new_with_column_options(
        db_path: &str,
        table_name: &str,
        fields: &[DbfField],
        batch_size: usize,
        options: &ColumnOptions,
    ) -> Result<Self> {
        if let Some(i) = options
            .int_columns
            .iter()
            .find(|i| options.date_columns.contains(i))
        {
            bail!("column index {i} is marked as both INTEGER and DATE");
        }

        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; \
             PRAGMA cache_size = -32768; PRAGMA temp_store = MEMORY;",
        )?;

        let active: Vec<(usize, &DbfField)> = fields
            .iter()
            .enumerate()
            .filter(|(i, _)| !options.excluded_columns.contains(i))
            .collect();
        if active.is_empty() {
            bail!(
                "table {table_name} has no columns to import (empty schema or all columns are excluded)"
            );
        }

        let memo_fields: Vec<usize> = active
            .iter()
            .filter(|(_, f)| f.field_type == DbfType::Memo)
            .map(|(i, _)| *i)
            .collect();

        let columns_sql = active
            .iter()
            .map(|(i, f)| {
                let sql_type = if options.int_columns.contains(i) {
                    "INTEGER"
                } else if options.date_columns.contains(i) {
                    "DATE"
                } else {
                    f.field_type.to_sqlite_type()
                };
                format!("{} {}", sanitize_column_name(&f.name, *i), sql_type)
            })
            .collect::<Vec<_>>()
            .join(", ");

        conn.execute(
            &format!("CREATE TABLE IF NOT EXISTS {table_name} ({columns_sql})"),
            [],
        )?;

        let col_names: Vec<String> = active
            .iter()
            .map(|(i, f)| sanitize_column_name(&f.name, *i))
            .collect();
        let placeholders = vec!["?"; active.len()].join(", ");
        let insert_sql = format!(
            "INSERT INTO {table_name} ({}) VALUES ({placeholders})",
            col_names.join(", ")
        );

        Ok(Self {
            conn,
            table_name: table_name.to_string(),
            fields: fields.to_vec(),
            memo_fields,
            options: options.clone(),
            batch_size,
            current_batch: 0,
            columns_sql,
            insert_sql,
        })
    }

    /// Indices (in field order) of the memo fields.
    pub fn memo_fields(&self) -> &[usize] {
        &self.memo_fields
    }

    /// Drops the table and recreates it with the original schema.
    pub fn reset_table(&mut self) -> Result<()> {
        self.conn
            .execute(&format!("DROP TABLE IF EXISTS {}", self.table_name), [])?;
        self.conn.execute(
            &format!("CREATE TABLE {} ({})", self.table_name, self.columns_sql),
            [],
        )?;
        Ok(())
    }

    /// Inserts one decoded record. `memo_values` holds one entry per memo
    /// field (in `memo_fields` order) with the resolved memo text.
    pub fn insert_record(
        &mut self,
        values: &[Option<String>],
        memo_values: &[Option<String>],
    ) -> Result<()> {
        let mut params: Vec<SqlValue<'_>> = Vec::with_capacity(self.fields.len());
        let mut memo_cursor = 0;

        for (i, field) in self.fields.iter().enumerate() {
            if self.options.excluded_columns.contains(&i) {
                continue;
            }
            if self.options.date_columns.contains(&i) {
                let text = values
                    .get(i)
                    .and_then(|v| v.as_deref())
                    .unwrap_or("")
                    .trim();
                let value = if text.is_empty() {
                    SqlValue::Null
                } else {
                    let iso = ru_date_to_iso(text).with_context(|| {
                        format!(
                            "column {}: value {:?} is not a valid dd.MM.yyyy date",
                            sanitize_column_name(&field.name, i),
                            text
                        )
                    })?;
                    SqlValue::OwnedText(iso)
                };
                params.push(value);
                continue;
            }
            if self.options.int_columns.contains(&i) {
                let text = values
                    .get(i)
                    .and_then(|v| v.as_deref())
                    .unwrap_or("")
                    .trim();
                let value = if text.is_empty() {
                    SqlValue::Null
                } else {
                    SqlValue::Int(text.parse::<i64>().with_context(|| {
                        format!(
                            "column {}: value {:?} is not a 64-bit signed integer",
                            sanitize_column_name(&field.name, i),
                            text
                        )
                    })?)
                };
                params.push(value);
                continue;
            }

            let text = if field.field_type == DbfType::Memo {
                let text = memo_values
                    .get(memo_cursor)
                    .and_then(|v| v.as_deref())
                    .unwrap_or("");
                memo_cursor += 1;
                text
            } else {
                values.get(i).and_then(|v| v.as_deref()).unwrap_or("")
            };
            params.push(sql_value(field, text));
        }

        self.conn
            .execute(&self.insert_sql, params_from_iter(params))?;

        self.current_batch += 1;
        if self.current_batch >= self.batch_size {
            self.flush_batch()?;
        }

        Ok(())
    }

    /// Flushes the pending batch, if any.
    pub fn finish(&mut self) -> Result<()> {
        self.flush_batch()
    }

    /// Creates one index per column on this table.
    pub fn create_index(&self, columns: &[String]) -> Result<()> {
        for col in columns {
            let sql = format!(
                "CREATE INDEX IF NOT EXISTS idx_{}_{col} ON {}({col})",
                self.table_name, self.table_name
            );
            self.conn.execute(&sql, [])?;
        }
        Ok(())
    }

    fn flush_batch(&mut self) -> Result<()> {
        if self.current_batch > 0 {
            self.conn
                .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
            self.current_batch = 0;
        }
        Ok(())
    }
}

fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Resolves requested column names case-insensitively against both the
/// sanitized SQLite column names and the original DBF field names.
pub(crate) fn resolve_column_indices(
    table: &str,
    fields: &[DbfField],
    requested: &[String],
) -> Result<Vec<usize>> {
    let sql_names: Vec<String> = fields
        .iter()
        .enumerate()
        .map(|(i, f)| sanitize_column_name(&f.name, i))
        .collect();

    let mut indices: Vec<usize> = Vec::new();
    for req in requested {
        let req = req.trim();
        let found = sql_names
            .iter()
            .position(|n| n.eq_ignore_ascii_case(req))
            .or_else(|| fields.iter().position(|f| f.name.eq_ignore_ascii_case(req)));
        let Some(idx) = found else {
            bail!(
                "column {req} not found in table {table}; available columns: {}",
                sql_names.join(", ")
            );
        };
        if !indices.contains(&idx) {
            indices.push(idx);
        }
    }
    Ok(indices)
}

/// Builds reference SQL that rebuilds `table` with the requested columns
/// converted to `INTEGER`.
///
/// Column names are matched case-insensitively against both the sanitized
/// SQLite column names and the original DBF field names. Empty values become
/// `NULL`; fractional parts of non-text values are truncated.
pub fn change_column_type_sql(
    table: &str,
    fields: &[DbfField],
    requested: &[String],
) -> Result<String> {
    if requested.is_empty() {
        bail!("--change-type-col-sql requires at least one column name");
    }

    let sql_names: Vec<String> = fields
        .iter()
        .enumerate()
        .map(|(i, f)| sanitize_column_name(&f.name, i))
        .collect();

    let target_indices = resolve_column_indices(table, fields, requested)?;

    let table_q = quote_ident(table);
    let new_table_q = quote_ident(&format!("{table}_new"));

    let defs: Vec<String> = fields
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let col = quote_ident(&sql_names[i]);
            let ty = if target_indices.contains(&i) {
                "INTEGER".to_string()
            } else {
                f.field_type.to_sqlite_type().to_string()
            };
            format!("    {col} {ty}")
        })
        .collect();

    let insert_cols = sql_names
        .iter()
        .map(|n| quote_ident(n))
        .collect::<Vec<_>>()
        .join(", ");

    let select_exprs: Vec<String> = fields
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let col = quote_ident(&sql_names[i]);
            if target_indices.contains(&i) {
                let source = if matches!(f.field_type, DbfType::Character | DbfType::VarChar) {
                    format!("TRIM({col})")
                } else {
                    col.clone()
                };
                format!("CAST(NULLIF({source}, '') AS INTEGER) AS {col}")
            } else {
                col
            }
        })
        .collect();

    let converted = target_indices
        .iter()
        .map(|&i| sql_names[i].as_str())
        .collect::<Vec<_>>()
        .join(", ");

    Ok(format!(
        "-- Reference SQL generated by dbf2sqlite --change-type-col-sql\n\
         -- Table: {table}\n\
         -- Columns converted to INTEGER: {converted}\n\
         -- Empty values become NULL; fractional parts are truncated.\n\
         -- Recreate indexes/triggers/views that referenced this table.\n\
         BEGIN;\n\n\
         CREATE TABLE {new_table_q} (\n{defs}\n);\n\n\
         INSERT INTO {new_table_q} ({insert_cols})\n\
         SELECT {select_list}\n\
         FROM {table_q};\n\n\
         DROP TABLE {table_q};\n\
         ALTER TABLE {new_table_q} RENAME TO {table_q};\n\n\
         COMMIT;\n\n\
         VACUUM;\n",
        defs = defs.join(",\n"),
        select_list = select_exprs.join(", "),
    ))
}

pub(crate) fn sanitize_column_name(name: &str, index: usize) -> String {
    let mut sanitized: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();

    if sanitized.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        sanitized.insert(0, 'c');
    }

    if sanitized.is_empty() {
        sanitized = format!("col_{index}");
    }

    const RESERVED: &[&str] = &[
        "add",
        "all",
        "alter",
        "and",
        "as",
        "asc",
        "autoincrement",
        "between",
        "by",
        "case",
        "check",
        "collate",
        "column",
        "commit",
        "conflict",
        "constraint",
        "create",
        "cross",
        "current_date",
        "current_time",
        "current_timestamp",
        "database",
        "default",
        "deferrable",
        "deferred",
        "delete",
        "distinct",
        "drop",
        "each",
        "else",
        "end",
        "escape",
        "except",
        "exclusive",
        "exists",
        "explain",
        "fail",
        "for",
        "foreign",
        "from",
        "full",
        "glob",
        "group",
        "having",
        "if",
        "ignore",
        "in",
        "index",
        "indexed",
        "initially",
        "inner",
        "insert",
        "instead",
        "intersect",
        "into",
        "is",
        "isnull",
        "join",
        "key",
        "left",
        "like",
        "limit",
        "match",
        "natural",
        "no",
        "not",
        "notnull",
        "null",
        "of",
        "offset",
        "on",
        "or",
        "order",
        "outer",
        "plan",
        "pragma",
        "primary",
        "query",
        "raise",
        "recursive",
        "references",
        "regexp",
        "reindex",
        "release",
        "rename",
        "replace",
        "restrict",
        "right",
        "rollback",
        "row",
        "savepoint",
        "select",
        "set",
        "table",
        "temp",
        "temporary",
        "then",
        "to",
        "transaction",
        "trigger",
        "union",
        "unique",
        "update",
        "using",
        "vacuum",
        "values",
        "view",
        "virtual",
        "when",
        "where",
        "with",
        "without",
    ];

    if RESERVED.contains(&sanitized.as_str()) {
        sanitized = format!("{sanitized}_");
    }

    sanitized
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str, field_type: DbfType, length: u8) -> DbfField {
        DbfField {
            name: name.to_string(),
            field_type,
            data_address: 0,
            length,
            decimal_count: 0,
            reserved1: 0,
            work_area_id: 0,
            reserved2: [0; 2],
            set_fields: 0,
            reserved3: [0; 7],
            index_field_flag: 0,
        }
    }

    fn row_count(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn sanitize_column_names() {
        assert_eq!(sanitize_column_name("Name", 0), "name");
        assert_eq!(sanitize_column_name("First Name", 1), "first_name");
        assert_eq!(sanitize_column_name("1abc", 2), "c1abc");
        assert_eq!(sanitize_column_name("", 3), "col_3");
        assert_eq!(sanitize_column_name("select", 4), "select_");
        assert_eq!(sanitize_column_name("A-B.C", 5), "a_b_c");
    }

    #[test]
    fn insert_records_with_memo_and_nulls() {
        let fields = vec![
            field("Name", DbfType::Character, 10),
            field("Num", DbfType::Numeric, 4),
            field("Note", DbfType::Memo, 4),
        ];
        let mut writer = SqliteWriter::new(":memory:", "t", &fields, 100).unwrap();
        assert_eq!(writer.memo_fields(), vec![2].as_slice());

        writer
            .insert_record(
                &[Some("Alice".into()), Some("42".into()), Some("8".into())],
                &[Some("hello".into())],
            )
            .unwrap();
        writer
            .insert_record(&[Some("Bob".into()), None, Some("0".into())], &[None])
            .unwrap();
        writer.finish().unwrap();

        assert_eq!(row_count(&writer.conn, "t"), 2);

        let (name, num, note): (String, f64, String) = writer
            .conn
            .query_row("SELECT name, num, note FROM t WHERE rowid = 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!(name, "Alice");
        assert_eq!(num, 42.0);
        assert_eq!(note, "hello");

        let note2: String = writer
            .conn
            .query_row("SELECT note FROM t WHERE rowid = 2", [], |r| r.get(0))
            .unwrap();
        assert_eq!(note2, "");

        writer.create_index(&["name".to_string()]).unwrap();
        let idx: i64 = writer
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = 'idx_t_name'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(idx, 1);
    }

    #[test]
    fn reset_table_drops_and_recreates() {
        let fields = vec![field("Name", DbfType::Character, 10)];
        let mut writer = SqliteWriter::new(":memory:", "t", &fields, 100).unwrap();
        writer.insert_record(&[Some("Alice".into())], &[]).unwrap();
        writer.finish().unwrap();
        assert_eq!(row_count(&writer.conn, "t"), 1);

        writer.reset_table().unwrap();
        assert_eq!(row_count(&writer.conn, "t"), 0);

        writer.insert_record(&[Some("Bob".into())], &[]).unwrap();
        writer.finish().unwrap();
        assert_eq!(row_count(&writer.conn, "t"), 1);
    }

    #[test]
    fn change_type_sql_for_text_column() {
        let fields = vec![
            field("ID", DbfType::Character, 5),
            field("NAME", DbfType::Character, 10),
            field("NUMIBJ", DbfType::Character, 20),
        ];
        let sql = change_column_type_sql("card", &fields, &["numibj".to_string()]).unwrap();
        assert!(sql.contains("CREATE TABLE \"card_new\""));
        assert!(sql.contains("    \"numibj\" INTEGER"));
        assert!(sql.contains("    \"id\" TEXT"));
        assert!(sql.contains("CAST(NULLIF(TRIM(\"numibj\"), '') AS INTEGER) AS \"numibj\""));
        assert!(sql.contains("DROP TABLE \"card\";"));
        assert!(sql.contains("ALTER TABLE \"card_new\" RENAME TO \"card\";"));
        assert!(sql.contains("VACUUM;"));
    }

    #[test]
    fn change_type_sql_matches_dbf_name_case_insensitively() {
        let fields = vec![field("NUMIBJ", DbfType::Character, 20)];
        let sql = change_column_type_sql("t", &fields, &["numibj".to_string()]).unwrap();
        assert!(sql.contains("\"numibj\" INTEGER"));
    }

    #[test]
    fn change_type_sql_for_numeric_column_and_unknown_name() {
        let fields = vec![field("AMOUNT", DbfType::Numeric, 10)];
        let sql = change_column_type_sql("t", &fields, &["amount".to_string()]).unwrap();
        assert!(sql.contains("    \"amount\" INTEGER"));
        assert!(sql.contains("CAST(NULLIF(\"amount\", '') AS INTEGER) AS \"amount\""));

        let err = change_column_type_sql("t", &fields, &["missing".to_string()]).unwrap_err();
        assert!(err.to_string().contains("available columns: amount"));
    }

    #[test]
    fn int_columns_convert_to_integer_and_null() {
        let fields = vec![
            field("Num", DbfType::Character, 20),
            field("Label", DbfType::Character, 5),
        ];
        let mut writer =
            SqliteWriter::new_with_int_columns(":memory:", "t", &fields, 100, &[0]).unwrap();

        let decl: String = writer
            .conn
            .query_row(
                "SELECT type FROM pragma_table_info('t') WHERE name = 'num'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(decl, "INTEGER");

        writer
            .insert_record(
                &[Some("00012012100810093321".into()), Some("a".into())],
                &[],
            )
            .unwrap();
        writer
            .insert_record(&[None, Some("b".into())], &[])
            .unwrap();
        writer
            .insert_record(&[Some("   ".into()), Some("c".into())], &[])
            .unwrap();
        writer.finish().unwrap();

        let (ty, val): (String, i64) = writer
            .conn
            .query_row("SELECT typeof(num), num FROM t WHERE rowid = 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(ty, "integer");
        assert_eq!(val, 12_012_100_810_093_321);

        for rowid in [2, 3] {
            let ty: String = writer
                .conn
                .query_row("SELECT typeof(num) FROM t WHERE rowid = ?1", [rowid], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(ty, "null");
        }

        let err = writer
            .insert_record(&[Some("12x".into()), Some("d".into())], &[])
            .unwrap_err();
        assert!(format!("{err:#}").contains("is not a 64-bit signed integer"));
    }

    #[test]
    fn excluded_columns_are_skipped_in_schema_and_values() {
        let fields = vec![
            field("A", DbfType::Character, 5),
            field("B", DbfType::Character, 5),
            field("C", DbfType::Character, 5),
        ];
        let options = ColumnOptions {
            excluded_columns: vec![1],
            ..ColumnOptions::default()
        };
        let mut writer =
            SqliteWriter::new_with_column_options(":memory:", "t", &fields, 100, &options).unwrap();
        writer
            .insert_record(
                &[Some("x".into()), Some("skip".into()), Some("y".into())],
                &[],
            )
            .unwrap();
        writer.finish().unwrap();

        let cols: Vec<String> = writer
            .conn
            .prepare("SELECT name FROM pragma_table_info('t') ORDER BY cid")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(cols, vec!["a", "c"]);

        let (a, c): (String, String) = writer
            .conn
            .query_row("SELECT a, c FROM t WHERE rowid = 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(a, "x");
        assert_eq!(c, "y");
    }

    #[test]
    fn excluded_memo_field_is_not_resolved() {
        let fields = vec![
            field("A", DbfType::Character, 5),
            field("NOTE", DbfType::Memo, 4),
        ];
        let options = ColumnOptions {
            excluded_columns: vec![1],
            ..ColumnOptions::default()
        };
        let mut writer =
            SqliteWriter::new_with_column_options(":memory:", "t", &fields, 100, &options).unwrap();
        assert!(writer.memo_fields().is_empty());
        writer
            .insert_record(&[Some("x".into()), Some("9".into())], &[])
            .unwrap();
        writer.finish().unwrap();

        let count: i64 = writer
            .conn
            .query_row("SELECT COUNT(*) FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let has_note: i64 = writer
            .conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('t') WHERE name = 'note'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(has_note, 0);
    }

    #[test]
    fn all_columns_excluded_is_error() {
        let fields = vec![field("A", DbfType::Character, 5)];
        let options = ColumnOptions {
            excluded_columns: vec![0],
            ..ColumnOptions::default()
        };
        let err = SqliteWriter::new_with_column_options(":memory:", "t", &fields, 100, &options)
            .err()
            .expect("expected an error");
        assert!(format!("{err:#}").contains("no columns to import"));
    }

    #[test]
    fn ru_date_conversion_accepts_only_valid_dates() {
        assert_eq!(ru_date_to_iso("15.01.2024").as_deref(), Some("2024-01-15"));
        assert_eq!(ru_date_to_iso("29.02.2024").as_deref(), Some("2024-02-29"));
        assert_eq!(ru_date_to_iso("31.12.1999").as_deref(), Some("1999-12-31"));
        assert_eq!(ru_date_to_iso("29.02.2023"), None); // not a leap year
        assert_eq!(ru_date_to_iso("31.04.2024"), None); // April has 30 days
        assert_eq!(ru_date_to_iso("5.1.2024"), None); // wrong length
        assert_eq!(ru_date_to_iso("15.01.24"), None); // wrong length
        assert_eq!(ru_date_to_iso("15/01/2024"), None); // wrong separators
        assert_eq!(ru_date_to_iso("2024-01-15"), None); // ISO input rejected
        assert_eq!(ru_date_to_iso("ab.cd.efgh"), None);
    }

    #[test]
    fn date_columns_convert_dates_and_null() {
        let fields = vec![
            field("D", DbfType::Character, 10),
            field("Label", DbfType::Character, 5),
        ];
        let options = ColumnOptions {
            date_columns: vec![0],
            ..ColumnOptions::default()
        };
        let mut writer =
            SqliteWriter::new_with_column_options(":memory:", "t", &fields, 100, &options).unwrap();

        let decl: String = writer
            .conn
            .query_row(
                "SELECT type FROM pragma_table_info('t') WHERE name = 'd'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(decl, "DATE");

        writer
            .insert_record(&[Some("15.01.2024".into()), Some("a".into())], &[])
            .unwrap();
        writer
            .insert_record(&[None, Some("b".into())], &[])
            .unwrap();
        writer
            .insert_record(&[Some("  ".into()), Some("c".into())], &[])
            .unwrap();
        writer.finish().unwrap();

        let d1: String = writer
            .conn
            .query_row("SELECT d FROM t WHERE rowid = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(d1, "2024-01-15");

        for rowid in [2, 3] {
            let ty: String = writer
                .conn
                .query_row("SELECT typeof(d) FROM t WHERE rowid = ?1", [rowid], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(ty, "null");
        }

        let err = writer
            .insert_record(&[Some("31.04.2024".into()), Some("d".into())], &[])
            .unwrap_err();
        assert!(format!("{err:#}").contains("not a valid dd.MM.yyyy date"));
    }

    #[test]
    fn generated_change_type_sql_converts_values() {
        let fields = vec![
            field("Num", DbfType::Character, 20),
            field("Label", DbfType::Character, 5),
        ];
        let mut writer = SqliteWriter::new(":memory:", "t", &fields, 100).unwrap();
        writer
            .insert_record(
                &[Some("00012012100810093321".into()), Some("row1".into())],
                &[],
            )
            .unwrap();
        writer
            .insert_record(&[None, Some("row2".into())], &[])
            .unwrap();
        writer.finish().unwrap();

        let sql = change_column_type_sql("t", &fields, &["num".to_string()]).unwrap();
        writer.conn.execute_batch(&sql).unwrap();

        let (ty, val): (String, i64) = writer
            .conn
            .query_row("SELECT typeof(num), num FROM t WHERE rowid = 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(ty, "integer");
        assert_eq!(val, 12_012_100_810_093_321);

        let ty2: String = writer
            .conn
            .query_row("SELECT typeof(num) FROM t WHERE rowid = 2", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(ty2, "null");

        let label: String = writer
            .conn
            .query_row("SELECT label FROM t WHERE rowid = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(label, "row1");
    }
}

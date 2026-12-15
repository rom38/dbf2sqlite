//! SQLite writer for DBF data.

use anyhow::Result;
use rusqlite::types::{ToSqlOutput, ValueRef};
use rusqlite::{Connection, ToSql, params_from_iter};

use crate::dbf::{DbfField, DbfType};

/// A value bound to an `INSERT` statement without intermediate `String`
/// clones. Numeric DBF fields are converted in place; everything else is
/// borrowed from the decoded record.
#[derive(Clone, Copy)]
enum SqlValue<'a> {
    Text(&'a str),
    Int(i64),
    Real(f64),
}

impl ToSql for SqlValue<'_> {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::Borrowed(match *self {
            SqlValue::Text(s) => ValueRef::Text(s.as_bytes()),
            SqlValue::Int(i) => ValueRef::Integer(i),
            SqlValue::Real(f) => ValueRef::Real(f),
        }))
    }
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
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; \
             PRAGMA cache_size = -32768; PRAGMA temp_store = MEMORY;",
        )?;

        let memo_fields: Vec<usize> = fields
            .iter()
            .enumerate()
            .filter(|(_, f)| f.field_type == DbfType::Memo)
            .map(|(i, _)| i)
            .collect();

        let columns_sql = fields
            .iter()
            .enumerate()
            .map(|(i, f)| {
                format!(
                    "{} {}",
                    sanitize_column_name(&f.name, i),
                    f.field_type.to_sqlite_type()
                )
            })
            .collect::<Vec<_>>()
            .join(", ");

        conn.execute(
            &format!("CREATE TABLE IF NOT EXISTS {table_name} ({columns_sql})"),
            [],
        )?;

        let col_names: Vec<String> = fields
            .iter()
            .enumerate()
            .map(|(i, f)| sanitize_column_name(&f.name, i))
            .collect();
        let placeholders = vec!["?"; fields.len()].join(", ");
        let insert_sql = format!(
            "INSERT INTO {table_name} ({}) VALUES ({placeholders})",
            col_names.join(", ")
        );

        Ok(Self {
            conn,
            table_name: table_name.to_string(),
            fields: fields.to_vec(),
            memo_fields,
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

fn sanitize_column_name(name: &str, index: usize) -> String {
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
}

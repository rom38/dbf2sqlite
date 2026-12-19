//! FoxPro/XBase DBF to SQLite converter.
//!
//! The crate exposes the parsing ([`dbf`], [`memo`]) and writing
//! ([`SqliteWriter`]) building blocks plus a ready-made CLI entry point
//! ([`Args`] + [`run`]) used by the `dbf2sqlite` binary.

pub mod dbf;
pub mod memo;
pub mod sqlite_writer;

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, ValueEnum};
use encoding_rs::{Encoding, IBM866, ISO_8859_5, KOI8_R, UTF_8, WINDOWS_1251, WINDOWS_1252};
use indicatif::{ProgressBar, ProgressStyle};
use minijinja::value::Value;
use minijinja::{Environment, Error as MjError, ErrorKind};
use rusqlite::Connection;

pub use dbf::{DbfField, DbfHeader, DbfReader, DbfRecordIter, DbfType, DbfVersion};
pub use memo::MemoReader;
pub use sqlite_writer::SqliteWriter;

/// Command-line arguments for the `dbf2sqlite` binary.
#[derive(Parser, Debug)]
#[command(
    name = "dbf2sqlite",
    version,
    about = "Convert FoxPro/XBase DBF files to SQLite database"
)]
pub struct Args {
    /// Input DBF file(s) path
    #[arg(value_name = "DBF_FILE")]
    pub dbf_files: Vec<String>,

    /// Output SQLite database path
    #[arg(short, long, value_name = "SQLITE_FILE")]
    pub output: Option<String>,

    /// Table name (default: derived from DBF filename). For multiple files, use --table multiple times or auto-derive from filenames.
    #[arg(short, long, value_name = "TABLE_NAME")]
    pub table: Vec<String>,

    /// Memo file path (FPT/CDX). For multiple files, specify in same order as DBF files.
    #[arg(short, long, value_name = "MEMO_FILE")]
    pub memo: Vec<String>,

    /// Character encoding of the DBF file(s)
    #[arg(short, long, value_enum, default_value = "cp1251")]
    pub encoding: CliEncoding,

    /// Batch size for inserts
    #[arg(long, default_value = "1000")]
    pub batch_size: usize,

    /// Show progress bar
    #[arg(short, long)]
    pub progress: bool,

    /// Drop tables if exists before creating
    #[arg(long)]
    pub drop_table: bool,

    /// Create indexes for specified columns (applies to all tables)
    #[arg(long, value_name = "COLUMNS", num_args = 1..)]
    pub index: Vec<String>,

    /// Execute SQL file(s) against the output database after import
    #[arg(long, value_name = "SQL_FILE")]
    pub post_sql: Vec<String>,

    /// Execute SQL file(s) rendered with MiniJinja after import
    #[arg(long, value_name = "SQL_FILE")]
    pub post_jin_sql: Vec<String>,

    /// Template variable for --post-jin-sql as KEY=VALUE (repeatable)
    #[arg(long, value_name = "KEY=VALUE")]
    pub post_jin_var: Vec<String>,

    /// Print reference SQL that changes the given column(s) to INTEGER and exit
    #[arg(long, value_name = "COLUMN", num_args = 1..)]
    pub change_type_col_sql: Vec<String>,

    /// Store the given text column(s) as INTEGER (non-empty values must fit in i64)
    #[arg(long, value_name = "COLUMN", num_args = 1..)]
    pub text2int: Vec<String>,

    /// Exclude the given column(s) from the output table
    #[arg(long, value_name = "COLUMN", num_args = 1..)]
    pub col_excl: Vec<String>,

    /// Convert the given text column(s) from dd.MM.yyyy to DATE (yyyy-MM-dd)
    #[arg(long, value_name = "COLUMN", num_args = 1..)]
    pub ru_chardate: Vec<String>,

    /// Print uniqueness stats for text columns and exit
    #[arg(long)]
    pub norm_check: bool,

    /// List fields and exit
    #[arg(long)]
    pub list_fields: bool,

    /// Limit number of records to import per file (0 = all)
    #[arg(long, default_value = "0")]
    pub limit: usize,
}

/// Character encoding selector accepted on the command line.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliEncoding {
    /// Windows-1252 (Latin-1)
    Cp1252,
    /// UTF-8
    Utf8,
    /// IBM/DOS code page 866 (Cyrillic)
    Cp866,
    /// Windows-1251 (Cyrillic)
    Cp1251,
    /// ISO-8859-1 (WHATWG maps this to windows-1252)
    Iso8859_1,
    /// ISO-8859-5 (Cyrillic)
    Iso8859_5,
    /// KOI8-R (Cyrillic)
    Koi8r,
}

impl CliEncoding {
    fn to_encoding(self) -> &'static Encoding {
        match self {
            CliEncoding::Cp1252 => WINDOWS_1252,
            CliEncoding::Utf8 => UTF_8,
            CliEncoding::Cp866 => IBM866,
            CliEncoding::Cp1251 => WINDOWS_1251,
            CliEncoding::Iso8859_1 => WINDOWS_1252,
            CliEncoding::Iso8859_5 => ISO_8859_5,
            CliEncoding::Koi8r => KOI8_R,
        }
    }
}

/// Returns `base` or `base_N` (N starting at 2) so that the result is not
/// present in `used`, and records the result in `used`.
pub fn unique_table_name(base: &str, used: &mut std::collections::HashSet<String>) -> String {
    let mut name = base.to_string();
    let mut suffix = 2;
    while used.contains(&name) {
        name = format!("{base}_{suffix}");
        suffix += 1;
    }
    used.insert(name.clone());
    name
}

/// Runs the conversion for parsed [`Args`].
///
/// # Errors
///
/// Returns an error when arguments are inconsistent, an input file cannot be
/// read or parsed, a memo block cannot be resolved, or SQLite reports an
/// error.
pub fn run(args: Args) -> Result<()> {
    let Args {
        dbf_files,
        output,
        table,
        memo,
        encoding,
        batch_size,
        progress,
        drop_table,
        index,
        post_sql,
        post_jin_sql,
        post_jin_var,
        change_type_col_sql,
        text2int,
        col_excl,
        ru_chardate,
        norm_check,
        list_fields,
        limit,
    } = args;

    ensure!(
        !dbf_files.is_empty(),
        "at least one DBF file must be specified"
    );
    ensure!(
        table.is_empty() || table.len() == dbf_files.len(),
        "number of --table arguments ({}) must match number of DBF files ({})",
        table.len(),
        dbf_files.len()
    );
    ensure!(
        memo.is_empty() || memo.len() == dbf_files.len(),
        "number of --memo arguments ({}) must match number of DBF files ({})",
        memo.len(),
        dbf_files.len()
    );

    let encoding = encoding.to_encoding();
    let jinja_vars = parse_jinja_vars(&post_jin_var)?;

    let output_path = output.unwrap_or_else(|| {
        let stem = Path::new(&dbf_files[0])
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output");
        format!("{stem}.sqlite")
    });

    let mut used_table_names = std::collections::HashSet::new();
    let mut total_imported = 0usize;

    for (file_idx, dbf_file) in dbf_files.iter().enumerate() {
        let base_table_name = table.get(file_idx).cloned().unwrap_or_else(|| {
            Path::new(dbf_file)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("data")
                .to_lowercase()
                .replace('-', "_")
        });
        let table_name = unique_table_name(&base_table_name, &mut used_table_names);

        let reader =
            DbfReader::open(dbf_file).with_context(|| format!("failed to open {dbf_file}"))?;

        if list_fields {
            print_fields(dbf_file, &reader);
            continue;
        }

        if !change_type_col_sql.is_empty() {
            let sql = sqlite_writer::change_column_type_sql(
                &table_name,
                &reader.fields,
                &change_type_col_sql,
            )?;
            println!("{sql}");
            continue;
        }

        if norm_check {
            let stats = column_uniqueness(dbf_file, &reader, Some(encoding))?;
            print!("{}", format_column_stats(&stats));
            if file_idx + 1 < dbf_files.len() {
                println!();
            }
            continue;
        }

        let excluded_columns =
            sqlite_writer::resolve_column_indices(&table_name, &reader.fields, &col_excl)?;
        if !excluded_columns.is_empty() && excluded_columns.len() == reader.fields.len() {
            bail!(
                "all columns are excluded by --col-excl; nothing to import into table {table_name}"
            );
        }

        let int_columns = resolve_text2int_columns(&table_name, &reader.fields, &text2int)?;
        if let Some(&idx) = int_columns
            .iter()
            .find(|idx| excluded_columns.contains(idx))
        {
            bail!(
                "column {} is listed in both --col-excl and --text2int",
                sqlite_writer::sanitize_column_name(&reader.fields[idx].name, idx)
            );
        }

        let date_columns = resolve_chardate_columns(&table_name, &reader.fields, &ru_chardate)?;
        for &idx in &date_columns {
            let name = sqlite_writer::sanitize_column_name(&reader.fields[idx].name, idx);
            if excluded_columns.contains(&idx) {
                bail!("column {name} is listed in both --col-excl and --ru-chardate");
            }
            if int_columns.contains(&idx) {
                bail!("column {name} is listed in both --text2int and --ru-chardate");
            }
        }

        if !int_columns.is_empty() {
            validate_text2int(dbf_file, &reader, encoding, &int_columns)?;
        }
        if !date_columns.is_empty() {
            validate_chardate(dbf_file, &reader, encoding, &date_columns)?;
        }

        let memo_reader = match memo.get(file_idx).filter(|m| !m.is_empty()) {
            Some(path) => Some(
                MemoReader::open(path, reader.header.version, Some(encoding))
                    .with_context(|| format!("failed to open memo file {path}"))?,
            ),
            None => auto_detect_memo(dbf_file, reader.header.version, encoding),
        };

        let column_options = sqlite_writer::ColumnOptions {
            int_columns,
            date_columns,
            excluded_columns,
        };
        let mut writer = SqliteWriter::new_with_column_options(
            &output_path,
            &table_name,
            &reader.fields,
            batch_size,
            &column_options,
        )
        .with_context(|| format!("failed to create table {table_name}"))?;
        if drop_table {
            writer.reset_table()?;
        }

        let total = if limit == 0 {
            reader.header.record_count as usize
        } else {
            limit.min(reader.header.record_count as usize)
        };

        let pb = progress.then(|| {
            let pb = ProgressBar::new(total as u64);
            pb.set_style(
                ProgressStyle::default_bar()
                    .template(
                        "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} ({eta})",
                    )
                    .expect("progress template is valid")
                    .progress_chars("#>-"),
            );
            pb
        });

        let mut imported = 0usize;
        let mut memo_values: Vec<Option<String>> = Vec::new();

        for record_result in reader.records(dbf_file, Some(encoding))? {
            if imported >= total {
                break;
            }

            let record =
                record_result.with_context(|| format!("failed to read a record of {dbf_file}"))?;

            memo_values.clear();
            if let Some(memo) = &memo_reader {
                for &memo_idx in writer.memo_fields() {
                    let block = record
                        .get(memo_idx)
                        .and_then(|v| v.as_deref())
                        .and_then(|v| v.parse::<i32>().ok())
                        .unwrap_or(0);
                    let text = if block > 0 {
                        memo.read_memo_packed(block)?
                    } else {
                        None
                    };
                    memo_values.push(text);
                }
            } else {
                memo_values.resize(writer.memo_fields().len(), None);
            }

            writer.insert_record(&record, &memo_values)?;
            imported += 1;

            if let Some(pb) = &pb {
                pb.inc(1);
            }
        }

        if let Some(pb) = pb {
            pb.finish_with_message(format!("{table_name}: imported {imported} records"));
        }

        writer.finish()?;

        if !index.is_empty() {
            writer.create_index(&index)?;
        }

        println!("Imported {imported} records into {output_path} (table: {table_name})");
        total_imported += imported;
    }

    if !list_fields && change_type_col_sql.is_empty() && !norm_check {
        if !post_sql.is_empty() {
            apply_post_sql(&output_path, &post_sql)?;
        }
        if !post_jin_sql.is_empty() {
            apply_post_jin_sql(&output_path, &post_jin_sql, &jinja_vars)?;
        }
        println!(
            "Total imported: {total_imported} records across {} table(s)",
            dbf_files.len()
        );
    }
    Ok(())
}

/// Parses `KEY=VALUE` pairs for `--post-jin-var`.
fn parse_jinja_vars(items: &[String]) -> Result<BTreeMap<String, String>> {
    let mut vars = BTreeMap::new();
    for item in items {
        let Some((key, value)) = item.split_once('=') else {
            bail!("invalid --post-jin-var {item:?}: expected KEY=VALUE");
        };
        let key = key.trim();
        if key.is_empty() {
            bail!("invalid --post-jin-var {item:?}: key is empty");
        }
        vars.insert(key.to_string(), value.to_string());
    }
    Ok(vars)
}

/// Executes each SQL file rendered with MiniJinja against the output
/// database in order.
///
/// Templates receive `vars` (from `--post-jin-var`) and a `query(sql)`
/// function that runs a query on the database and returns rows as objects
/// keyed by column name.
fn apply_post_jin_sql(
    db_path: &str,
    sql_files: &[String],
    vars: &BTreeMap<String, String>,
) -> Result<()> {
    let conn = Connection::open(db_path)
        .with_context(|| format!("failed to open {db_path} for --post-jin-sql"))?;
    let conn = Arc::new(Mutex::new(conn));

    let mut env = Environment::new();
    let query_conn = Arc::clone(&conn);
    env.add_function("query", move |sql: String| -> Result<Value, MjError> {
        let guard = query_conn
            .lock()
            .map_err(|_| MjError::new(ErrorKind::InvalidOperation, "database lock is poisoned"))?;
        query_rows(&guard, &sql)
    });

    let vars_value: Value = vars
        .iter()
        .map(|(k, v)| (k.clone(), Value::from(v.as_str())))
        .collect();
    let mut ctx: BTreeMap<&str, Value> = BTreeMap::new();
    ctx.insert("vars", vars_value);

    for path in sql_files {
        let template = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read SQL file {path}"))?;
        let rendered = env
            .render_str(&template, &ctx)
            .with_context(|| format!("failed to render SQL template {path}"))?;
        let guard = conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database lock is poisoned"))?;
        guard
            .execute_batch(&rendered)
            .with_context(|| format!("failed to execute SQL file {path}"))?;
    }
    Ok(())
}

/// Runs `sql` and returns the rows as a sequence of objects keyed by column
/// name. SQL errors are reported as MiniJinja template errors.
fn query_rows(conn: &Connection, sql: &str) -> Result<Value, MjError> {
    let map_err = |e: rusqlite::Error| {
        MjError::new(ErrorKind::InvalidOperation, format!("query failed: {e}"))
    };
    let mut stmt = conn.prepare(sql).map_err(map_err)?;
    let col_names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    let mut rows = stmt.query([]).map_err(map_err)?;
    let mut out: Vec<Value> = Vec::new();
    while let Some(row) = rows.next().map_err(map_err)? {
        let mut map: BTreeMap<String, Value> = BTreeMap::new();
        for (idx, name) in col_names.iter().enumerate() {
            let raw = row.get_ref(idx).map_err(map_err)?;
            let value = match raw {
                rusqlite::types::ValueRef::Null => Value::from(()),
                rusqlite::types::ValueRef::Integer(i) => Value::from(i),
                rusqlite::types::ValueRef::Real(f) => Value::from(f),
                rusqlite::types::ValueRef::Text(t) => {
                    Value::from(String::from_utf8_lossy(t).into_owned())
                }
                rusqlite::types::ValueRef::Blob(b) => Value::from(hex::encode(b)),
            };
            map.insert(name.clone(), value);
        }
        out.push(map.into_iter().collect());
    }
    Ok(out.into_iter().collect())
}

/// Executes each SQL script against the output database in order.
fn apply_post_sql(db_path: &str, sql_files: &[String]) -> Result<()> {
    let conn = Connection::open(db_path)
        .with_context(|| format!("failed to open {db_path} for --post-sql"))?;
    for path in sql_files {
        let sql = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read SQL file {path}"))?;
        conn.execute_batch(&sql)
            .with_context(|| format!("failed to execute SQL file {path}"))?;
    }
    Ok(())
}

/// Uniqueness statistics for one text column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnStat {
    pub name: String,
    pub total: usize,
    pub unique: usize,
    /// Sum of character lengths of all non-empty values.
    pub total_chars: usize,
}

impl ColumnStat {
    /// Percentage of distinct values among non-empty values (0.0 when empty).
    pub fn unique_percent(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.unique as f64 * 100.0 / self.total as f64
        }
    }

    /// Average character length of non-empty values (0.0 when empty).
    pub fn average_length(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.total_chars as f64 / self.total as f64
        }
    }

    /// Normalization score: `(total - unique) * average_length`.
    pub fn score(&self) -> f64 {
        (self.total - self.unique) as f64 * self.average_length()
    }
}

/// Counts non-empty and distinct values for text columns (`C` and `V`).
pub fn column_uniqueness(
    dbf_file: &str,
    reader: &DbfReader,
    encoding: Option<&'static Encoding>,
) -> Result<Vec<ColumnStat>> {
    let text_cols: Vec<(usize, String)> = reader
        .fields
        .iter()
        .enumerate()
        .filter(|(_, f)| matches!(f.field_type, DbfType::Character | DbfType::VarChar))
        .map(|(i, f)| (i, sqlite_writer::sanitize_column_name(&f.name, i)))
        .collect();

    let mut totals = vec![0usize; text_cols.len()];
    let mut total_chars = vec![0usize; text_cols.len()];
    let mut uniques: Vec<HashSet<String>> = vec![HashSet::new(); text_cols.len()];

    for record in reader.records(dbf_file, encoding)? {
        let record = record?;
        for (slot, (col_idx, _)) in text_cols.iter().enumerate() {
            if let Some(value) = record.get(*col_idx).and_then(|v| v.as_deref()) {
                if !value.is_empty() {
                    totals[slot] += 1;
                    total_chars[slot] += value.chars().count();
                    uniques[slot].insert(value.to_owned());
                }
            }
        }
    }

    Ok(text_cols
        .iter()
        .enumerate()
        .map(|(slot, (_, name))| ColumnStat {
            name: name.clone(),
            total: totals[slot],
            unique: uniques[slot].len(),
            total_chars: total_chars[slot],
        })
        .collect())
}

/// Resolves `--text2int` column names and checks that they refer to text
/// (`C`/`V`) fields.
fn resolve_text2int_columns(
    table: &str,
    fields: &[DbfField],
    requested: &[String],
) -> Result<Vec<usize>> {
    let indices = sqlite_writer::resolve_column_indices(table, fields, requested)?;
    for (i, field) in fields.iter().enumerate() {
        if indices.contains(&i)
            && !matches!(field.field_type, DbfType::Character | DbfType::VarChar)
        {
            bail!(
                "column {} is not a text column ({:?}); --text2int accepts Character/VarChar fields",
                sqlite_writer::sanitize_column_name(&field.name, i),
                field.field_type
            );
        }
    }
    Ok(indices)
}

/// Validates that every non-empty value in `int_columns` parses as `i64`.
fn validate_text2int(
    dbf_file: &str,
    reader: &DbfReader,
    encoding: &'static Encoding,
    int_columns: &[usize],
) -> Result<()> {
    let names: Vec<String> = int_columns
        .iter()
        .map(|&i| sqlite_writer::sanitize_column_name(&reader.fields[i].name, i))
        .collect();

    for (row, record) in reader.records(dbf_file, Some(encoding))?.enumerate() {
        let record = record?;
        for (slot, &col) in int_columns.iter().enumerate() {
            if let Some(value) = record.get(col).and_then(|v| v.as_deref()) {
                let trimmed = value.trim();
                if !trimmed.is_empty() && trimmed.parse::<i64>().is_err() {
                    bail!(
                        "column {}: value {:?} in record {} is not a 64-bit signed integer",
                        names[slot],
                        value,
                        row + 1
                    );
                }
            }
        }
    }
    Ok(())
}

/// Resolves `--ru-chardate` column names and checks that they refer to text
/// (`C`/`V`) fields.
fn resolve_chardate_columns(
    table: &str,
    fields: &[DbfField],
    requested: &[String],
) -> Result<Vec<usize>> {
    let indices = sqlite_writer::resolve_column_indices(table, fields, requested)?;
    for (i, field) in fields.iter().enumerate() {
        if indices.contains(&i)
            && !matches!(field.field_type, DbfType::Character | DbfType::VarChar)
        {
            bail!(
                "column {} is not a text column ({:?}); --ru-chardate accepts Character/VarChar fields",
                sqlite_writer::sanitize_column_name(&field.name, i),
                field.field_type
            );
        }
    }
    Ok(indices)
}

/// Validates that every non-empty value in `date_columns` is a valid
/// `dd.MM.yyyy` date.
fn validate_chardate(
    dbf_file: &str,
    reader: &DbfReader,
    encoding: &'static Encoding,
    date_columns: &[usize],
) -> Result<()> {
    let names: Vec<String> = date_columns
        .iter()
        .map(|&i| sqlite_writer::sanitize_column_name(&reader.fields[i].name, i))
        .collect();

    for (row, record) in reader.records(dbf_file, Some(encoding))?.enumerate() {
        let record = record?;
        for (slot, &col) in date_columns.iter().enumerate() {
            if let Some(value) = record.get(col).and_then(|v| v.as_deref()) {
                let trimmed = value.trim();
                if !trimmed.is_empty() && sqlite_writer::ru_date_to_iso(trimmed).is_none() {
                    bail!(
                        "column {}: value {:?} in record {} is not a valid dd.MM.yyyy date",
                        names[slot],
                        value,
                        row + 1
                    );
                }
            }
        }
    }
    Ok(())
}

/// Renders stats as aligned comma-separated rows sorted by `score` descending
/// (ties: total descending, then name).
pub fn format_column_stats(stats: &[ColumnStat]) -> String {
    let mut rows: Vec<&ColumnStat> = stats.iter().collect();
    rows.sort_by(|a, b| {
        b.score()
            .total_cmp(&a.score())
            .then_with(|| b.total.cmp(&a.total))
            .then_with(|| a.name.cmp(&b.name))
    });

    let pcts: Vec<String> = rows
        .iter()
        .map(|s| format!("{:.2}%", s.unique_percent()))
        .collect();
    let scores: Vec<String> = rows.iter().map(|s| format!("{:.2}", s.score())).collect();

    let w_name = rows
        .iter()
        .map(|s| s.name.len())
        .chain(std::iter::once("column".len()))
        .max()
        .unwrap_or(0);
    let w_total = rows
        .iter()
        .map(|s| s.total.to_string().len())
        .chain(std::iter::once("total".len()))
        .max()
        .unwrap_or(0);
    let w_unique = rows
        .iter()
        .map(|s| s.unique.to_string().len())
        .chain(std::iter::once("unique".len()))
        .max()
        .unwrap_or(0);
    let w_pct = pcts
        .iter()
        .map(String::len)
        .chain(std::iter::once("unique%".len()))
        .max()
        .unwrap_or(0);
    let w_score = scores
        .iter()
        .map(String::len)
        .chain(std::iter::once("score".len()))
        .max()
        .unwrap_or(0);

    let mut out = String::new();
    out.push_str(&format!(
        "{:<w_name$}, {:>w_total$}, {:>w_unique$}, {:>w_pct$}, {:>w_score$}\n",
        "column", "total", "unique", "unique%", "score"
    ));
    for ((row, pct), score) in rows.iter().zip(&pcts).zip(&scores) {
        out.push_str(&format!(
            "{:<w_name$}, {:>w_total$}, {:>w_unique$}, {:>w_pct$}, {:>w_score$}\n",
            row.name, row.total, row.unique, pct, score
        ));
    }
    out
}

fn print_fields(dbf_file: &str, reader: &DbfReader) {
    println!("DBF File: {dbf_file}");
    println!("Version: {:?}", reader.header.version);
    println!("Date: {:?}", reader.header.date());
    println!("Record count: {}", reader.header.record_count);
    println!("Record length: {}", reader.header.record_length);
    println!("Fields:");
    for (i, field) in reader.fields.iter().enumerate() {
        println!(
            "  {i}: {} ({:?}, len={}, dec={})",
            field.name, field.field_type, field.length, field.decimal_count
        );
    }
    println!();
}

/// Looks for `<stem>.fpt` / `<stem>.FPT` next to the DBF file.
fn auto_detect_memo(
    dbf_file: &str,
    version: DbfVersion,
    encoding: &'static Encoding,
) -> Option<MemoReader> {
    let dbf_path = Path::new(dbf_file);
    let stem = dbf_path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let parent = dbf_path.parent().unwrap_or_else(|| Path::new("."));

    for ext in ["fpt", "FPT"] {
        let memo_path = parent.join(format!("{stem}.{ext}"));
        if !memo_path.exists() {
            continue;
        }
        eprintln!(
            "Auto-detected memo file for {dbf_file}: {}",
            memo_path.display()
        );
        let Some(path) = memo_path.to_str() else {
            eprintln!(
                "warning: memo file path is not valid UTF-8: {}",
                memo_path.display()
            );
            return None;
        };
        return match MemoReader::open(path, version, Some(encoding)) {
            Ok(memo) => Some(memo),
            Err(e) => {
                eprintln!(
                    "warning: failed to open memo file {}: {e}",
                    memo_path.display()
                );
                None
            }
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{ColumnStat, format_column_stats, unique_table_name};
    use std::collections::HashSet;

    fn stat(name: &str, total: usize, unique: usize, total_chars: usize) -> ColumnStat {
        ColumnStat {
            name: name.to_string(),
            total,
            unique,
            total_chars,
        }
    }

    #[test]
    fn deduplicates_table_names() {
        let mut used = HashSet::new();
        assert_eq!(unique_table_name("card", &mut used), "card");
        assert_eq!(unique_table_name("card", &mut used), "card_2");
        assert_eq!(unique_table_name("card", &mut used), "card_3");
        assert_eq!(unique_table_name("orders", &mut used), "orders");
        assert_eq!(unique_table_name("card_2", &mut used), "card_2_2");
    }

    #[test]
    fn unique_percent_and_score_handle_empty_column() {
        let empty = stat("empty", 0, 0, 0);
        assert_eq!(empty.unique_percent(), 0.0);
        assert_eq!(empty.average_length(), 0.0);
        assert_eq!(empty.score(), 0.0);

        let half = stat("half", 4, 2, 8);
        assert_eq!(half.unique_percent(), 50.0);
        assert_eq!(half.average_length(), 2.0);
        assert_eq!(half.score(), 4.0);
    }

    #[test]
    fn column_stats_are_sorted_by_score_and_aligned() {
        let stats = vec![
            stat("id", 10, 10, 30),
            stat("town", 10, 2, 50),
            stat("sex", 10, 1, 30),
        ];
        let out = format_column_stats(&stats);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], "column, total, unique, unique%, score");

        let names: Vec<&str> = lines[1..]
            .iter()
            .map(|l| l.split(',').next().unwrap().trim())
            .collect();
        assert_eq!(names, vec!["town", "sex", "id"]); // score 40, 27, 0

        // aligned: equal line lengths and equal comma positions
        assert!(lines.windows(2).all(|w| w[0].len() == w[1].len()));
        let comma_pos: Vec<usize> = lines.iter().map(|l| l.find(',').unwrap()).collect();
        assert!(comma_pos.windows(2).all(|w| w[0] == w[1]));

        fn fields(line: &str) -> Vec<&str> {
            line.split(',').map(str::trim).collect()
        }
        assert_eq!(fields(lines[1]), vec!["town", "10", "2", "20.00%", "40.00"]);
        assert_eq!(fields(lines[2]), vec!["sex", "10", "1", "10.00%", "27.00"]);
        assert_eq!(fields(lines[3]), vec!["id", "10", "10", "100.00%", "0.00"]);
    }
}

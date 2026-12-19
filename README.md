# dbf2sqlite

**English** | [Русский](README_RU.md)

High-performance FoxPro/XBase DBF to SQLite converter written in Rust.

Repository: <https://github.com/rom38/dbf2sqlite>

Based on algorithms from [pgdbf](https://github.com/kstrauser/pgdbf) by Kirk Strauser.

## Features

- **Direct SQLite output** - no intermediate SQL dump
- **Multiple DBF files** into single SQLite database
- **FoxPro/Visual FoxPro DBF formats** (signatures 0x30, 0x31, 0x32, 0x33, 0x43, 0x63, 0x8b, 0xcb, 0xfb)
- **Memo file support** (.fpt/.FPT auto-detection)
- **Skips deleted records** automatically
- **WAL mode** for fast bulk inserts
- **Character encoding conversion** (CP1251 default, supports UTF-8, CP1252, CP866, ISO-8859-1, ISO-8859-5, KOI8-R)
- **Progress bar** support
- **Configurable batch size** for memory efficiency
- **Post-import SQL scripts** (`--post-sql file.sql`, repeatable)
- **Cross-platform**: Linux, Windows, macOS

## Installation

### From Source (Linux/macOS)
```bash
git clone https://github.com/rom38/dbf2sqlite
cd dbf2sqlite
cargo build --release
# Binary at ./target/release/dbf2sqlite
```

### Cross-compile for Windows (from Linux)
```bash
rustup target add x86_64-pc-windows-gnu
sudo apt install mingw-w64  # or equivalent
cargo build --release --target x86_64-pc-windows-gnu
# Binary at ./target/x86_64-pc-windows-gnu/release/dbf2sqlite.exe
```

## Usage

### Single file
```bash
dbf2sqlite input.dbf -o output.sqlite
dbf2sqlite input.dbf -o output.sqlite --progress
dbf2sqlite input.dbf -t mytable -o output.sqlite
```

### Multiple files into one database
```bash
# Auto table names from filenames
dbf2sqlite customers.dbf orders.dbf products.dbf -o database.sqlite --progress

# Custom table names
dbf2sqlite file1.dbf file2.dbf -o database.sqlite -t customers -t orders --progress
```

### Other options
```bash
# List fields without importing
dbf2sqlite input.dbf --list-fields

# Specify encoding (for non-CP1251 files)
dbf2sqlite input.dbf -o output.sqlite --encoding utf8

# Limit records for testing
dbf2sqlite input.dbf -o output.sqlite --limit 100

# Drop existing tables and recreate
dbf2sqlite input.dbf -o output.sqlite --drop-table

# Create indexes
dbf2sqlite input.dbf -o output.sqlite --index id --index name

# Run an SQL script against the output database after import
dbf2sqlite input.dbf -o output.sqlite --post-sql post.sql

# Run a MiniJinja-templated SQL script after import
dbf2sqlite input.dbf -o output.sqlite --post-jin-sql normalize.sql.j2 --post-jin-var table=input

# Print reference SQL that converts a column to INTEGER (no import)
dbf2sqlite input.dbf --change-type-col-sql numibj

# Print uniqueness statistics for text columns (no import)
dbf2sqlite input.dbf --norm-check

# Store text column as INTEGER (validates all values as 64-bit integers)
dbf2sqlite input.dbf -o output.sqlite --text2int numibj

# Skip columns when creating the table
dbf2sqlite input.dbf -o output.sqlite --col-excl temp_id memo1

# Convert dd.MM.yyyy text column to DATE
dbf2sqlite input.dbf -o output.sqlite --ru-chardate birthdate docdate
```

### Post-import SQL scripts (`--post-sql`)

After all DBF files are imported (not used with `--list-fields`), each SQL file is executed against the output database with `sqlite3_exec`-style batching (`execute_batch`). A single file may contain multiple SQL statements separated by `;`; `--` and `/* */` comments are supported.

```sql
-- post.sql
CREATE TABLE summary AS SELECT COUNT(*) AS total FROM customers;
CREATE INDEX idx_customers_name ON customers(name);
UPDATE customers SET name = trim(name);
```

```bash
dbf2sqlite customers.dbf -o db.sqlite --post-sql post.sql
dbf2sqlite customers.dbf -o db.sqlite --post-sql 01_cleanup.sql --post-sql 02_report.sql
```

Notes:
- Statements in a file run in order; on the first error execution stops and the command fails (`failed to execute SQL file ...`)
- Multiple `--post-sql` files are executed in the order given
- Transactions (`BEGIN; ...; COMMIT;`) and triggers with `;` inside `BEGIN ... END` work
- Only SQL statements are supported — `sqlite3` dot-commands (`.mode`, `.dump`, `.read`) are not

### Templated SQL scripts (`--post-jin-sql`)

Like `--post-sql`, but each file is first rendered with [MiniJinja](https://github.com/mitsuhiko/minijinja) (Jinja2-compatible templates) and then executed against the output database after the import and after any `--post-sql` files.

```bash
dbf2sqlite input.dbf -o output.sqlite --post-jin-sql normalize.sql.j2 --post-jin-var table=input
```

Template context:
- `vars` — object with variables passed as repeated `--post-jin-var KEY=VALUE` (all values are strings; missing keys are undefined, use `| default("...")`)
- `query(sql)` — runs a query on the output database and returns rows as objects keyed by column name, e.g. `{% set cols = query("PRAGMA table_info('" ~ vars.table ~ "')") %}` gives `col.name`, `col.type`, `col.pk`, `col.notnull`, `col.dflt_value`, `col.cid`
- Standard MiniJinja features work: `{% set %}`, `{% for %}` + `loop.last`, `{% if %}`/`{% else %}`/`{% endif %}`, `in`, `~` concatenation, filters such as `| default("...")`
- Multiple `--post-jin-sql` files execute in order; an invalid `--post-jin-var` fails before the import, a render or SQL error fails with the file name

A complete working example (dictionary normalization with `PRAGMA table_info`, table rebuild, foreign keys and indexes) lives in `tests/convert.rs` as `JINJA_NORMALIZE_SQL`.

### Type-change SQL generator (`--change-type-col-sql`)

Prints a ready-to-use table-rebuild script and exits without creating a database. Typical flow: generate the script, save it, then apply it with `--post-sql`.

```bash
dbf2sqlite card.dbf -t card --change-type-col-sql numibj > change_type.sql
dbf2sqlite card.dbf -o card.sqlite --post-sql change_type.sql
```

The generated script creates `<table>_new` with the listed columns declared `INTEGER`, copies rows with `CAST(... AS INTEGER)` (text columns are trimmed; empty/blank values become `NULL`, fractional parts are truncated), drops the old table, renames the new one, and ends with `VACUUM`. Column names are matched case-insensitively against both the SQLite column name and the original DBF field name. Indexes/triggers/views referencing the table must be recreated manually.

### Text-to-integer columns (`--text2int`)

Stores the listed text columns (`C`/`V`) as `INTEGER` during import:

```bash
dbf2sqlite input.dbf -o output.sqlite --text2int numibj
dbf2sqlite input.dbf -o output.sqlite --text2int num code
```

- Every non-empty value in the selected columns must be a signed 64-bit integer (`-9223372036854775808`..`9223372036854775807`); leading zeros and surrounding spaces are accepted
- Validation runs before anything is written: if any value does not match, the command fails with the column, value and record number, and the output database is not created/modified
- Empty cells become `NULL`; the column is declared `INTEGER`
- Column names are matched case-insensitively; non-text columns and unknown names are rejected

### Russian text dates (`--ru-chardate`)

Converts text columns (`C`/`V`) that store dates as `dd.MM.yyyy` into the `DATE` column type with `yyyy-MM-dd` values:

```bash
dbf2sqlite input.dbf -o output.sqlite --ru-chardate birthdate docdate
```

- Every non-empty value must match the strict `dd.MM.yyyy` pattern (10 characters, two digits for day/month, four for year) and be a real calendar date; leading/trailing spaces are ignored
- Validation runs before anything is written: an invalid value fails the command with the column, value and record number, and the output database is not created/modified
- Empty cells become `NULL`; the column is declared `DATE`
- Column names are matched case-insensitively; non-text columns and unknown names are rejected
- A column cannot be listed in both `--ru-chardate` and `--col-excl` or `--text2int`

### Excluding columns (`--col-excl`)

Omits the listed columns from the created SQLite table (both schema and inserted values):

```bash
dbf2sqlite input.dbf -o output.sqlite --col-excl temp_id memo1
```

- Column names are matched case-insensitively against the SQLite column name and the original DBF field name; unknown names are rejected
- Remaining columns keep their original order; at least one column must remain (`all columns are excluded` error otherwise)
- A column cannot be listed in both `--col-excl` and `--text2int`
- Excluded memo fields are not resolved from the FPT file
- Works with `--drop-table` (the recreated table keeps the reduced schema)

### Normalization check (`--norm-check`)

Scans text columns (`C` and `V`; memo fields are excluded) of the input DBF file(s) and prints uniqueness statistics, sorted by `score` descending (best candidates for normalization first). Rows are comma-separated and space-padded so every field lines up vertically:

```
column    , total, unique, unique%,     score
placebir  , 14434,   1284,   8.90%, 397045.46
compnew   , 14716,      4,   0.03%, 220680.00
...
```

- `total` — number of non-empty values, `unique` — number of distinct non-empty values
- `unique%` — `unique / total * 100` (`0.00%` for an empty column)
- `score` — `(total - unique) * average value length`, where the average length is measured in characters over non-empty values (`0.00` for an empty or all-unique column)
- Column names are the SQLite column names produced by the converter
- Multiple input files are printed one block after another, separated by a blank line
- Exits without importing (the output database is not created)

### Passing column lists to options

`--text2int`, `--change-type-col-sql` and `--index` take a space-separated list of column names (the flag may also be repeated):

```bash
dbf2sqlite card.dbf --text2int num code
dbf2sqlite card.dbf --text2int num --text2int code
```

- Commas are not separators: `--text2int num,code` is treated as a single column name (`column num,code not found`)
- These options consume values greedily until the next flag, so put the DBF file(s) first (`dbf2sqlite card.dbf --text2int num`) or separate with `--` (`dbf2sqlite --text2int num -- card.dbf`); otherwise the file name is swallowed as a column name
- `-t/--table` and `-m/--memo` take exactly one value per occurrence and must be repeated for multiple files: `-t customers -t orders` (`-t customers orders` would make `orders` an input file)
- Input DBF files are positional and space-separated: `dbf2sqlite a.dbf b.dbf -o db.sqlite`

## CLI Options

```
Usage: dbf2sqlite [OPTIONS] [DBF_FILE]...

Arguments:
  [DBF_FILE]...    Input DBF file path(s); at least one is required

Options:
  -o, --output <SQLITE_FILE>      Output SQLite file path
  -t, --table <TABLE_NAME>        Table name(s) (default: derived from filename)
  -m, --memo <MEMO_FILE>          Memo file path(s) (auto-detects .fpt/.FPT)
  -e, --encoding <ENCODING>       Character encoding [default: cp1251]
                                  [possible values: cp1252, utf8, cp866, cp1251, iso8859-1, iso8859-5, koi8r]
      --batch-size <BATCH_SIZE>   Insert batch size [default: 1000]
  -p, --progress                  Show progress bar
      --drop-table                Drop tables if exist before creating
      --index <COLUMNS>...        Create indexes on specified columns (all tables)
      --post-sql <SQL_FILE>       Execute SQL file(s) against the output database after import
      --post-jin-sql <SQL_FILE>   Execute SQL file(s) rendered with MiniJinja after import
      --post-jin-var <KEY=VALUE>  Template variable for --post-jin-sql (repeatable)
      --change-type-col-sql <COLUMN>...
                                  Print reference SQL that changes the given column(s) to INTEGER and exit
      --text2int <COLUMN>...      Store the given text column(s) as INTEGER (non-empty values must fit in i64)
      --col-excl <COLUMN>...      Exclude the given column(s) from the output table
      --ru-chardate <COLUMN>...   Convert the given text column(s) from dd.MM.yyyy to DATE (yyyy-MM-dd)
      --norm-check                Print uniqueness stats for text columns and exit
      --list-fields               List fields and exit
      --limit <LIMIT>             Limit records per file (0 = all) [default: 0]
  -h, --help                      Print help
  -V, --version                   Print version
```

## Type Mapping

| DBF Type | Description | SQLite Type |
|----------|-------------|-------------|
| C | Character | TEXT |
| V | VarChar | TEXT |
| N | Numeric | REAL |
| F | Float | REAL |
| D | Date | TEXT (YYYY-MM-DD) |
| T | DateTime | TEXT (YYYY-MM-DD HH:MM:SS) |
| B | Double | REAL |
| I | Integer | INTEGER |
| L | Logical | INTEGER (0/1) |
| M | Memo | TEXT |
| Y | Currency | REAL |
| G | General | BLOB |
| P | Picture | BLOB |
| @ | Blob | BLOB |

## Library usage

The crate is also usable as a library (`dbf`, `memo`, `sqlite_writer`, `run`):

```rust
use dbf2sqlite::{DbfReader, SqliteWriter};

let reader = DbfReader::open("card.dbf")?;
let mut writer = SqliteWriter::new("card.sqlite", "card", &reader.fields, 1000)?;
for record in reader.records("card.dbf", Some(encoding_rs::WINDOWS_1251))? {
    writer.insert_record(&record?, &[])?;
}
writer.finish()?;
```

## Performance

- SQLite WAL mode for fast bulk inserts
- Memory-mapped memo file reading
- Batched inserts (configurable batch size)
- Row binding without intermediate string clones
- Progress tracking with indicatif
- Measured: `card.dbf` (14716 rows × 105 fields, CP1251) converts in ~7 s on aarch64

## Encoding

Default is **CP1251** (Windows Cyrillic) since most FoxPro data in CIS regions uses this encoding.

For other encodings:
```bash
dbf2sqlite input.dbf -o out.sqlite --encoding utf8
dbf2sqlite input.dbf -o out.sqlite --encoding cp1252
dbf2sqlite input.dbf -o out.sqlite --encoding cp866
```

## License

GPL-3.0-or-later (same as pgdbf)
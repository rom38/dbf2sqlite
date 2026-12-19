# AGENTS.md - dbf2sqlite

## Project Overview
FoxPro DBF → SQLite converter in Rust (repo root here; upstream: https://github.com/rom38/dbf2sqlite). Sibling dev files live one level up: `../tst-vfp.py` (Python prototype using `dbfread`), `../pgdbf/` (C reference, git history removed), `../card.dbf` + `../card.cdx` (real test data: 105 fields, 16186 header records, ~14716 active), `../parse_dbf.md` (DBF/FPT binary format reference — read before touching parsers).

## Skills
- Before writing, reviewing, or refactoring Rust code (`.rs`, `Cargo.toml`), load the `rust-skills` skill via the `skill` tool — installed in project config at `../.kilo/skills/rust-skills/SKILL.md` (268 rules: ownership, errors, API design, memory, perf, tests; apply matching rule ids).
- For Kilo configuration/path questions (config files, skills, agents, commands), use the built-in `kilo-config` skill.

## Layout
- `src/lib.rs` - public API: `Args`/`run()` CLI logic, `unique_table_name`, `column_uniqueness`/`format_column_stats`, re-exports
- `src/main.rs` - thin entry point: `run(Args::parse())`
- `src/dbf.rs` - DBF header/field/record parsing, field decoding (shared header parser)
- `src/memo.rs` - FPT/DBT memo file reader (mmap, big-endian headers)
- `src/sqlite_writer.rs` - SQLite writes (WAL, batched inserts, `ColumnOptions`, `reset_table`, `change_column_type_sql`)
- `src/dbf_doc.md` / `src/dbf_asci_doc.md` - module docs (Mermaid / ASCII)
- `tests/convert.rs` + `tests/common/mod.rs` - synthetic DBF/FPT integration tests
- `.github/workflows/release.yml` - CI on push to `main` and PRs (fmt, clippy, tests, 4-target builds); pushing a `v*` tag creates a GitHub release with binaries

## Build
```bash
cargo build --release                 # Linux binary (LTO thin + strip)
rustup target add x86_64-pc-windows-gnu   # one-time
cargo build --release --target x86_64-pc-windows-gnu  # Windows .exe (needs mingw-w64)
```
`[profile.release]` uses `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"` — release links take ~9 min on aarch64.

## Run
```bash
./target/release/dbf2sqlite ../card.dbf -o /tmp/card.sqlite --progress
./target/release/dbf2sqlite file1.dbf file2.dbf -o db.sqlite -t t1 -t t2
./target/release/dbf2sqlite ../card.dbf --list-fields
```

## CLI options
`-o` output · `-t` table(s) · `-m` memo file(s) · `-e` encoding (default `cp1251`) · `--batch-size` · `-p/--progress` · `--drop-table` · `--index` · `--post-sql <FILE>` (repeatable, runs after import; multiple `;`-separated statements per file) · `--post-jin-sql <FILE>` (repeatable, MiniJinja-rendered SQL; context: `vars` from `--post-jin-var KEY=VALUE` + `query(sql)` returning rows keyed by column name; runs after `--post-sql`) · `--post-jin-var <KEY=VALUE>` (repeatable) · `--change-type-col-sql <COL>...` (prints type-change rebuild SQL, no import) · `--text2int <COL>...` (stores text columns as INTEGER after pre-validating i64, empty→NULL) · `--col-excl <COL>...` (drops columns from output schema/inserts; conflicts with `--text2int` on same column) · `--ru-chardate <COL>...` (validates dd.MM.yyyy text columns, stores yyyy-MM-dd as DATE, empty→NULL; conflicts with `--col-excl`/`--text2int`) · `--norm-check` (prints text-column uniqueness stats with score, sorted by score desc, no import) · `--list-fields` · `--limit`
Column-list options take space-separated names (`--text2int num code`) or repeat the flag; commas are not separators; DBF files go before greedy column options.

## Format quirks (hard-won, don't regress)
- DBF structures are little-endian; **FPT headers and memo block headers are big-endian**.
- FoxPro signatures 0x30/0x31/0x32 have a 263-byte DBC block after the terminator; skip it and verify position == `header_length`.
- Memo block refs: field length 4 → packed LE i32; length 10 → ASCII numeric.
- FPT block: 8-byte header (4B type + 4B length, BE) then data at `block_size * block_number`.
- CDX is an index file, not memo — only `.fpt`/`.FPT` are auto-detected.
- Deleted records are flagged `*` in byte 0 and must be skipped (card.dbf: 16186 → 14716).
- Memo content is resolved in `lib.rs::run` (not `main.rs`); `memo_values` must stay sized to `writer.memo_fields().len()` even when no memo reader exists (previous panic: index out of bounds).
- `read_header_and_fields` validates header length and field-length/record-length consistency; malformed files return errors, not panics.
- Multi-file runs auto-suffix duplicate table names (`card`, `card_2`).
- `--text2int`/`--ru-chardate` validate the whole column before creating the DB (errors reference column, value, record number); CSV comma is not a column separator.

## Testing
```bash
cargo test                       # 50 fast hermetic tests: unit + synthetic DBF/FPT integration
cargo test -- --ignored          # real ../card.dbf: 14716 rows, Cyrillic "Анисимова", 2014-03-13
cargo clippy --all-targets       # must stay warning-free
```
Manual spot-check:
```bash
./target/release/dbf2sqlite ../card.dbf -o /tmp/t.sqlite
sqlite3 /tmp/t.sqlite "SELECT num, family, name FROM card LIMIT 3;"
# Memo pair (known-good): https://github.com/yortus/DBFFile/files/4119657/test.zip
./target/release/dbf2sqlite /tmp/TEST.DBF -o /tmp/test.sqlite
sqlite3 /tmp/test.sqlite "SELECT customerid, note FROM test;"  # "John's note", "Jane's note"
```

## Known rough edges
- `--encoding iso8859-1` (enum `Iso8859_1`) is an alias of Windows-1252 (WHATWG behavior); `cp866`/`iso8859-5`/`koi8r` use real encoding_rs tables (IBM866 / ISO_8859_5 / KOI8_R).
- `../pgdbf/configure` fails on aarch64 (old `config.guess`) — use the C source for reference only.
- Release binaries are produced by pushing a `v*` tag (`git tag v0.2.1 && git push origin v0.2.1`); pushes to `main` only run CI (tests + artifacts in the Actions run, not Releases).

## Type mapping (DBF → SQLite)
C/V→TEXT · N/F/B→REAL · I→INTEGER · L→INTEGER 0/1 · D→TEXT `YYYY-MM-DD` · T→TEXT `YYYY-MM-DD HH:MM:SS` · M→TEXT (from FPT) · Y→REAL · G/P/@/W→BLOB

//! dbf2sqlite - Convert FoxPro/XBase DBF files to SQLite database

use clap::Parser;

fn main() -> anyhow::Result<()> {
    dbf2sqlite::run(dbf2sqlite::Args::parse())
}

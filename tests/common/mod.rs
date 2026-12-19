//! Helpers that build synthetic DBF/FPT files in memory for integration tests.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

pub fn temp_path(name: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "dbf2sqlite_test_{}_{}_{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed),
        name
    ));
    p
}

pub fn cleanup(paths: &[PathBuf]) {
    for p in paths {
        for suffix in ["", "-wal", "-shm"] {
            let f = PathBuf::from(format!("{}{}", p.display(), suffix));
            let _ = std::fs::remove_file(f);
        }
    }
}

fn push_field(v: &mut Vec<u8>, name: &str, ty: u8, len: u8, decimals: u8) {
    let mut name_bytes = [0u8; 11];
    name_bytes[..name.len()].copy_from_slice(name.as_bytes());
    v.extend_from_slice(&name_bytes);
    v.push(ty);
    v.extend_from_slice(&[0u8; 4]);
    v.push(len);
    v.push(decimals);
    let target = v.len() + 14;
    v.resize(target, 0);
}

fn push_text(out: &mut Vec<u8>, s: &str, len: usize) {
    let mut b = s.as_bytes().to_vec();
    b.resize(len, b' ');
    out.extend_from_slice(&b);
}

fn push_num(out: &mut Vec<u8>, s: &str, len: usize) {
    let padded = format!("{:>len$}", s, len = len);
    out.extend_from_slice(padded.as_bytes());
}

/// dBASE III file: NAME C(10), AGE N(3), BORN D(8), ACTIVE L(1).
/// 3 records, one of them deleted -> 2 active.
pub fn plain_dbf() -> Vec<u8> {
    let fields: [(&str, u8, u8, u8); 4] = [
        ("NAME", b'C', 10, 0),
        ("AGE", b'N', 3, 0),
        ("BORN", b'D', 8, 0),
        ("ACTIVE", b'L', 1, 0),
    ];
    let record_len: u16 = 1 + fields.iter().map(|f| f.2 as u16).sum::<u16>();
    let header_len: u16 = 32 + 32 * fields.len() as u16 + 1;

    let mut v = Vec::new();
    v.push(0x03);
    v.extend_from_slice(&[124, 1, 1]); // 2024-01-01
    v.extend_from_slice(&3u32.to_le_bytes());
    v.extend_from_slice(&header_len.to_le_bytes());
    v.extend_from_slice(&record_len.to_le_bytes());
    v.resize(32, 0);
    for (name, ty, len, dec) in fields {
        push_field(&mut v, name, ty, len, dec);
    }
    v.push(0x0D);

    // Record 1: ALICE, 42, 1980-01-15, true
    v.push(b' ');
    push_text(&mut v, "ALICE", 10);
    push_num(&mut v, "42", 3);
    v.extend_from_slice(b"19800115");
    v.push(b'T');
    // Record 2: BOB, empty age, empty date, false
    v.push(b' ');
    push_text(&mut v, "BOB", 10);
    push_num(&mut v, "", 3);
    v.extend_from_slice(b"00000000");
    v.push(b'N');
    // Record 3: deleted
    v.push(b'*');
    push_text(&mut v, "GHOST", 10);
    push_num(&mut v, "1", 3);
    v.extend_from_slice(b"19990101");
    v.push(b'T');

    assert_eq!(v.len() as u16 - header_len, 3 * record_len);
    v
}

/// dBASE III file with text columns for uniqueness stats:
/// TOWN has duplicates and one blank value, CODE is unique.
pub fn dupes_dbf() -> Vec<u8> {
    let fields: [(&str, u8, u8, u8); 2] = [("TOWN", b'C', 5, 0), ("CODE", b'C', 5, 0)];
    let record_len: u16 = 1 + 5 + 5;
    let header_len: u16 = 32 + 32 * fields.len() as u16 + 1;

    let mut v = Vec::new();
    v.push(0x03);
    v.extend_from_slice(&[124, 1, 1]);
    v.extend_from_slice(&4u32.to_le_bytes());
    v.extend_from_slice(&header_len.to_le_bytes());
    v.extend_from_slice(&record_len.to_le_bytes());
    v.resize(32, 0);
    for (name, ty, len, dec) in fields {
        push_field(&mut v, name, ty, len, dec);
    }
    v.push(0x0D);

    for (town, code) in [("A", "1"), ("A", "2"), ("B", "3"), ("", "4")] {
        v.push(b' ');
        push_text(&mut v, town, 5);
        push_text(&mut v, code, 5);
    }
    v
}

/// dBASE III file with a numeric-in-text column NUM C(20) and NAME C(5).
/// With `bad_value = true`, one NUM value is not a valid integer.
pub fn text2int_dbf(bad_value: bool) -> Vec<u8> {
    let fields: [(&str, u8, u8, u8); 2] = [("NUM", b'C', 20, 0), ("NAME", b'C', 5, 0)];
    let record_len: u16 = 1 + 20 + 5;
    let header_len: u16 = 32 + 32 * fields.len() as u16 + 1;

    let mut v = Vec::new();
    v.push(0x03);
    v.extend_from_slice(&[124, 1, 1]);
    v.extend_from_slice(&3u32.to_le_bytes());
    v.extend_from_slice(&header_len.to_le_bytes());
    v.extend_from_slice(&record_len.to_le_bytes());
    v.resize(32, 0);
    for (name, ty, len, dec) in fields {
        push_field(&mut v, name, ty, len, dec);
    }
    v.push(0x0D);

    let nums = [
        "00012012100810093321",
        "",
        if bad_value { "12x" } else { "-42" },
    ];
    for (num, name) in nums.iter().zip(["one", "two", "three"]) {
        v.push(b' ');
        push_text(&mut v, num, 20);
        push_text(&mut v, name, 5);
    }
    v
}

/// dBASE III file with a dd.MM.yyyy date column D C(10) and NAME C(5).
/// With `bad_value = true`, the second date is invalid (31.04.2024).
pub fn ru_date_dbf(bad_value: bool) -> Vec<u8> {
    let fields: [(&str, u8, u8, u8); 2] = [("D", b'C', 10, 0), ("NAME", b'C', 5, 0)];
    let record_len: u16 = 1 + 10 + 5;
    let header_len: u16 = 32 + 32 * fields.len() as u16 + 1;

    let mut v = Vec::new();
    v.push(0x03);
    v.extend_from_slice(&[124, 1, 1]);
    v.extend_from_slice(&3u32.to_le_bytes());
    v.extend_from_slice(&header_len.to_le_bytes());
    v.extend_from_slice(&record_len.to_le_bytes());
    v.resize(32, 0);
    for (name, ty, len, dec) in fields {
        push_field(&mut v, name, ty, len, dec);
    }
    v.push(0x0D);

    let second = if bad_value {
        "31.04.2024"
    } else {
        "29.02.2024"
    };
    let dates = ["15.01.2024", second, ""];
    for (date, name) in dates.iter().zip(["one", "two", "three"]) {
        v.push(b' ');
        push_text(&mut v, date, 10);
        push_text(&mut v, name, 5);
    }
    v
}

/// dBASE III file for the MiniJinja normalization example:
/// ID C(3), EDUCAT C(20), SENT C(20), SRC C(20).
pub fn normalize_dbf() -> Vec<u8> {
    let fields: [(&str, u8, u8, u8); 4] = [
        ("ID", b'C', 3, 0),
        ("EDUCAT", b'C', 20, 0),
        ("SENT", b'C', 20, 0),
        ("SRC", b'C', 20, 0),
    ];
    let record_len: u16 = 1 + 3 + 20 + 20 + 20;
    let header_len: u16 = 32 + 32 * fields.len() as u16 + 1;

    let mut v = Vec::new();
    v.push(0x03);
    v.extend_from_slice(&[124, 1, 1]);
    v.extend_from_slice(&3u32.to_le_bytes());
    v.extend_from_slice(&header_len.to_le_bytes());
    v.extend_from_slice(&record_len.to_le_bytes());
    v.resize(32, 0);
    for (name, ty, len, dec) in fields {
        push_field(&mut v, name, ty, len, dec);
    }
    v.push(0x0D);

    let rows = [
        ("1", "1 High", "2 Moscow", "3 Internet"),
        ("2", "2 Middle", "2 Moscow", "1 Paper"),
        ("3", "", "2 Moscow", "1 Paper"),
    ];
    for (id, educat, sent, src) in rows {
        v.push(b' ');
        push_text(&mut v, id, 3);
        push_text(&mut v, educat, 20);
        push_text(&mut v, sent, 20);
        push_text(&mut v, src, 20);
    }
    v
}

/// FoxPro 0x31 file with 263-byte DBC block: ID C(5), NOTE M(4).
pub fn foxpro_dbf() -> Vec<u8> {
    let header_len: u16 = 32 + 32 * 2 + 1 + 263;
    let record_len: u16 = 1 + 5 + 4;

    let mut v = Vec::new();
    v.push(0x31);
    v.extend_from_slice(&[124, 1, 1]);
    v.extend_from_slice(&2u32.to_le_bytes());
    v.extend_from_slice(&header_len.to_le_bytes());
    v.extend_from_slice(&record_len.to_le_bytes());
    v.resize(32, 0);
    push_field(&mut v, "ID", b'C', 5, 0);
    push_field(&mut v, "NOTE", b'M', 4, 0);
    v.push(0x0D);
    v.extend_from_slice(&[0u8; 263]); // DBC block

    for (id, block) in [("1", 8i32), ("2", 9i32)] {
        v.push(b' ');
        push_text(&mut v, id, 5);
        v.extend_from_slice(&block.to_le_bytes());
    }

    assert_eq!(v.len() as u16, header_len + 2 * record_len);
    v
}

/// FoxPro FPT with 64-byte blocks; memo texts in blocks 8 and 9.
pub fn foxpro_fpt() -> Vec<u8> {
    let block_size: u16 = 64;
    let mut v = vec![0u8; 512 + 10 * block_size as usize];
    v[0..4].copy_from_slice(&10u32.to_be_bytes()); // next block
    v[6..8].copy_from_slice(&block_size.to_be_bytes());

    for (block, text) in [(8usize, "John's note"), (9, "Jane's note")] {
        let off = block * block_size as usize;
        v[off..off + 4].copy_from_slice(&1u32.to_be_bytes()); // text type
        v[off + 4..off + 8].copy_from_slice(&(text.len() as u32).to_be_bytes());
        v[off + 8..off + 8 + text.len()].copy_from_slice(text.as_bytes());
    }
    v
}

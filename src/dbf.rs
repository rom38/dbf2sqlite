//! DBF file parsing

use anyhow::{Context, Result, bail};
use byteorder::{LittleEndian, ReadBytesExt};
use chrono::NaiveDate;
use encoding_rs::{Encoding, WINDOWS_1252};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};

/// Size of one field descriptor in the header.
const FIELD_DESCRIPTOR_SIZE: usize = 32;
/// Byte that terminates the field descriptor array.
const FIELD_TERMINATOR: u8 = 0x0D;
/// FoxPro backlink (DBC) block that follows the terminator.
const FOXPRO_DBC_SIZE: usize = 263;

/// DBF file signature types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DbfVersion {
    DBaseIII = 0x03,
    DBaseIIIPlus = 0x83,
    DBaseIV = 0x04,
    DBaseIVWithMemo = 0x84,
    DBaseV = 0x05,
    DBaseVWithMemo = 0x85,
    FoxPro = 0x30,
    FoxProWithMemo = 0x31,
    FoxPro2WithMemo = 0x32,
    VisualFoxPro = 0x33,
    VisualFoxProWithMemo = 0x43,
    VisualFoxProAutoIncrement = 0x63,
    VisualFoxProWithMemo2 = 0x8b,
    VisualFoxProWithMemo3 = 0xcb,
    VisualFoxProWithMemo4 = 0xfb,
    Unknown(u8),
}

impl From<u8> for DbfVersion {
    fn from(byte: u8) -> Self {
        match byte {
            0x03 => DbfVersion::DBaseIII,
            0x83 => DbfVersion::DBaseIIIPlus,
            0x04 => DbfVersion::DBaseIV,
            0x84 => DbfVersion::DBaseIVWithMemo,
            0x05 => DbfVersion::DBaseV,
            0x85 => DbfVersion::DBaseVWithMemo,
            0x30 => DbfVersion::FoxPro,
            0x31 => DbfVersion::FoxProWithMemo,
            0x32 => DbfVersion::FoxPro2WithMemo,
            0x33 => DbfVersion::VisualFoxPro,
            0x43 => DbfVersion::VisualFoxProWithMemo,
            0x63 => DbfVersion::VisualFoxProAutoIncrement,
            0x8b => DbfVersion::VisualFoxProWithMemo2,
            0xcb => DbfVersion::VisualFoxProWithMemo3,
            0xfb => DbfVersion::VisualFoxProWithMemo4,
            b => DbfVersion::Unknown(b),
        }
    }
}

impl DbfVersion {
    pub fn has_memo(&self) -> bool {
        matches!(
            self,
            DbfVersion::DBaseIIIPlus
                | DbfVersion::DBaseIVWithMemo
                | DbfVersion::DBaseVWithMemo
                | DbfVersion::FoxProWithMemo
                | DbfVersion::FoxPro2WithMemo
                | DbfVersion::VisualFoxProWithMemo
                | DbfVersion::VisualFoxProWithMemo2
                | DbfVersion::VisualFoxProWithMemo3
                | DbfVersion::VisualFoxProWithMemo4
        )
    }
}

/// DBF header structure (32 bytes)
#[derive(Debug, Clone)]
pub struct DbfHeader {
    pub version: DbfVersion,
    pub year: u8,
    pub month: u8,
    pub day: u8,
    pub record_count: u32,
    pub header_length: u16,
    pub record_length: u16,
    pub reserved1: [u8; 2],
    pub incomplete_transaction: u8,
    pub encryption_flag: u8,
    pub free_record_thread: [u8; 4],
    pub reserved2: [u8; 8],
    pub mdx_flag: u8,
    pub language_driver: u8,
    pub reserved3: [u8; 2],
}

impl DbfHeader {
    pub fn read<R: Read>(reader: &mut R) -> Result<Self> {
        let signature = reader.read_u8()?;
        let version = DbfVersion::from(signature);

        let year = reader.read_u8()?;
        let month = reader.read_u8()?;
        let day = reader.read_u8()?;
        let record_count = reader.read_u32::<LittleEndian>()?;
        let header_length = reader.read_u16::<LittleEndian>()?;
        let record_length = reader.read_u16::<LittleEndian>()?;

        let mut reserved1 = [0u8; 2];
        reader.read_exact(&mut reserved1)?;
        let incomplete_transaction = reader.read_u8()?;
        let encryption_flag = reader.read_u8()?;

        let mut free_record_thread = [0u8; 4];
        reader.read_exact(&mut free_record_thread)?;

        let mut reserved2 = [0u8; 8];
        reader.read_exact(&mut reserved2)?;

        let mdx_flag = reader.read_u8()?;
        let language_driver = reader.read_u8()?;

        let mut reserved3 = [0u8; 2];
        reader.read_exact(&mut reserved3)?;

        Ok(DbfHeader {
            version,
            year,
            month,
            day,
            record_count,
            header_length,
            record_length,
            reserved1,
            incomplete_transaction,
            encryption_flag,
            free_record_thread,
            reserved2,
            mdx_flag,
            language_driver,
            reserved3,
        })
    }

    pub fn date(&self) -> Option<NaiveDate> {
        if self.year == 0 || self.month == 0 || self.day == 0 {
            None
        } else {
            NaiveDate::from_ymd_opt(1900 + self.year as i32, self.month as u32, self.day as u32)
        }
    }
}

/// DBF field types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbfType {
    Character,
    Numeric,
    Float,
    Date,
    DateTime,
    Double,
    Integer,
    Logical,
    Memo,
    General,
    Picture,
    Currency,
    VarChar,
    VarBinary,
    Blob,
    Unknown(char),
}

impl From<char> for DbfType {
    fn from(c: char) -> Self {
        match c {
            'C' => DbfType::Character,
            'N' => DbfType::Numeric,
            'F' => DbfType::Float,
            'D' => DbfType::Date,
            'T' => DbfType::DateTime,
            'B' => DbfType::Double,
            'I' => DbfType::Integer,
            'L' => DbfType::Logical,
            'M' => DbfType::Memo,
            'G' => DbfType::General,
            'P' => DbfType::Picture,
            'Y' => DbfType::Currency,
            'V' => DbfType::VarChar,
            'W' => DbfType::VarBinary,
            '@' => DbfType::Blob,
            c => DbfType::Unknown(c),
        }
    }
}

impl DbfType {
    pub fn to_sqlite_type(&self) -> &'static str {
        match self {
            DbfType::Character | DbfType::VarChar => "TEXT",
            DbfType::Numeric | DbfType::Float => "REAL",
            DbfType::Date => "DATE",
            DbfType::DateTime => "DATETIME",
            DbfType::Double => "REAL",
            DbfType::Integer => "INTEGER",
            DbfType::Logical => "INTEGER", // 0/1 for boolean
            DbfType::Memo => "TEXT",
            DbfType::General => "BLOB",
            DbfType::Picture => "BLOB",
            DbfType::Currency => "REAL",
            DbfType::VarBinary | DbfType::Blob => "BLOB",
            DbfType::Unknown(_) => "TEXT",
        }
    }
}

/// DBF field descriptor (32 bytes)
#[derive(Debug, Clone)]
pub struct DbfField {
    pub name: String,
    pub field_type: DbfType,
    pub data_address: u32, // For memo fields
    pub length: u8,
    pub decimal_count: u8,
    pub reserved1: u16,
    pub work_area_id: u8,
    pub reserved2: [u8; 2],
    pub set_fields: u8,
    pub reserved3: [u8; 7],
    pub index_field_flag: u8,
}

impl DbfField {
    pub fn read<R: Read>(reader: &mut R) -> Result<Self> {
        let mut name_bytes = [0u8; 11];
        reader.read_exact(&mut name_bytes)?;
        let name_end = name_bytes.iter().position(|&b| b == 0).unwrap_or(11);
        let name = String::from_utf8_lossy(&name_bytes[..name_end]).to_string();

        let field_type_char = reader.read_u8()? as char;
        let field_type = DbfType::from(field_type_char);

        let data_address = reader.read_u32::<LittleEndian>()?;
        let length = reader.read_u8()?;
        let decimal_count = reader.read_u8()?;
        let reserved1 = reader.read_u16::<LittleEndian>()?;
        let work_area_id = reader.read_u8()?;

        let mut reserved2 = [0u8; 2];
        reader.read_exact(&mut reserved2)?;

        let set_fields = reader.read_u8()?;

        let mut reserved3 = [0u8; 7];
        reader.read_exact(&mut reserved3)?;

        let index_field_flag = reader.read_u8()?;

        Ok(DbfField {
            name,
            field_type,
            data_address,
            length,
            decimal_count,
            reserved1,
            work_area_id,
            reserved2,
            set_fields,
            reserved3,
            index_field_flag,
        })
    }
}

/// Bytes to skip after the field terminator before the first record.
fn dbc_skip_bytes(version: DbfVersion) -> usize {
    match version {
        DbfVersion::FoxPro | DbfVersion::FoxProWithMemo | DbfVersion::FoxPro2WithMemo => {
            FOXPRO_DBC_SIZE
        }
        _ => 0,
    }
}

/// Header and field descriptors read from a DBF file.
struct ParsedHeader {
    header: DbfHeader,
    fields: Vec<DbfField>,
    /// FoxPro DBC block size that still needs to be skipped before records.
    dbc_skip: usize,
}

/// Reads the fixed header, field descriptors and terminator, validating that
/// the declared sizes are consistent. The reader is left just after the
/// terminator (before the optional DBC block).
fn read_header_and_fields<R: Read>(reader: &mut R) -> Result<ParsedHeader> {
    let header = DbfHeader::read(reader)?;
    let dbc_skip = dbc_skip_bytes(header.version);

    // fixed header (32) + DBC block + terminator
    let fixed_size = 32 + dbc_skip + 1;
    let header_data_size = (header.header_length as usize)
        .checked_sub(fixed_size)
        .with_context(|| {
            format!(
                "header length {} is smaller than the mandatory {fixed_size} bytes",
                header.header_length
            )
        })?;

    if header_data_size % FIELD_DESCRIPTOR_SIZE != 0 {
        bail!(
            "field descriptor area of {header_data_size} bytes is not a multiple of {FIELD_DESCRIPTOR_SIZE}"
        );
    }

    let field_count = header_data_size / FIELD_DESCRIPTOR_SIZE;
    let mut fields = Vec::with_capacity(field_count);
    for _ in 0..field_count {
        fields.push(DbfField::read(reader)?);
    }

    let terminator = reader.read_u8()?;
    if terminator != FIELD_TERMINATOR {
        bail!(
            "invalid field terminator: expected 0x{FIELD_TERMINATOR:02X}, got 0x{terminator:02X}"
        );
    }

    let expected_record_len = 1 + fields.iter().map(|f| f.length as usize).sum::<usize>();
    if expected_record_len > header.record_length as usize {
        bail!(
            "field lengths sum to {expected_record_len} bytes but record length is {}",
            header.record_length
        );
    }

    Ok(ParsedHeader {
        header,
        fields,
        dbc_skip,
    })
}

/// DBF record iterator
pub struct DbfRecordIter<R: Read + Seek> {
    reader: R,
    header: DbfHeader,
    fields: Vec<DbfField>,
    record_size: usize,
    current_record: u32,
    encoding: &'static Encoding,
}

impl<R: Read + Seek> DbfRecordIter<R> {
    pub fn new(mut reader: R, encoding: Option<&'static Encoding>) -> Result<Self> {
        let ParsedHeader {
            header,
            fields,
            dbc_skip,
        } = read_header_and_fields(&mut reader)?;

        if dbc_skip > 0 {
            reader.seek(SeekFrom::Current(dbc_skip as i64))?;
        }

        let pos = reader.stream_position()?;
        if pos != u64::from(header.header_length) {
            bail!(
                "unexpected position after header: {pos} != {}",
                header.header_length
            );
        }

        let record_size = header.record_length as usize;
        let enc = encoding.unwrap_or(WINDOWS_1252);

        Ok(DbfRecordIter {
            reader,
            header,
            fields,
            record_size,
            current_record: 0,
            encoding: enc,
        })
    }

    pub fn fields(&self) -> &[DbfField] {
        &self.fields
    }

    pub fn header(&self) -> &DbfHeader {
        &self.header
    }

    pub fn record_count(&self) -> u32 {
        self.header.record_count
    }

    fn decode_field(&self, field: &DbfField, data: &[u8]) -> Result<Option<String>> {
        if data.is_empty() || data.iter().all(|&b| b == 0x20 || b == 0) {
            return Ok(None);
        }

        match field.field_type {
            DbfType::Character | DbfType::VarChar => {
                let (cow, _, _) = self.encoding.decode(data);
                let s = cow.trim_end_matches([' ', '\0']);
                Ok(Some(s.to_string()))
            }
            DbfType::Numeric | DbfType::Float => {
                let (cow, _, _) = self.encoding.decode(data);
                let s = cow.trim_start_matches(' ');
                if s.is_empty() || s.chars().all(|c| c == ' ') {
                    Ok(None)
                } else {
                    Ok(Some(s.to_string()))
                }
            }
            DbfType::Date => {
                let (cow, _, _) = self.encoding.decode(data);
                let s = cow.trim();
                if s.is_empty() || s == "00000000" || s.chars().all(|c| c == ' ') {
                    Ok(None)
                } else if s.len() >= 8 {
                    let year = s[0..4].parse::<i32>()?;
                    let month = s[4..6].parse::<u32>()?;
                    let day = s[6..8].parse::<u32>()?;
                    if let Some(date) = NaiveDate::from_ymd_opt(year, month, day) {
                        Ok(Some(date.format("%Y-%m-%d").to_string()))
                    } else {
                        Ok(None)
                    }
                } else {
                    Ok(None)
                }
            }
            DbfType::DateTime => {
                // Julian days + milliseconds
                if data.len() >= 8 {
                    let juliandays = i32::from_le_bytes([data[0], data[1], data[2], data[3]]);
                    let millis = i32::from_le_bytes([data[4], data[5], data[6], data[7]]);
                    let seconds = (millis + 500) / 1000; // Round to nearest second
                    if juliandays == 0 && seconds == 0 {
                        Ok(None)
                    } else {
                        // Julian day number of 0001-01-01 is 1721426,
                        // chrono counts days from CE starting at 1.
                        let days_from_ce = juliandays - 1721425;
                        if let Some(date) = NaiveDate::from_num_days_from_ce_opt(days_from_ce) {
                            let hours = seconds / 3600;
                            let minutes = (seconds % 3600) / 60;
                            let secs = seconds % 60;
                            let dt = date.and_hms_opt(hours as u32, minutes as u32, secs as u32);
                            Ok(dt.map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string()))
                        } else {
                            Ok(None)
                        }
                    }
                } else {
                    Ok(None)
                }
            }
            DbfType::Double => {
                if data.len() >= 8 {
                    let bytes: [u8; 8] = data[..8].try_into().unwrap();
                    let val = f64::from_le_bytes(bytes);
                    Ok(Some(val.to_string()))
                } else {
                    Ok(None)
                }
            }
            DbfType::Integer => {
                if data.len() >= 4 {
                    let bytes: [u8; 4] = data[..4].try_into().unwrap();
                    let val = i32::from_le_bytes(bytes);
                    Ok(Some(val.to_string()))
                } else {
                    Ok(None)
                }
            }
            DbfType::Logical => {
                let val = match data[0] as char {
                    'Y' | 'y' | 'T' | 't' => "1",
                    'N' | 'n' | 'F' | 'f' => "0",
                    _ => "0",
                };
                Ok(Some(val.to_string()))
            }
            DbfType::Currency => {
                if data.len() >= 8 {
                    let bytes: [u8; 8] = data[..8].try_into().unwrap();
                    let val = i64::from_le_bytes(bytes) as f64 / 10000.0;
                    Ok(Some(val.to_string()))
                } else {
                    Ok(None)
                }
            }
            DbfType::Memo => {
                // Memo fields store block number - return raw bytes for parsing
                if data.len() == 4 {
                    // Packed 4-byte integer (little-endian)
                    let block_num = i32::from_le_bytes([data[0], data[1], data[2], data[3]]);
                    Ok(Some(block_num.to_string()))
                } else {
                    // Numeric memo style (ASCII digits)
                    let (cow, _, _) = self.encoding.decode(data);
                    let s = cow.trim_start_matches(' ');
                    if s.is_empty() || s.chars().all(|c| c == ' ') {
                        Ok(None)
                    } else {
                        Ok(Some(s.to_string()))
                    }
                }
            }
            DbfType::General | DbfType::Picture | DbfType::Blob | DbfType::VarBinary => {
                // Binary data - store as hex or base64
                let hex = hex::encode(data);
                Ok(Some(hex))
            }
            DbfType::Unknown(_) => {
                let (cow, _, _) = self.encoding.decode(data);
                Ok(Some(cow.trim_end_matches([' ', '\0']).to_string()))
            }
        }
    }
}

impl<R: Read + Seek> Iterator for DbfRecordIter<R> {
    type Item = Result<Vec<Option<String>>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.current_record >= self.header.record_count {
            return None;
        }

        let mut record_data = vec![0u8; self.record_size];
        match self.reader.read_exact(&mut record_data) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return None,
            Err(e) => return Some(Err(e.into())),
        }

        self.current_record += 1;

        // Check deletion flag
        if record_data[0] == b'*' {
            return self.next(); // Skip deleted records
        }

        let mut results = Vec::with_capacity(self.fields.len());
        let mut offset = 1; // Skip deletion flag

        for field in &self.fields {
            let field_data = &record_data[offset..offset + field.length as usize];
            offset += field.length as usize;

            match self.decode_field(field, field_data) {
                Ok(val) => results.push(val),
                Err(e) => return Some(Err(e)),
            }
        }

        Some(Ok(results))
    }
}

/// Main DBF reader
pub struct DbfReader {
    pub header: DbfHeader,
    pub fields: Vec<DbfField>,
}

impl DbfReader {
    /// Reads the DBF header and field descriptors.
    pub fn open(path: &str) -> Result<Self> {
        let file = File::open(path)?;
        let mut reader = BufReader::new(file);
        let ParsedHeader { header, fields, .. } = read_header_and_fields(&mut reader)?;
        Ok(DbfReader { header, fields })
    }

    /// Iterates over the records, decoding them with `encoding`.
    pub fn records(
        &self,
        path: &str,
        encoding: Option<&'static Encoding>,
    ) -> Result<DbfRecordIter<BufReader<File>>> {
        let file = File::open(path)?;
        let reader = BufReader::new(file);
        DbfRecordIter::new(reader, encoding)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Builds an in-memory dBASE III (0x03) file.
    /// `fields` = (name, type char, length, decimals),
    /// `records` = full record bytes (deletion flag first).
    fn build_dbf(fields: &[(&str, char, u8, u8)], records: &[Vec<u8>]) -> Vec<u8> {
        let record_len: usize = 1 + fields.iter().map(|f| f.2 as usize).sum::<usize>();
        let header_len: usize = 32 + 32 * fields.len() + 1;
        let mut v = Vec::new();
        v.push(0x03);
        v.extend_from_slice(&[124, 1, 1]); // 2024-01-01
        v.extend_from_slice(&(records.len() as u32).to_le_bytes());
        v.extend_from_slice(&(header_len as u16).to_le_bytes());
        v.extend_from_slice(&(record_len as u16).to_le_bytes());
        v.resize(32, 0);
        for (name, ty, len, dec) in fields {
            let mut name_bytes = [0u8; 11];
            name_bytes[..name.len()].copy_from_slice(name.as_bytes());
            v.extend_from_slice(&name_bytes);
            v.push(*ty as u8);
            v.extend_from_slice(&[0u8; 4]);
            v.push(*len);
            v.push(*dec);
            let target = v.len() + 14;
            v.resize(target, 0);
        }
        v.push(0x0D);
        for r in records {
            assert_eq!(r.len(), record_len);
            v.extend_from_slice(r);
        }
        v
    }

    /// Decodes a single field of the given type through the full iterator.
    fn parse_field(field_type: char, length: u8, decimals: u8, payload: &[u8]) -> Option<String> {
        assert_eq!(payload.len(), length as usize);
        let mut record = vec![b' '];
        record.extend_from_slice(payload);
        let dbf = build_dbf(&[("F", field_type, length, decimals)], &[record]);
        let mut iter = DbfRecordIter::new(Cursor::new(dbf), None).unwrap();
        iter.next().unwrap().unwrap().remove(0)
    }

    #[test]
    fn version_mapping() {
        assert_eq!(DbfVersion::from(0x03), DbfVersion::DBaseIII);
        assert_eq!(DbfVersion::from(0x83), DbfVersion::DBaseIIIPlus);
        assert_eq!(DbfVersion::from(0x31), DbfVersion::FoxProWithMemo);
        assert_eq!(DbfVersion::from(0xfb), DbfVersion::VisualFoxProWithMemo4);
        assert!(matches!(DbfVersion::from(0x99), DbfVersion::Unknown(0x99)));
    }

    #[test]
    fn memo_support_flags() {
        assert!(!DbfVersion::DBaseIII.has_memo());
        assert!(DbfVersion::DBaseIIIPlus.has_memo());
        assert!(!DbfVersion::FoxPro.has_memo());
        assert!(DbfVersion::FoxProWithMemo.has_memo());
        assert!(DbfVersion::VisualFoxProWithMemo4.has_memo());
    }

    #[test]
    fn header_fields_and_date() {
        let dbf = build_dbf(&[("F", 'C', 1, 0)], &[vec![b' ', b'X']]);
        let iter = DbfRecordIter::new(Cursor::new(dbf), None).unwrap();
        assert_eq!(iter.record_count(), 1);
        assert_eq!(iter.header().date(), NaiveDate::from_ymd_opt(2024, 1, 1));
        assert_eq!(iter.fields()[0].name, "F");
        assert_eq!(iter.fields()[0].field_type, DbfType::Character);
        assert_eq!(iter.fields()[0].length, 1);
    }

    #[test]
    fn sqlite_type_mapping() {
        for (t, s) in [
            (DbfType::Character, "TEXT"),
            (DbfType::VarChar, "TEXT"),
            (DbfType::Numeric, "REAL"),
            (DbfType::Float, "REAL"),
            (DbfType::Double, "REAL"),
            (DbfType::Currency, "REAL"),
            (DbfType::Date, "DATE"),
            (DbfType::DateTime, "DATETIME"),
            (DbfType::Integer, "INTEGER"),
            (DbfType::Logical, "INTEGER"),
            (DbfType::Memo, "TEXT"),
            (DbfType::General, "BLOB"),
            (DbfType::Picture, "BLOB"),
            (DbfType::Blob, "BLOB"),
            (DbfType::VarBinary, "BLOB"),
            (DbfType::Unknown('Z'), "TEXT"),
        ] {
            assert_eq!(t.to_sqlite_type(), s);
        }
    }

    #[test]
    fn decode_character_trims_padding() {
        assert_eq!(parse_field('C', 6, 0, b"hi  \0\0").as_deref(), Some("hi"));
        assert_eq!(parse_field('C', 4, 0, b"    "), None);
    }

    #[test]
    fn decode_numeric() {
        assert_eq!(parse_field('N', 6, 2, b"  12.5").as_deref(), Some("12.5"));
        assert_eq!(parse_field('N', 4, 0, b"    "), None);
    }

    #[test]
    fn decode_date() {
        assert_eq!(
            parse_field('D', 8, 0, b"20240115").as_deref(),
            Some("2024-01-15")
        );
        assert_eq!(parse_field('D', 8, 0, b"00000000"), None);
        assert_eq!(parse_field('D', 8, 0, b"        "), None);
        assert_eq!(parse_field('D', 8, 0, b"20241301"), None); // invalid month
    }

    #[test]
    fn decode_logical() {
        assert_eq!(parse_field('L', 1, 0, b"Y").as_deref(), Some("1"));
        assert_eq!(parse_field('L', 1, 0, b"T").as_deref(), Some("1"));
        assert_eq!(parse_field('L', 1, 0, b"y").as_deref(), Some("1"));
        assert_eq!(parse_field('L', 1, 0, b"N").as_deref(), Some("0"));
        assert_eq!(parse_field('L', 1, 0, b"F").as_deref(), Some("0"));
        assert_eq!(parse_field('L', 1, 0, b"?").as_deref(), Some("0"));
        assert_eq!(parse_field('L', 1, 0, b" "), None); // all-space -> NULL
    }

    #[test]
    fn decode_integer_double_currency() {
        assert_eq!(
            parse_field('I', 4, 0, &(-42i32).to_le_bytes()).as_deref(),
            Some("-42")
        );
        assert_eq!(
            parse_field('B', 8, 0, &3.5f64.to_le_bytes()).as_deref(),
            Some("3.5")
        );
        assert_eq!(
            parse_field('Y', 8, 0, &123456i64.to_le_bytes()).as_deref(),
            Some("12.3456")
        );
    }

    #[test]
    fn decode_datetime_julian() {
        // JDN 2440588 = 1970-01-01
        let mut p = Vec::new();
        p.extend_from_slice(&2440588i32.to_le_bytes());
        p.extend_from_slice(&0i32.to_le_bytes());
        assert_eq!(
            parse_field('T', 8, 0, &p).as_deref(),
            Some("1970-01-01 00:00:00")
        );

        let mut p = Vec::new();
        p.extend_from_slice(&2440588i32.to_le_bytes());
        p.extend_from_slice(&3723000i32.to_le_bytes()); // 01:02:03
        assert_eq!(
            parse_field('T', 8, 0, &p).as_deref(),
            Some("1970-01-01 01:02:03")
        );

        assert_eq!(parse_field('T', 8, 0, &[0u8; 8]), None);
    }

    #[test]
    fn decode_memo_block_refs() {
        // 4-byte field -> packed little-endian block number
        assert_eq!(
            parse_field('M', 4, 0, &8i32.to_le_bytes()).as_deref(),
            Some("8")
        );
        // 10-byte field -> ASCII numeric
        assert_eq!(
            parse_field('M', 10, 0, b"        12").as_deref(),
            Some("12")
        );
    }

    #[test]
    fn decode_binary_hex() {
        assert_eq!(
            parse_field('@', 2, 0, &[0xDE, 0xAD]).as_deref(),
            Some("dead")
        );
        assert_eq!(
            parse_field('W', 3, 0, &[0x01, 0x02, 0x03]).as_deref(),
            Some("010203")
        );
    }

    #[test]
    fn decode_unknown_type_as_text() {
        assert_eq!(parse_field('Z', 3, 0, b"abc").as_deref(), Some("abc"));
    }

    #[test]
    fn deleted_records_are_skipped() {
        let dbf = build_dbf(
            &[("F", 'C', 2, 0)],
            &[
                vec![b' ', b'O', b'K'],
                vec![b'*', b'N', b'O'],
                vec![b' ', b'H', b'I'],
            ],
        );
        let recs: Vec<Vec<Option<String>>> = DbfRecordIter::new(Cursor::new(dbf), None)
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0][0].as_deref(), Some("OK"));
        assert_eq!(recs[1][0].as_deref(), Some("HI"));
    }

    #[test]
    fn foxpro_dbc_header_is_skipped() {
        // 0x31: header + 1 field + terminator + 263-byte DBC + 1 record
        let mut v = Vec::new();
        v.push(0x31);
        v.extend_from_slice(&[124, 1, 1]);
        v.extend_from_slice(&1u32.to_le_bytes());
        let header_len: u16 = 32 + 32 + 1 + 263;
        v.extend_from_slice(&header_len.to_le_bytes());
        v.extend_from_slice(&3u16.to_le_bytes()); // record len = 1 + 2
        v.resize(32, 0);
        let mut name = [0u8; 11];
        name[0] = b'F';
        v.extend_from_slice(&name);
        v.push(b'C');
        v.extend_from_slice(&[0u8; 4]);
        v.push(2);
        v.push(0);
        let target = v.len() + 14;
        v.resize(target, 0);
        v.push(0x0D);
        v.extend_from_slice(&[0u8; 263]);
        v.extend_from_slice(b" OK");

        let mut iter = DbfRecordIter::new(Cursor::new(v), None).unwrap();
        assert!(matches!(iter.header().version, DbfVersion::FoxProWithMemo));
        let rec = iter.next().unwrap().unwrap();
        assert_eq!(rec[0].as_deref(), Some("OK"));
        assert!(iter.next().is_none());
    }
}

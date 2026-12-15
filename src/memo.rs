//! Memo file (FPT/CDX) parsing

use anyhow::{Result, bail};
use byteorder::{BigEndian, ByteOrder, LittleEndian};
use encoding_rs::{Encoding, WINDOWS_1252};
use memmap2::Mmap;
use std::fs::File;
use std::io::Read;

/// Memo file header (512 bytes)
#[derive(Debug, Clone)]
pub struct MemoHeader {
    pub next_block: u32,
    pub block_size: u16,
    pub is_dbase3: bool,
}

impl MemoHeader {
    pub fn read<R: Read>(reader: &mut R, is_dbase3: bool) -> Result<Self> {
        let mut next_block_bytes = [0u8; 4];
        reader.read_exact(&mut next_block_bytes)?;

        let next_block = if is_dbase3 {
            LittleEndian::read_u32(&next_block_bytes)
        } else {
            BigEndian::read_u32(&next_block_bytes)
        };

        let mut reserved = [0u8; 2];
        reader.read_exact(&mut reserved)?;

        let mut block_size_bytes = [0u8; 2];
        reader.read_exact(&mut block_size_bytes)?;
        let block_size = if is_dbase3 {
            LittleEndian::read_u16(&block_size_bytes)
        } else {
            BigEndian::read_u16(&block_size_bytes)
        };

        // Skip rest of header
        let mut _rest = [0u8; 504];
        reader.read_exact(&mut _rest)?;

        Ok(MemoHeader {
            next_block,
            block_size,
            is_dbase3,
        })
    }
}

/// Memo file reader
pub struct MemoReader {
    mmap: Mmap,
    header: MemoHeader,
    block_size: usize,
    encoding: &'static Encoding,
}

impl MemoReader {
    pub fn open(
        path: &str,
        dbf_version: crate::dbf::DbfVersion,
        encoding: Option<&'static Encoding>,
    ) -> Result<Self> {
        let file = File::open(path)?;

        #[cfg(unix)]
        let _file_size = {
            use std::os::unix::fs::MetadataExt;
            file.metadata()?.size() as usize
        };

        #[cfg(not(unix))]
        let _file_size = file.metadata()?.len() as usize;

        // SAFETY: the file is opened read-only and only read through the
        // mapping; the mapping lives as long as `MemoReader`.
        let mmap = unsafe { Mmap::map(&file)? };
        if mmap.len() < 512 {
            bail!("memo file too small");
        }

        let is_dbase3 = matches!(dbf_version, crate::dbf::DbfVersion::DBaseIIIPlus);
        let mut cursor = std::io::Cursor::new(&mmap[..512]);
        let header = MemoHeader::read(&mut cursor, is_dbase3)?;

        if !is_dbase3 && header.block_size == 0 {
            bail!("memo header declares a zero block size");
        }

        let block_size = if is_dbase3 {
            512
        } else {
            header.block_size as usize
        };
        let enc = encoding.unwrap_or(WINDOWS_1252);

        Ok(MemoReader {
            mmap,
            header,
            block_size,
            encoding: enc,
        })
    }

    pub fn read_memo(&self, block_number: u32) -> Result<Option<String>> {
        if block_number == 0 {
            return Ok(None);
        }

        let offset = self.block_size * block_number as usize;
        if offset >= self.mmap.len() {
            bail!(
                "memo block {block_number} at offset {offset} is past the end of the {}-byte memo file",
                self.mmap.len()
            );
        }

        let block_data = &self.mmap[offset..];

        if self.header.is_dbase3 {
            // dBase III memo format: terminated by 0x1A
            if let Some(end) = block_data.iter().position(|&b| b == 0x1A) {
                let data = &block_data[..end];
                let (cow, _, _) = self.encoding.decode(data);
                Ok(Some(cow.trim_end_matches([' ', '\0']).to_string()))
            } else {
                let (cow, _, _) = self.encoding.decode(block_data);
                Ok(Some(cow.trim_end_matches([' ', '\0']).to_string()))
            }
        } else {
            // FoxPro/Visual FoxPro memo format: 8-byte header (type + length), then data
            if block_data.len() < 8 {
                return Ok(None);
            }
            // Skip 4 bytes type, read 4 bytes length (big-endian for VFP)
            let data_len = BigEndian::read_u32(&block_data[4..8]) as usize;
            let data_start = 8;
            let data_end = (data_start + data_len).min(block_data.len());
            let data = &block_data[data_start..data_end];
            let (cow, _, _) = self.encoding.decode(data);
            Ok(Some(cow.trim_end_matches([' ', '\0']).to_string()))
        }
    }

    pub fn read_memo_packed(&self, block_number: i32) -> Result<Option<String>> {
        if block_number <= 0 {
            return Ok(None);
        }
        self.read_memo(block_number as u32)
    }

    pub fn read_memo_numeric(&self, block_number: u32) -> Result<Option<String>> {
        self.read_memo(block_number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn vfp_header_is_big_endian() {
        let mut h = [0u8; 512];
        h[0..4].copy_from_slice(&10u32.to_be_bytes());
        h[6..8].copy_from_slice(&64u16.to_be_bytes());
        let mut c = Cursor::new(&h[..]);
        let hdr = MemoHeader::read(&mut c, false).unwrap();
        assert_eq!(hdr.next_block, 10);
        assert_eq!(hdr.block_size, 64);
        assert!(!hdr.is_dbase3);
    }

    #[test]
    fn dbase3_header_is_little_endian() {
        let mut h = [0u8; 512];
        h[0..4].copy_from_slice(&6u32.to_le_bytes());
        h[6..8].copy_from_slice(&512u16.to_le_bytes());
        let mut c = Cursor::new(&h[..]);
        let hdr = MemoHeader::read(&mut c, true).unwrap();
        assert_eq!(hdr.next_block, 6);
        assert_eq!(hdr.block_size, 512);
        assert!(hdr.is_dbase3);
    }
}

# dbf.rs - DBF File Parsing Module Documentation

## Overview

This module provides complete DBF (dBase/FoxPro/Visual FoxPro) file parsing functionality. It handles reading headers, field descriptors, and iterating through records with proper encoding conversion.

---

## Architecture

### ASCII Diagram

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                           ARCHITECTURE                                       │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                              │
│  ┌──────────────────┐      ┌──────────────────┐      ┌──────────────────┐  │
│  │   Public API     │      │ Core Structures  │      │ Parsing Logic    │  │
│  ├──────────────────┤      ├──────────────────┤      ├──────────────────┤  │
│  │                  │      │                  │      │                  │  │
│  │  DbfReader::open │─────▶│     DbfHeader    │◀─────│  Header Parsing  │  │
│  │  DbfRecordIter   │─────▶│     DbfField     │◀─────│  Field Parsing   │  │
│  │  Iterator::next  │─────▶│     DbfType      │◀─────│  Record Iteration│  │
│  │                  │─────▶│   DbfVersion     │◀─────│  Field Decoding  │  │
│  │                  │      │                  │      │                  │  │
│  └──────────────────┘      └──────────────────┘      └──────────────────┘  │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## Data Structures

### DbfVersion Enum

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                            DbfVersion Enum                                   │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                              │
│  ┌─────────────────────────────────────────────────────────────────────┐   │
│  │ DbfVersion                                                          │   │
│  ├─────────────────────────────────────────────────────────────────────┤   │
│  │ + DBaseIII                   = 0x03    (dBase III, no memo)         │   │
│  │ + DBaseIIIPlus               = 0x83    (dBase III+, .dbt memo)      │   │
│  │ + DBaseIV                    = 0x04    (dBase IV, no memo)          │   │
│  │ + DBaseIVWithMemo            = 0x84    (dBase IV, .dbt memo)        │   │
│  │ + DBaseV                     = 0x05    (dBase V, no memo)           │   │
│  │ + DBaseVWithMemo             = 0x85    (dBase V, .dbt memo)         │   │
│  │ + FoxPro                     = 0x30    (FoxPro, no memo)            │   │
│  │ + FoxProWithMemo             = 0x31    (FoxPro, .fpt memo)          │   │
│  │ + FoxPro2WithMemo            = 0x32    (FoxPro 2, .fpt memo)        │   │
│  │ + VisualFoxPro               = 0x33    (Visual FoxPro, no memo)     │   │
│  │ + VisualFoxProWithMemo       = 0x43    (VFP, .fpt memo)             │   │
│  │ + VisualFoxProAutoIncrement  = 0x63    (VFP auto-inc, .fpt memo)    │   │
│  │ + VisualFoxProWithMemo2      = 0x8b    (VFP, .fpt memo)             │   │
│  │ + VisualFoxProWithMemo3      = 0xcb    (VFP, .fpt memo)             │   │
│  │ + VisualFoxProWithMemo4      = 0xfb    (VFP, .fpt memo)             │   │
│  │ + Unknown(u8)                                                      │   │
│  │                                                                       │   │
│  │ + has_memo() -> bool                                                 │   │
│  └─────────────────────────────────────────────────────────────────────┘   │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

### DbfHeader (32 bytes)

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                           DbfHeader (32 bytes)                               │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                              │
│  ┌─────────────────────────────────────────────────────────────────────┐   │
│  │ DbfHeader                                                           │   │
│  ├──────────────┬──────────┬──────────────────────────────────────────┤   │
│  │ Field        │ Type     │ Description                              │   │
│  ├──────────────┼──────────┼──────────────────────────────────────────┤   │
│  │ version      │ DbfVersion│ File format signature                   │   │
│  │ year         │ u8       │ Year since 1900 (e.g., 124 = 2024)       │   │
│  │ month        │ u8       │ Month (1-12)                             │   │
│  │ day          │ u8       │ Day (1-31)                               │   │
│  │ record_count │ u32 (LE) │ Total number of records                  │   │
│  │ header_length│ u16 (LE) │ Header size in bytes (incl. terminator)  │   │
│  │ record_length│ u16 (LE) │ Size of each record in bytes             │   │
│  │ reserved1    │ [u8; 2]  │ Reserved                                 │   │
│  │ incomplete   │ u8       │ Incomplete transaction flag              │   │
│  │ encryption   │ u8       │ Encryption flag                          │   │
│  │ free_thread  │ [u8; 4]  │ Free record thread (reserved)            │   │
│  │ reserved2    │ [u8; 8]  │ Reserved for multi-user dBase            │   │
│  │ mdx_flag     │ u8       │ MDX index flag                           │   │
│  │ lang_driver  │ u8       │ Language driver ID                       │   │
│  │ reserved3    │ [u8; 2]  │ Reserved                                 │   │
│  ├──────────────┼──────────┼──────────────────────────────────────────┤   │
│  │ date()       │          │ Returns Option<NaiveDate> (year+1900)    │   │
│  │ read()       │          │ Static: reads from Read+Seek             │   │
│  └──────────────┴──────────┴──────────────────────────────────────────┘   │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

### DbfField (32 bytes)

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                           DbfField (32 bytes)                                │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                              │
│  ┌─────────────────────────────────────────────────────────────────────┐   │
│  │ DbfField                                                            │   │
│  ├──────────────────┬──────────┬──────────────────────────────────────┤   │
│  │ Field            │ Type     │ Description                          │   │
│  ├──────────────────┼──────────┼──────────────────────────────────────┤   │
│  │ name             │ String   │ Field name (max 11 chars, null-term) │   │
│  │ field_type       │ DbfType  │ C, N, F, D, T, B, I, L, M, G, P, Y, │   │
│  │                  │          │ V, W, @, or Unknown                  │   │
│  │ data_address     │ u32 (LE) │ Memo block number (for M/G/P types)  │   │
│  │ length           │ u8       │ Field length in bytes (1-254)        │   │
│  │ decimal_count    │ u8       │ Decimal places (for N/F types)       │   │
│  │ reserved1        │ u16 (LE) │ Reserved (multi-user dBase)          │   │
│  │ work_area_id     │ u8       │ Work area ID                         │   │
│  │ reserved2        │ [u8; 2]  │ Reserved (multi-user dBase)          │   │
│  │ set_fields       │ u8       │ Set fields flag                      │   │
│  │ reserved3        │ [u8; 7]  │ Reserved                             │   │
│  │ index_field_flag │ u8       │ Index field flag                     │   │
│  ├──────────────────┼──────────┼──────────────────────────────────────┤   │
│  │ read()           │          │ Static: reads 32 bytes from Read     │   │
│  └──────────────────┴──────────┴──────────────────────────────────────┘   │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

### DbfType Enum

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                           DbfType Enum                                       │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                              │
│  ┌─────────────────────────────────────────────────────────────────────┐   │
│  │ DbfType (maps from 1-byte char in file)                            │   │
│  ├──────────────┬─────────────────┬──────────┬────────────────────────┤   │
│  │ Variant      │ File Char       │ Size     │ SQLite Type            │   │
│  ├──────────────┼─────────────────┼──────────┼────────────────────────┤   │
│  │ Character    │ 'C'             │ 1-254    │ TEXT                   │   │
│  │ Numeric      │ 'N'             │ 1-20     │ REAL                   │   │
│  │ Float        │ 'F'             │ 1-20     │ REAL                   │   │
│  │ Date         │ 'D'             │ 8        │ DATE (TEXT YYYY-MM-DD) │   │
│  │ DateTime     │ 'T'             │ 8        │ DATETIME (TEXT)        │   │
│  │ Double       │ 'B'             │ 8        │ REAL                   │   │
│  │ Integer      │ 'I'             │ 4        │ INTEGER                │   │
│  │ Logical      │ 'L'             │ 1        │ INTEGER (0/1)          │   │
│  │ Memo         │ 'M'             │ 4/10     │ TEXT (from FPT)        │   │
│  │ General      │ 'G'             │ 4/10     │ BLOB                   │   │
│  │ Picture      │ 'P'             │ 4/10     │ BLOB                   │   │
│  │ Currency     │ 'Y'             │ 8        │ REAL                   │   │
│  │ VarChar      │ 'V'             │ var      │ TEXT                   │   │
│  │ VarBinary    │ 'W'             │ var      │ BLOB                   │   │
│  │ Blob         │ '@'             │ 4/10     │ BLOB                   │   │
│  │ Unknown(c)   │ other           │ var      │ TEXT                   │   │
│  ├──────────────┼─────────────────┼──────────┼────────────────────────┤   │
│  │ to_sqlite_type() -> &str                                       │   │
│  └──────────────┴─────────────────┴──────────┴────────────────────────┘   │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

### Record Iterator

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                        DbfRecordIter<R: Read + Seek>                         │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                              │
│  ┌─────────────────────────────────────────────────────────────────────┐   │
│  │ DbfRecordIter                                                       │   │
│  ├──────────────────┬─────────────────┬──────────────────────────────┤   │
│  │ Field            │ Type            │ Description                  │   │
│  ├──────────────────┼─────────────────┼──────────────────────────────┤   │
│  │ reader           │ R               │ Input reader (file, buffer)  │   │
│  │ header           │ DbfHeader       │ Parsed header                │   │
│  │ fields           │ Vec<DbfField>   │ Field descriptors            │   │
│  │ record_size      │ usize           │ Record length in bytes       │   │
│  │ current_record   │ u32             │ Records processed so far     │   │
│  │ encoding         │ &Encoding       │ Character encoding (default  │   │
│  │                  │                 │ WINDOWS_1252)                │   │
│  ├──────────────────┼─────────────────┼──────────────────────────────┤   │
│  │ new(reader, enc) │ Result<Self>    │ Constructor, parses header   │   │
│  │ fields()         │ &[DbfField]     │ Get field descriptors        │   │
│  │ header()         │ &DbfHeader      │ Get header                   │   │
│  │ record_count()   │ u32             │ Total records from header    │   │
│  │ decode_field()   │ Result<Opt<String>>│ Decode single field       │   │
│  │ next()           │ Opt<Res<Vec<Opt<String>>>>│ Iterator impl     │   │
│  └──────────────────┴─────────────────┴──────────────────────────────┘   │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## File Parsing Flow

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                        FILE PARSING FLOW                                     │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                              │
│  [Open DBF File]                                                            │
│        │                                                                    │
│        ▼                                                                    │
│  [Read 32-byte Header]                                                      │
│        │                                                                    │
│        ▼                                                                    │
│  ┌─────────────────────────┐                                               │
│  │ Check Version           │                                               │
│  └───────────┬─────────────┘                                               │
│        │                                                                  │
│     ┌───┴───┐                                                             │
│     │       │                                                             │
│  FoxPro?  Other?                                                           │
│  (0x30/     (0x03,                                                         │
│   0x31/     0x83,                                                          │
│   0x32)     0x04,                                                          │
│             0x84,                                                          │
│             0x05,                                                          │
│             0x85,                                                          │
│             0x33,                                                          │
│             0x43,                                                          │
│             0x63,                                                          │
│             0x8b,                                                          │
│             0xcb,                                                          │
│             0xfb)                                                          │
│     │       │                                                             │
│     ▼       ▼                                                             │
│  [DBC Skip  [DBC Skip = 0]                                                │
│   = 263]                                                                  │
│     │       │                                                             │
│     └───────┼─────────────────────┐                                       │
│             ▼                     │                                       │
│  [Calculate Field Count]          │                                       │
│         (header_len - 32 -        │                                       │
│         skip_bytes - 1) / 32      │                                       │
│             │                     │                                       │
│             ▼                     │                                       │
│  [Read Field Descriptors]         │                                       │
│  (32 bytes each)                  │                                       │
│             │                     │                                       │
│             ▼                     │                                       │
│  [Read Terminator Byte]           │                                       │
│             │                     │                                       │
│             ▼                     │                                       │
│  ┌─────────────────────────┐     │                                       │
│  │ Terminator == 0x0D?     │     │                                       │
│  └───────────┬─────────────┘     │                                       │
│        │                        │                                       │
│     ┌───┴───┐                   │                                       │
│     │       │                   │                                       │
│    No      Yes                  │                                       │
│     │       │                   │                                       │
│     ▼       ▼                   │                                       │
│ [Error]  [Skip DBC?]            │                                       │
│          ┌───┴───┐              │                                       │
│          │       │              │                                       │
│         Yes      No             │                                       │
│          │       │              │                                       │
│          ▼       ▼              │                                       │
│   [Seek +263]  [Verify Pos]     │                                       │
│          │       │              │                                       │
│          └───────┼──────────────┘                                       │
│                  ▼                                                     │
│           Pos == header_len?                                          │
│              ┌────┴────┐                                               │
│              │         │                                               │
│             No        Yes                                              │
│              │         │                                               │
│              ▼         ▼                                               │
│         [Error]  [Create DbfRecordIter]                                │
│                          │                                             │
│                          ▼                                             │
│                   [Ready to Iterate]                                   │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## Record Iteration Flow

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                        RECORD ITERATION FLOW                                 │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                              │
│  [Iterator::next()]                                                         │
│        │                                                                    │
│        ▼                                                                    │
│  ┌──────────────────────────────┐                                          │
│  │ current_record >= count?     │                                          │
│  └──────────────┬───────────────┘                                          │
│        │                                                                   │
│     ┌───┴───┐                                                             │
│     │       │                                                             │
│    Yes      No                                                            │
│     │       │                                                             │
│     ▼       ▼                                                             │
│  [Return   [Read record_size bytes]                                       │
│   None]                                                                    │
│        │                                                                  │
│        ▼                                                                  │
│  ┌──────────────────────────────┐                                         │
│  │ Read Success?                │                                         │
│  └──────────────┬───────────────┘                                         │
│        │                                                                   │
│     ┌────┼────┐                                                           │
│     │    │    │                                                           │
│    EOF  Err   OK                                                          │
│     │    │    │                                                           │
│     ▼    ▼    ▼                                                           │
│  [None][Err][current_record++]                                           │
│                        │                                                   │
│                        ▼                                                   │
│               ┌──────────────────────────┐                                │
│               │ record_data[0] == '*'?   │                                │
│               └────────────┬─────────────┘                                │
│                           │                                                │
│                        ┌──┴──┐                                           │
│                        │     │                                           │
│                       Yes    No                                          │
│                        │     │                                           │
│                        ▼     ▼                                           │
│                   [Recurse [Parse Fields]                                │
│                    to next]     │                                        │
│                        │        ▼                                        │
│                        │  [For each field]                               │
│                        │      │                                          │
│                        │      ▼                                          │
│                        │  [Slice field_data]                             │
│                        │      │                                          │
│                        │      ▼                                          │
│                        │  [decode_field]                                 │
│                        │      │                                          │
│                        │      ▼                                          │
│                        │  ┌─────────────────────────┐                    │
│                        │  │ Match field_type        │                    │
│                        │  └───────────┬─────────────┘                    │
│                        │             │                                    │
│                        │     ┌───────┼───────┐                           │
│                        │     │       │       │                           │
│                        ▼     ▼       ▼       ▼                           │
│                   [Char/  [Num/   [Date]  [DateTime]  [Double]           │
│                    VarChar Float]                                    │   │
│                        │     │       │       │       │                   │
│                        │     ▼       ▼       ▼       ▼                   │
│                        │  [Decode  [Parse   [Parse    [Parse   [LE       │
│                        │   & Trim]  Number]  YYYYMMDD] Julian+ms] bytes │
│                        │     │       │       │       │     to f64]      │
│                        │     │       │       │       │                   │
│                        ▼     ▼       ▼       ▼       ▼                   │
│                   [Integer] [Logical] [Currency] [Memo] [Binary]        │
│                        │     │       │       │       │                   │
│                        ▼     ▼       ▼       ▼       ▼                   │
│                   [LE to i32] [Y/T=1] [LE i64/  [4 bytes=[Hex encode]   │
│                        │        else 0]   10000]   LE i32]              │
│                        │        ASCII]                                     │
│                        ▼        ▼       ▼       ▼       ▼                │
│                   [Push Result] [Push Result] [Push Result] [Push Result]│
│                        │        │       │       │       │               │
│                        └────────┴───────┴───────┴───────┘               │
│                                    │                                    │
│                                    ▼                                    │
│                           ┌─────────────────┐                          │
│                           │ More fields?    │                          │
│                           └────────┬────────┘                          │
│                                    │                                    │
│                              ┌─────┴─────┐                             │
│                              │           │                             │
│                             Yes         No                             │
│                              │           │                             │
│                              ▼           ▼                             │
│                         [Loop back] [Return Ok(results)]               │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## Field Decoding Details

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                         FIELD DECODING DETAILS                               │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                              │
│  [decode_field(field, data)]                                                │
│        │                                                                    │
│        ▼                                                                    │
│  ┌──────────────────────────────┐                                          │
│  │ Empty or all spaces/zeros?   │                                          │
│  └──────────────┬───────────────┘                                          │
│        │                                                                   │
│     ┌───┴───┐                                                             │
│     │       │                                                             │
│    Yes      No                                                            │
│     │       │                                                             │
│     ▼       ▼                                                             │
│  [Return   ┌──────────────────────────┐                                   │
│   None]    │ Match field.field_type   │                                   │
│            └──────────────┬────────────┘                                   │
│                         │                                                  │
│         ┌───────────────┼───────────────┬───────────────┬───────────────┐ │
│         │               │               │               │               │ │
│         ▼               ▼               ▼               ▼               ▼ │
│   [Character/    [Numeric/      [Date]        [DateTime]       [Double]  │
│    VarChar]       Float]                                                                     │
│         │               │               │               │               │ │
│         ▼               ▼               ▼               ▼               ▼ │
│   [encoding.    [encoding.    [encoding.   [LE julian_  [LE bytes     │
│    decode +      decode +     decode +    days +     to f64]        │
│    trim_end]     trim_start]  trim +       LE millis]                │
│    parse]        parse]       parse]                                    │
│         │               │               │               │               │ │
│         └───────────────┼───────────────┼───────────────┼───────────────┘ │
│                         │               │               │               │
│         ┌───────────────┼───────────────┼───────────────┼───────────────┐ │
│         │               │               │               │               │ │
│         ▼               ▼               ▼               ▼               ▼ │
│   [Integer]       [Logical]        [Currency]       [Memo]             │
│         │               │               │               │               │ │
│         ▼               ▼               ▼               ▼               ▼ │
│   [LE bytes   [Y/T/y/t=1  [LE bytes    [4 bytes=LE   [General/          │
│    to i32]    else 0]      to i64 /     i32, else     Picture/           │
│                10000]       ASCII numeric]    Blob/VarBinary]            │
│         │               │               │               │               │ │
│         └───────────────┼───────────────┼───────────────┼───────────────┘ │
│                         │               │               │               │
│                         ▼               ▼               ▼               ▼
│                   ┌───────────────────────────────────────────────────┐ │
│                   │          [Return Some(String)]                    │ │
│                   └───────────────────────────────────────────────────┘ │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## Memo Block Number Parsing

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                        MEMO BLOCK NUMBER PARSING                             │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                              │
│  [Parse Memo Block Number]                                                  │
│        │                                                                    │
│        ▼                                                                    │
│  ┌──────────────────────────┐                                              │
│  │ data.len() == 4?         │                                              │
│  └─────────────┬────────────┘                                              │
│        │                                                                   │
│     ┌───┴───┐                                                              │
│     │       │                                                              │
│    Yes      No                                                             │
│     │       │                                                              │
│     ▼       ▼                                                              │
│ [Packed 4-  [Numeric ASCII style]                                          │
│  byte LE    encoding.decode + trim + parse                                 │
│  integer]                                                                    │
│     │       │                                                              │
│     ▼       ▼                                                              │
│ [i32::    [int from string]                                                │
│ from_le_   [trim spaces/zeros]                                             │
│ bytes]                                                                    │
│     │       │                                                              │
│     └───────┼────────────┐                                                 │
│             ▼            ▼                                                 │
│        [Return block_num.to_string()]                                      │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## Error Handling

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                          ERROR HANDLING                                      │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                              │
│  Error Conditions                                                           │
│       │                                                                      │
│       ▼                                                                      │
│  ┌──────────────────────────────────────────────────────────────────────┐  │
│  │ Invalid signature byte                                              │  │
│  │ Invalid terminator byte (expected 0x0D)                             │  │
│  │ Field descriptor count mismatch                                     │  │
│  │ Unexpected file position after header                               │  │
│  │ Unexpected EOF during record read                                   │  │
│  │ IO errors (permission, disk full, etc.)                             │  │
│  │ Parse/decode errors (invalid date, number format, etc.)             │  │
│  └──────────────────────────────────────────────────────────────────────┘  │
│       │                                                                      │
│       ▼                                                                      │
│  ┌──────────────────────────────────────────────────────────────────────┐  │
│  │ bail!("descriptive message")  ──▶ Returns Err(anyhow::Error)        │  │
│  │ Return None  ──▶ End of iteration (EOF)                             │  │
│  │ Return Some(Err(e))  ──▶ Propagate IO/parse error                   │  │
│  └──────────────────────────────────────────────────────────────────────┘  │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## Usage Example

```rust
use dbf2sqlite::{DbfReader, DbfRecordIter};
use encoding_rs::WINDOWS_1251;

// Open and read metadata
let reader = DbfReader::open("data.dbf")?;
println!("Version: {:?}", reader.header.version);
println!("Records: {}", reader.header.record_count);
for field in &reader.fields {
    println!("  {}: {:?} (len={})", field.name, field.field_type, field.length);
}

// Iterate records
let records = reader.records("data.dbf", Some(WINDOWS_1251))?;
for record in records {
    let fields = record?;
    // fields is Vec<Option<String>> matching field order
    println!("{:?}", fields);
}
```

---

## Supported DBF Versions

```
┌──────────────┬────────────────────────────────┬──────────────────┐
│ Signature    │ Version                        │ Memo Support     │
├──────────────┼────────────────────────────────┼──────────────────┤
│ 0x03         │ dBase III                      │ No               │
│ 0x83         │ dBase III+                     │ Yes (.dbt)       │
│ 0x04         │ dBase IV                       │ No               │
│ 0x84         │ dBase IV                       │ Yes (.dbt)       │
│ 0x05         │ dBase V                        │ No               │
│ 0x85         │ dBase V                        │ Yes (.dbt)       │
│ 0x30         │ FoxPro                         │ No               │
│ 0x31         │ FoxPro                         │ Yes (.fpt)       │
│ 0x32         │ FoxPro 2                       │ Yes (.fpt)       │
│ 0x33         │ Visual FoxPro                  │ No               │
│ 0x43         │ Visual FoxPro                  │ Yes (.fpt)       │
│ 0x63         │ VFP AutoInc                    │ Yes (.fpt)       │
│ 0x8B         │ VFP                            │ Yes (.fpt)       │
│ 0xCB         │ VFP                            │ Yes (.fpt)       │
│ 0xFB         │ VFP                            │ Yes (.fpt)       │
└──────────────┴────────────────────────────────┴──────────────────┘
```

---

## Character Encodings

Default: `WINDOWS_1252` (Latin-1)

Common alternatives:
- `WINDOWS_1251` - Cyrillic (Russian)
- `CP866` - DOS Cyrillic
- `ISO_8859_1` - Latin-1
- `ISO_8859_5` - Cyrillic
- `KOI8_R` - Cyrillic
- `UTF_8` - Unicode

Pass via `encoding` parameter to `open()` or `records()`.
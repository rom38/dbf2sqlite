# dbf.rs - DBF File Parsing Module Documentation

## Overview

This module provides complete DBF (dBase/FoxPro/Visual FoxPro) file parsing functionality. It handles reading headers, field descriptors, and iterating through records with proper encoding conversion.

---

## Architecture

### Mermaid Diagram
```mermaid
graph TB
    subgraph "Public API"
        DR[DbfReader::open]
        RI[DbfRecordIter::new]
        RN[Iterator::next]
    end

    subgraph "Core Structures"
        DH[DbfHeader]
        DF[DbfField]
        DT[DbfType]
        DV[DbfVersion]
    end

    subgraph "Parsing Logic"
        HP[Header Parsing]
        FP[Field Parsing]
        RP[Record Iteration]
        DP[Field Decoding]
    end

    DR --> HP
    DR --> FP
    RI --> HP
    RI --> FP
    RI --> RP
    RP --> DP
    DP --> DT
    HP --> DV
```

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

#### Mermaid
```mermaid
classDiagram
    class DbfVersion {
        +DBaseIII = 0x03
        +DBaseIIIPlus = 0x83
        +DBaseIV = 0x04
        +DBaseIVWithMemo = 0x84
        +DBaseV = 0x05
        +DBaseVWithMemo = 0x85
        +FoxPro = 0x30
        +FoxProWithMemo = 0x31
        +FoxPro2WithMemo = 0x32
        +VisualFoxPro = 0x33
        +VisualFoxProWithMemo = 0x43
        +VisualFoxProAutoIncrement = 0x63
        +VisualFoxProWithMemo2 = 0x8b
        +VisualFoxProWithMemo3 = 0xcb
        +VisualFoxProWithMemo4 = 0xfb
        +Unknown(u8)
        +has_memo() bool
    }
```

#### ASCII Diagram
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

#### Mermaid
```mermaid
classDiagram
    class DbfHeader {
        +version: DbfVersion
        +year: u8
        +month: u8
        +day: u8
        +record_count: u32
        +header_length: u16
        +record_length: u16
        +reserved1: [u8; 2]
        +incomplete_transaction: u8
        +encryption_flag: u8
        +free_record_thread: [u8; 4]
        +reserved2: [u8; 8]
        +mdx_flag: u8
        +language_driver: u8
        +reserved3: [u8; 2]
        +date() Option~NaiveDate~
        +read(reader) Result~Self~
    }
```

#### ASCII Diagram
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

#### Mermaid
```mermaid
classDiagram
    class DbfField {
        +name: String
        +field_type: DbfType
        +data_address: u32
        +length: u8
        +decimal_count: u8
        +reserved1: u16
        +work_area_id: u8
        +reserved2: [u8; 2]
        +set_fields: u8
        +reserved3: [u8; 7]
        +index_field_flag: u8
        +read(reader) Result~Self~
    }
```

#### ASCII Diagram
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

#### Mermaid
```mermaid
classDiagram
    class DbfType {
        <<enumeration>>
        Character
        Numeric
        Float
        Date
        DateTime
        Double
        Integer
        Logical
        Memo
        General
        Picture
        Currency
        VarChar
        VarBinary
        Blob
        Unknown(char)
        +to_sqlite_type() &str
    }
```

#### ASCII Diagram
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

#### Mermaid
```mermaid
classDiagram
    class DbfRecordIter~R~ {
        -reader: R
        -header: DbfHeader
        -fields: Vec~DbfField~
        -record_size: usize
        -current_record: u32
        -encoding: &Encoding
        +new(reader, encoding) Result~Self~
        +fields() &[DbfField]
        +header() &DbfHeader
        +record_count() u32
        +decode_field(field, data) Result~Option~String~~
        +next() Option~Result~Vec~Option~String~~~~
    }
```

#### ASCII Diagram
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

Entry points:
- `DbfReader::open(path)` — metadata only (header + fields); stops after `read_header_and_fields`.
- `DbfRecordIter::new(reader, encoding)` — calls the same `read_header_and_fields`, then skips the DBC block and verifies the stream position.

#### Mermaid
```mermaid
flowchart TD
    Start([DbfRecordIter::new / DbfReader::open]) --> ReadHeader[Read 32-byte Header]
    ReadHeader --> VersionCheck{Version 0x30 / 0x31 / 0x32?}
    VersionCheck -->|Yes| DbcSkip263[dbc_skip = 263]
    VersionCheck -->|No| DbcSkip0[dbc_skip = 0]
    DbcSkip263 --> FixedSize[fixed_size = 32 + dbc_skip + 1]
    DbcSkip0 --> FixedSize
    FixedSize --> CheckSize{"header_length >= fixed_size?"}
    CheckSize -->|No| ErrSmall["Error: header length too small"]
    CheckSize -->|Yes| FieldArea[header_data_size = header_length - fixed_size]
    FieldArea --> CheckMultiple{header_data_size % 32 == 0?}
    CheckMultiple -->|No| ErrMultiple["Error: descriptor area not a multiple of 32"]
    CheckMultiple -->|Yes| CalcFields[field_count = header_data_size / 32]
    CalcFields --> ReadFields[Read Field Descriptors 32 bytes each]
    ReadFields --> ReadTerminator[Read Terminator Byte]
    ReadTerminator --> CheckTerminator{terminator == 0x0D?}
    CheckTerminator -->|No| ErrTerm["Error: invalid field terminator"]
    CheckTerminator -->|Yes| CheckRecLen{"1 + sum field lengths <= record_length?"}
    CheckRecLen -->|No| ErrRecLen["Error: field lengths exceed record length"]
    CheckRecLen -->|Yes| ReturnParsed["Return ParsedHeader: header, fields, dbc_skip"]
    ReturnParsed -->|DbfReader::open| DoneMeta(["Metadata ready: header + fields"])
    ReturnParsed -->|DbfRecordIter::new| SkipDBC{"dbc_skip > 0?"}
    SkipDBC -->|Yes| SeekDBC[Seek Current + dbc_skip]
    SkipDBC -->|No| VerifyPos[stream_position]
    SeekDBC --> VerifyPos
    VerifyPos --> CheckPos{pos == header_length?}
    CheckPos -->|No| ErrPos["Error: unexpected position after header"]
    CheckPos -->|Yes| CreateIter["Create DbfRecordIter: encoding or WINDOWS_1252"]
    CreateIter --> Done([Ready to Iterate Records])
```

#### ASCII Diagram
```
┌─────────────────────────────────────────────────────────────────────────────┐
│              FILE PARSING FLOW (shared metadata parser)                      │
├─────────────────────────────────────────────────────────────────────────────┤
│   called by DbfReader::open(path) and DbfRecordIter::new(reader, encoding)  │
│                                                                             │
│  [Read 32-byte header]                                                      │
│        │                                                                    │
│        ▼                                                                    │
│  dbc_skip = 263 if version in 0x30/0x31/0x32 else 0                        │
│        │                                                                    │
│        ▼                                                                    │
│  fixed_size = 32 + dbc_skip + 1                                             │
│        │                                                                    │
│        ▼                                                                    │
│  ┌────────────────────────────────┐                                         │
│  │ header_length >= fixed_size ?  │──No──▶ [Error: header length too small] │
│  └───────────────┬────────────────┘                                         │
│                 Yes                                                         │
│                  ▼                                                          │
│  header_data_size = header_length - fixed_size                              │
│                  ▼                                                          │
│  ┌────────────────────────────────┐                                         │
│  │ header_data_size % 32 == 0 ?   │──No──▶ [Error: not a multiple of 32]    │
│  └───────────────┬────────────────┘                                         │
│                 Yes                                                         │
│                  ▼                                                          │
│  field_count = header_data_size / 32                                        │
│  read 32-byte field descriptors                                             │
│                  ▼                                                          │
│  read terminator byte                                                       │
│                  ▼                                                          │
│  ┌────────────────────────────────┐                                         │
│  │ terminator == 0x0D ?           │──No──▶ [Error: invalid terminator]      │
│  └───────────────┬────────────────┘                                         │
│                 Yes                                                         │
│                  ▼                                                          │
│  ┌──────────────────────────────────────────────────┐                       │
│  │ 1 + sum(field.length) <= record_length ?         │──No──▶ [Error: field │
│  └───────────────────────┬──────────────────────────┘         lengths       │
│                         Yes                                   exceed        │
│                          ▼                                    record len]   │
│  return ParsedHeader { header, fields, dbc_skip }                           │
│                                                                             │
│  DbfReader::open: done (header + fields)                                    │
│  DbfRecordIter::new: continue to iterator setup                             │
│                                                                             │
└─────────────────────────────────────────────────────────────────────────────┘

┌─────────────────────────────────────────────────────────────────────────────┐
│                  ITERATOR SETUP (DbfRecordIter::new)                         │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                             │
│        ┌──────────────────────┐                                             │
│        │    dbc_skip > 0 ?    │                                             │
│        └───┬──────────────┬───┘                                             │
│          Yes             No                                                 │
│           ▼               ▼                                                 │
│    [Seek Current     [stream_position]                                      │
│     + dbc_skip]            │                                                │
│           │               │                                                 │
│           └───────┬───────┘                                                 │
│                   ▼                                                         │
│        ┌──────────────────────────┐                                         │
│        │ pos == header_length ?   │                                         │
│        └─────┬───────────────┬────┘                                         │
│            No              Yes                                              │
│             ▼               ▼                                               │
│   [Error: unexpected   [Create DbfRecordIter]                               │
│    position after       encoding = given or WINDOWS_1252                    │
│    header]                  │                                               │
│                             ▼                                               │
│                    [Ready to iterate records]                               │
│                                                                             │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## Record Iteration Flow

#### Mermaid
```mermaid
flowchart TD
    Next([Iterator::next]) --> CheckEOF{"current_record >= record_count?"}
    CheckEOF -->|Yes| ReturnNone[Return None]
    CheckEOF -->|No| ReadRecord[Read record_size bytes]
    ReadRecord --> CheckRead{Read Success?}
    CheckRead -->|EOF| ReturnNone
    CheckRead -->|Error| ReturnErr[Return Error]
    CheckRead -->|OK| IncRecord[current_record++]
    IncRecord --> CheckDeleted{"record_data[0] == '*'?"}
    CheckDeleted -->|Yes| Next[Recurse to next]
    CheckDeleted -->|No| ParseFields[Parse Fields]
    ParseFields --> LoopFields[For each field]
    LoopFields --> SliceData[Slice field_data from offset]
    SliceData --> DecodeField[decode_field]
    DecodeField --> MatchType{Match field_type}
    MatchType -->|Character/VarChar| DecodeStr[Decode & Trim]
    MatchType -->|Numeric/Float| ParseNum[Parse Number]
    MatchType -->|Date| ParseDate[Parse YYYYMMDD]
    MatchType -->|DateTime| ParseDT[Parse Julian + ms]
    MatchType -->|Double| ParseF64[LE bytes to f64]
    MatchType -->|Integer| ParseI32[LE bytes to i32]
    MatchType -->|Logical| ParseBool["Y/T=1, N/F=0"]
    MatchType -->|Currency| ParseCurr[LE i64 / 10000]
    MatchType -->|Memo| ParseMemo[Block Number]
    MatchType -->|Binary| ToHex[Hex Encode]
    MatchType -->|Unknown| DecodeStr
    DecodeStr --> PushResult[Push to results]
    ParseNum --> PushResult
    ParseDate --> PushResult
    ParseDT --> PushResult
    ParseF64 --> PushResult
    ParseI32 --> PushResult
    ParseBool --> PushResult
    ParseCurr --> PushResult
    ParseMemo --> PushResult
    ToHex --> PushResult
    PushResult --> MoreFields{More fields?}
    MoreFields -->|Yes| LoopFields
    MoreFields -->|No| ReturnOk["Return Ok(results)"]
```

#### ASCII Diagram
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

#### Mermaid
```mermaid
flowchart TD
    Decode[decode_field] --> EmptyCheck{Empty or all spaces/zeros?}
    EmptyCheck -->|Yes| ReturnNone[Return None]
    EmptyCheck -->|No| SwitchType{field.field_type}

    SwitchType -->|Character/VarChar| CharDecode[encoding.decode + trim_end]
    SwitchType -->|Numeric/Float| NumDecode[encoding.decode + trim_start + parse]
    SwitchType -->|Date| DateDecode[encoding.decode + parse YYYYMMDD]
    SwitchType -->|DateTime| DTDecode[LE julian_days + LE millis]
    SwitchType -->|Double| DblDecode[LE bytes to f64]
    SwitchType -->|Integer| IntDecode[LE bytes to i32]
    SwitchType -->|Logical| LogDecode["Y/T/y/t=1, else 0"]
    SwitchType -->|Currency| CurDecode[LE bytes to i64 / 10000]
    SwitchType -->|Memo| MemoDecode["4 bytes=LE i32, else ASCII"]
    SwitchType -->|General/Picture/Blob/VarBinary| HexDecode[hex::encode]
    SwitchType -->|Unknown| UnkDecode[encoding.decode + trim]

    CharDecode --> ReturnStr["Return Some(String)"]
    NumDecode --> ReturnStr
    DateDecode --> ReturnStr
    DTDecode --> ReturnStr
    DblDecode --> ReturnStr
    IntDecode --> ReturnStr
    LogDecode --> ReturnStr
    CurDecode --> ReturnStr
    MemoDecode --> ReturnStr
    HexDecode --> ReturnStr
    UnkDecode --> ReturnStr
```

#### ASCII Diagram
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

#### Mermaid
```mermaid
flowchart TD
    MemoParse[Parse Memo Block Number] --> CheckLen{"data.len() == 4?"}
    CheckLen -->|Yes| Packed[Packed 4-byte LE integer]
    CheckLen -->|No| Numeric[Numeric ASCII style]
    Packed --> LEParse[i32::from_le_bytes]
    Numeric --> ASCIIParse[encoding.decode + trim + parse]
    LEParse --> ReturnBlock[Return block_num.to_string]
    ASCIIParse --> ReturnBlock
```

#### ASCII Diagram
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
│  └──────────────┬───────────┘                                              │
│        │                                                                   │
│     ┌───┴───┐                                                             │
│     │       │                                                             │
│    Yes      No                                                            │
│     │       │                                                             │
│     ▼       ▼                                                             │
│  [Packed 4-  [Numeric ASCII Style]                                        │
│   byte LE                                                                  │
│   integer]                                                                  │
│     │       │                                                             │
│     ▼       ▼                                                             │
│  [i32::   [encoding.decode + trim + parse]                                │
│  from_le_bytes]                                                            │
│     │       │                                                             │
│     └───────┼────────────────────┐                                        │
│             │                    │                                        │
│             ▼                    ▼                                        │
│      ┌─────────────────────────────────┐                                 │
│      │ Return block_num.to_string()    │                                 │
│      └─────────────────────────────────┘                                 │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## Error Handling

#### Mermaid
```mermaid
flowchart TD
    Error[Error Conditions] --> HeaderTooSmall["header_length < 32 + dbc_skip + 1"]
    Error --> FieldAreaMultiple[descriptor area % 32 != 0]
    Error --> InvalidTerm[terminator != 0x0D]
    Error --> FieldLengths["1 + sum field lengths > record_length"]
    Error --> UnexpectedPos[stream position != header_length]
    Error --> ReadEOF[Unexpected EOF]
    Error --> IOErr[IO errors]
    Error --> ParseErr[Parse/decode errors]

    HeaderTooSmall --> Bail[bail! / context]
    FieldAreaMultiple --> Bail
    InvalidTerm --> Bail
    FieldLengths --> Bail
    UnexpectedPos --> Bail
    ReadEOF --> ReturnNone[Iterator returns None]
    IOErr --> ReturnErr[Return Err]
    ParseErr --> ReturnErr
```

Note: an unknown signature byte is **not** an error — it maps to `DbfVersion::Unknown(u8)` and parsing continues with `dbc_skip = 0`.

#### ASCII Diagram
```
┌─────────────────────────────────────────────────────────────────────────────┐
│                          ERROR HANDLING                                      │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                              │
│  ┌─────────────────────────────────────────────────────────────────────┐   │
│  │ Error Conditions                                                    │   │
│  ├──────────────────────────────────┬──────────────────────────────────┤   │
│  │ Error Type                       │ Handling                         │   │
│  ├──────────────────────────────────┼──────────────────────────────────┤   │
│  │ header_length < 32 + skip + 1    │ bail!/context: header length ... │   │
│  │ Descriptor area not multiple 32  │ bail!: field descriptor area ... │   │
│  │ Terminator != 0x0D               │ bail!: invalid field terminator  │   │
│  │ 1 + sum field len > record_length│ bail!: field lengths sum to ...  │   │
│  │ Position != header_length        │ bail!: unexpected position ...   │   │
│  │ Unknown signature byte           │ NOT an error -> Unknown(u8)      │   │
│  │ Unexpected EOF                   │ Return None (iterator end)       │   │
│  │ IO errors                        │ Return Err(e)                    │   │
│  │ Parse/Decode errors              │ Return Err(e)                    │   │
│  └──────────────────────────────────┴──────────────────────────────────┘   │
│                                                                              │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## Key Implementation Details (Text Summary)

### 1. Header Parsing (`DbfHeader::read`)
- Reads 32 bytes sequentially using `byteorder::LittleEndian`
- Converts signature byte to `DbfVersion` enum
- Provides `date()` method converting to `NaiveDate` (year + 1900)

### 2. Field Descriptor Parsing (`DbfField::read`)
- Reads 32-byte fixed structure
- Field name: 11 bytes, null-terminated
- Field type: 1 byte char → `DbfType`
- Data address: 4 bytes LE (memo block reference)
- Length: 1 byte, decimal count: 1 byte

### 3. DBC Header Skip (FoxPro)
- Only for versions 0x30, 0x31, 0x32
- Skips 263 bytes after terminator
- Verifies final position matches `header_length`

### 4. Header Validation (`read_header_and_fields`)
- Shared by `DbfReader::open(path)` and `DbfRecordIter::new(reader, encoding)`
- `header_length` must be at least `32 + dbc_skip + 1` (checked subtraction, no underflow)
- Descriptor area `(header_length - 32 - dbc_skip - 1)` must be a multiple of 32
- Field descriptor terminator must be `0x0D`
- `1 + sum(field.length)` must be `<= record_length` (prevents panics while slicing records)
- Unknown signature bytes are accepted as `DbfVersion::Unknown(u8)`

### 5. Record Iteration (`DbfRecordIter`)
- Implements `Iterator` trait
- Yields `Result<Vec<Option<String>>>`
- Skips deleted records (flag `*`)
- Sequential field reading from offset 1

### 6. Field Decoding (`decode_field`)
- Uses `encoding_rs` for character conversion (default WINDOWS_1252)
- Handles empty/NULL values consistently
- Type-specific parsing with proper endianness (LE for numeric types)

### 7. Memo Handling
- 4-byte field → packed LE i32 block number
- Other lengths → ASCII numeric string
- Actual memo content fetched separately via `MemoReader`

---

## Usage Example

```rust
use dbf2sqlite::DbfReader;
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

| Signature | Version | Memo |
|-----------|---------|------|
| 0x03 | dBase III | No |
| 0x83 | dBase III+ | Yes (.dbt) |
| 0x04 | dBase IV | No |
| 0x84 | dBase IV | Yes (.dbt) |
| 0x05 | dBase V | No |
| 0x85 | dBase V | Yes (.dbt) |
| 0x30 | FoxPro | No |
| 0x31 | FoxPro | Yes (.fpt) |
| 0x32 | FoxPro 2 | Yes (.fpt) |
| 0x33 | Visual FoxPro | No |
| 0x43 | Visual FoxPro | Yes (.fpt) |
| 0x63 | VFP AutoInc | Yes (.fpt) |
| 0x8B | VFP | Yes (.fpt) |
| 0xCB | VFP | Yes (.fpt) |
| 0xFB | VFP | Yes (.fpt) |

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

Pass via `encoding` parameter to `records()` or `MemoReader::open()` (default: `WINDOWS_1252`). `DbfReader::open(path)` reads metadata only and takes no encoding.
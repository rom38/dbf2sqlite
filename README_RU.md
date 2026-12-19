# dbf2sqlite

[English](README.md) | **Русский**

Высокопроизводительный конвертер FoxPro/XBase DBF в SQLite, написанный на Rust.

Репозиторий: <https://github.com/rom38/dbf2sqlite>

Основан на алгоритмах [pgdbf](https://github.com/kstrauser/pgdbf) Кирка Страузера (Kirk Strauser).

## Возможности

- **Прямая запись в SQLite** — без промежуточного SQL-дампа
- **Несколько DBF-файлов** в одну базу SQLite
- **Форматы FoxPro/Visual FoxPro DBF** (сигнатуры 0x30, 0x31, 0x32, 0x33, 0x43, 0x63, 0x8b, 0xcb, 0xfb)
- **Поддержка memo-файлов** (.fpt/.FPT определяются автоматически)
- **Пропуск удалённых записей** (флаг `*`)
- **Режим WAL** для быстрой массовой вставки
- **Перекодировка символов** (по умолчанию CP1251; поддерживаются UTF-8, CP1252, CP866, ISO-8859-1, ISO-8859-5, KOI8-R)
- **Индикатор прогресса**
- **Настраиваемый размер батча** вставки
- **SQL-скрипты после импорта** (`--post-sql file.sql`, можно повторять)
- **Кроссплатформенность**: Linux, Windows, macOS

## Установка

### Готовые бинарники
Скачайте сборку для вашей платформы со страницы [Releases](https://github.com/rom38/dbf2sqlite/releases).

### Сборка из исходников (Linux/macOS)
```bash
git clone https://github.com/rom38/dbf2sqlite
cd dbf2sqlite
cargo build --release
# Бинарник: ./target/release/dbf2sqlite
```

### Кросс-компиляция под Windows (из Linux)
```bash
rustup target add x86_64-pc-windows-gnu
sudo apt install mingw-w64  # или аналог
cargo build --release --target x86_64-pc-windows-gnu
# Бинарник: ./target/x86_64-pc-windows-gnu/release/dbf2sqlite.exe
```

## Использование

### Один файл
```bash
dbf2sqlite input.dbf -o output.sqlite
dbf2sqlite input.dbf -o output.sqlite --progress
dbf2sqlite input.dbf -t mytable -o output.sqlite
```

### Несколько файлов в одну базу
```bash
# Имена таблиц из имён файлов (дубли получают суффикс _2, _3...)
dbf2sqlite customers.dbf orders.dbf products.dbf -o database.sqlite --progress

# Свои имена таблиц
dbf2sqlite file1.dbf file2.dbf -o database.sqlite -t customers -t orders --progress
```

### Прочие ключи
```bash
# Показать поля без импорта
dbf2sqlite input.dbf --list-fields

# Указать кодировку (для файлов не в CP1251)
dbf2sqlite input.dbf -o output.sqlite --encoding utf8

# Ограничить число записей (для проверки)
dbf2sqlite input.dbf -o output.sqlite --limit 100

# Пересоздать существующую таблицу
dbf2sqlite input.dbf -o output.sqlite --drop-table

# Создать индексы
dbf2sqlite input.dbf -o output.sqlite --index id --index name

# Выполнить SQL-скрипт после импорта
dbf2sqlite input.dbf -o output.sqlite --post-sql post.sql

# Выполнить SQL-скрипт с шаблонизатором MiniJinja после импорта
dbf2sqlite input.dbf -o output.sqlite --post-jin-sql normalize.sql.j2 --post-jin-var table=input

# Напечатать референсный SQL для преобразования колонки в INTEGER (без импорта)
dbf2sqlite input.dbf --change-type-col-sql numibj

# Напечатать статистику уникальности текстовых колонок (без импорта)
dbf2sqlite input.dbf --norm-check

# Сохранить текстовую колонку как INTEGER (проверка всех значений на 64-битное целое)
dbf2sqlite input.dbf -o output.sqlite --text2int numibj

# Исключить колонки при создании таблицы
dbf2sqlite input.dbf -o output.sqlite --col-excl temp_id memo1

# Преобразовать текстовую колонку dd.MM.yyyy в DATE
dbf2sqlite input.dbf -o output.sqlite --ru-chardate birthdate docdate
```

### SQL-скрипты после импорта (`--post-sql`)

После импорта всех DBF-файлов (не выполняется с `--list-fields`) каждый SQL-файл выполняется на выходной базе пакетно, как в `sqlite3_exec` (`execute_batch`). В одном файле может быть несколько SQL-команд, разделённых `;`; поддерживаются комментарии `--` и `/* */`.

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

Примечания:
- Команды в файле выполняются по порядку; при первой ошибке выполнение останавливается и команда завершается с ошибкой (`failed to execute SQL file ...`)
- Несколько файлов `--post-sql` выполняются в указанном порядке
- Транзакции (`BEGIN; ...; COMMIT;`) и триггеры с `;` внутри `BEGIN ... END` работают
- Поддерживаются только SQL-команды — dot-команды `sqlite3` (`.mode`, `.dump`, `.read`) не поддерживаются

### SQL-скрипты с шаблонами (`--post-jin-sql`)

Как `--post-sql`, но каждый файл сначала рендерится [MiniJinja](https://github.com/mitsuhiko/minijinja) (шаблоны, совместимые с Jinja2), а затем выполняется на выходной базе после импорта и после файлов `--post-sql`.

```bash
dbf2sqlite input.dbf -o output.sqlite --post-jin-sql normalize.sql.j2 --post-jin-var table=input
```

Контекст шаблона:
- `vars` — объект с переменными из повторяемых `--post-jin-var KEY=VALUE` (все значения — строки; отсутствующие ключи не определены, используйте `| default("...")`)
- `query(sql)` — выполняет запрос к выходной базе и возвращает строки как объекты с ключами по именам колонок, например `{% set cols = query("PRAGMA table_info('" ~ vars.table ~ "')") %}` даёт `col.name`, `col.type`, `col.pk`, `col.notnull`, `col.dflt_value`, `col.cid`
- Работают стандартные возможности MiniJinja: `{% set %}`, `{% for %}` + `loop.last`, `{% if %}`/`{% else %}`/`{% endif %}`, `in`, конкатенация `~`, фильтры вроде `| default("...")`
- Несколько файлов `--post-jin-sql` выполняются по порядку; некорректный `--post-jin-var` завершает команду до импорта, ошибка рендеринга или SQL — с указанием файла

Полный рабочий пример (нормализация в справочники с `PRAGMA table_info`, пересборкой таблицы, внешними ключами и индексами) — в `tests/convert.rs`, константа `JINJA_NORMALIZE_SQL`.

### Генератор SQL для смены типа колонок (`--change-type-col-sql`)

Печатает готовый скрипт пересборки таблицы и завершается, не создавая базу. Типичный сценарий: сгенерировать скрипт, сохранить его и применить через `--post-sql`.

```bash
dbf2sqlite card.dbf -t card --change-type-col-sql numibj > change_type.sql
dbf2sqlite card.dbf -o card.sqlite --post-sql change_type.sql
```

Сгенерированный скрипт создаёт `<table>_new` с указанными колонками типа `INTEGER`, копирует строки через `CAST(... AS INTEGER)` (текстовые колонки обрезаются `TRIM`; пустые значения становятся `NULL`, дробная часть отбрасывается), удаляет старую таблицу, переименовывает новую и завершается `VACUUM`. Имена колонок сравниваются регистронезависимо как с именем колонки в SQLite, так и с исходным именем поля DBF. Индексы/триггеры/вьюхи, ссылающиеся на таблицу, нужно пересоздать вручную.

### Преобразование текстовых колонок в целые (`--text2int`)

Сохраняет указанные текстовые колонки (`C`/`V`) как `INTEGER` при импорте:

```bash
dbf2sqlite input.dbf -o output.sqlite --text2int numibj
dbf2sqlite input.dbf -o output.sqlite --text2int num code
```

- Каждое непустое значение выбранных колонок должно быть знаковым 64-битным целым (`-9223372036854775808`..`9223372036854775807`); ведущие нули и пробелы по краям допускаются
- Проверка выполняется до записи: если хотя бы одно значение не подходит, команда завершается с ошибкой (колонка, значение, номер записи), а выходная база не создаётся и не изменяется
- Пустые ячейки становятся `NULL`; колонка объявляется как `INTEGER`
- Имена колонок сравниваются регистронезависимо; нетекстовые колонки и неизвестные имена отклоняются

### Российские текстовые даты (`--ru-chardate`)

Преобразует текстовые колонки (`C`/`V`) с датами в формате `dd.MM.yyyy` в тип `DATE` со значениями `yyyy-MM-dd`:

```bash
dbf2sqlite input.dbf -o output.sqlite --ru-chardate birthdate docdate
```

- Каждое непустое значение должно строго соответствовать шаблону `dd.MM.yyyy` (10 символов: две цифры дня, точки, две цифры месяца, четыре цифры года) и быть реальной календарной датой; пробелы по краям игнорируются
- Проверка выполняется до записи: при ошибке команда завершается с ошибкой (колонка, значение, номер записи), выходная база не создаётся и не изменяется
- Пустые ячейки становятся `NULL`; колонка объявляется как `DATE`
- Имена колонок сравниваются регистронезависимо; нетекстовые колонки и неизвестные имена отклоняются
- Колонку нельзя одновременно указать в `--ru-chardate` и `--col-excl` или `--text2int`

### Исключение колонок (`--col-excl`)

Не включает указанные колонки в создаваемую таблицу SQLite (ни в схему, ни во вставляемые значения):

```bash
dbf2sqlite input.dbf -o output.sqlite --col-excl temp_id memo1
```

- Имена колонок сравниваются регистронезависимо с именем колонки в SQLite и исходным именем поля DBF; неизвестные имена отклоняются
- Остальные колонки сохраняют исходный порядок; должна остаться хотя бы одна колонка (иначе ошибка `all columns are excluded`)
- Колонку нельзя одновременно указать в `--col-excl` и `--text2int`
- Исключённые memo-поля не читаются из FPT-файла
- Работает с `--drop-table` (пересозданная таблица сохраняет сокращённую схему)

### Проверка нормализации (`--norm-check`)

Проходит по текстовым колонкам (`C` и `V`; memo-поля не включаются) входных DBF-файлов и печатает статистику уникальности, отсортированную по `score` по убыванию (лучшие кандидаты на нормализацию сверху). Строки разделены запятыми и выровнены пробелами, чтобы поля совпадали по вертикали:

```
column    , total, unique, unique%,     score
placebir  , 14434,   1284,   8.90%, 397045.46
compnew   , 14716,      4,   0.03%, 220680.00
...
```

- `total` — число непустых значений, `unique` — число различных непустых значений
- `unique%` — `unique / total * 100` (`0.00%` для пустой колонки)
- `score` — `(total - unique) * средняя длина значения`; длина считается в символах по непустым значениям (`0.00` для пустой колонки или колонки из одних уникальных значений)
- Имена колонок — те, что получаются в SQLite после конвертации
- Для нескольких файлов блоки идут друг за другом через пустую строку
- Завершается без импорта (выходная база не создаётся)

### Как перечислять колонки в ключах

`--text2int`, `--change-type-col-sql` и `--index` принимают список имён колонок через пробел (ключ можно и повторять):

```bash
dbf2sqlite card.dbf --text2int num code
dbf2sqlite card.dbf --text2int num --text2int code
```

- Запятая не является разделителем: `--text2int num,code` — это одно имя колонки (`column num,code not found`)
- Эти ключи «жадные» — берут значения до следующего ключа, поэтому DBF-файлы указывайте раньше (`dbf2sqlite card.dbf --text2int num`) или отделяйте через `--` (`dbf2sqlite --text2int num -- card.dbf`); иначе имя файла будет принято за имя колонки
- `-t/--table` и `-m/--memo` принимают ровно одно значение на ключ, для нескольких файлов ключ нужно повторять: `-t customers -t orders` (`-t customers orders` сделает `orders` входным файлом)
- Входные DBF-файлы — позиционные, через пробел: `dbf2sqlite a.dbf b.dbf -o db.sqlite`

## Параметры командной строки

```
Использование: dbf2sqlite [OPTIONS] [DBF_FILE]...

Аргументы:
  [DBF_FILE]...    Путь(и) к входным DBF-файлам; минимум один файл

Опции:
  -o, --output <SQLITE_FILE>      Выходной файл SQLite
  -t, --table <TABLE_NAME>        Имя таблицы (по умолчанию из имени файла)
  -m, --memo <MEMO_FILE>          Файл memo (по умолчанию ищется .fpt/.FPT рядом)
  -e, --encoding <ENCODING>       Кодировка [по умолчанию: cp1251]
                                  [значения: cp1252, utf8, cp866, cp1251, iso8859-1, iso8859-5, koi8r]
      --batch-size <BATCH_SIZE>   Размер батча вставки [по умолчанию: 1000]
  -p, --progress                  Показывать индикатор прогресса
      --drop-table                Удалить таблицу перед созданием
      --index <COLUMNS>...        Создать индексы по указанным колонкам (для всех таблиц)
      --post-sql <SQL_FILE>       Выполнить SQL-файл(ы) после импорта
      --post-jin-sql <SQL_FILE>   Выполнить SQL-файл(ы) с рендерингом MiniJinja после импорта
      --post-jin-var <KEY=VALUE>  Переменная шаблона для --post-jin-sql (можно повторять)
      --change-type-col-sql <COLUMN>...
                                  Напечатать референсный SQL для смены типа колонок на INTEGER и выйти
      --text2int <COLUMN>...      Сохранить указанные текстовые колонки как INTEGER (непустые значения — в пределах i64)
      --col-excl <COLUMN>...      Исключить указанные колонки из выходной таблицы
      --ru-chardate <COLUMN>...   Преобразовать указанные текстовые колонки dd.MM.yyyy в DATE (yyyy-MM-dd)
      --norm-check                Напечатать статистику уникальности текстовых колонок и выйти
      --list-fields               Показать поля и выйти
      --limit <LIMIT>             Ограничить число записей на файл (0 = все) [по умолчанию: 0]
  -h, --help                      Справка
  -V, --version                   Версия
```

## Соответствие типов

| Тип DBF | Описание | Тип SQLite |
|---------|----------|------------|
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

## Использование как библиотеки

Крейт можно использовать как библиотеку (`dbf`, `memo`, `sqlite_writer`, `run`):

```rust
use dbf2sqlite::{DbfReader, SqliteWriter};

let reader = DbfReader::open("card.dbf")?;
let mut writer = SqliteWriter::new("card.sqlite", "card", &reader.fields, 1000)?;
for record in reader.records("card.dbf", Some(encoding_rs::WINDOWS_1251))? {
    writer.insert_record(&record?, &[])?;
}
writer.finish()?;
```

## Производительность

- Режим SQLite WAL для быстрой массовой вставки
- Memo-файлы читаются через mmap
- Батчевая вставка (настраиваемый размер)
- Привязка параметров без промежуточных копий строк
- Индикатор прогресса на базе indicatif
- Замер: `card.dbf` (14716 строк × 105 полей, CP1251) конвертируется ~7 с на aarch64

## Кодировки

По умолчанию используется **CP1251** (Windows Cyrillic) — наиболее распространённая кодировка FoxPro-данных в регионе СНГ.

Другие кодировки:
```bash
dbf2sqlite input.dbf -o out.sqlite --encoding utf8
dbf2sqlite input.dbf -o out.sqlite --encoding cp1252
dbf2sqlite input.dbf -o out.sqlite --encoding cp866
```

## Лицензия

GPL-3.0-or-later (как и pgdbf)

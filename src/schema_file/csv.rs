//! conforms: web-a-csv-import-lands-whole-or-not-at-all
//!
//! **A table's rows from one CSV file** (Spec 6.4): the file read by RFC
//! 4180, each record turned into a row object by its columns' types and
//! judged by [`judge_object`], the rules a person's edit on the page meets.
//! **The file is kept whole or refused whole**: the first record that
//! fails ends the read, named by the line of the file it starts on, so
//! nothing is ever half-loaded.
//!
//! The grammar, read by hand (no dependency): fields separated by commas,
//! each optionally in double quotes; a doubled quote inside quotes is one
//! quote; a quoted field may hold commas and line breaks; a record ends at
//! LF or CRLF, the file's last line break optional; a UTF-8 byte order mark
//! at the start is read past. A quote inside an unquoted field, anything
//! but a comma or a line end after a closing quote, a carriage return
//! standing alone outside quotes and a quote never closed are refused.
//!
//! The header row names exactly the table's columns, each once, in any
//! order. Each record holds as many fields as the header. **An empty cell
//! is absent**, so a key or required column left empty is refused by the
//! column rules; a `text` cell is its text as is; an `integer` cell an
//! optional minus and digits within i64; a `boolean` cell exactly `true` or
//! `false`; a `json` cell JSON of the write grammar
//! ([`crate::state_value::written`]), so a JSON string carries its quotes.
//! Two records naming one key are refused at the second's line. No
//! refusal repeats a value of the file.

use std::collections::HashMap;

use serde_json::{Map, Value};

use super::row::{RowValue, judge_object};
use super::{Column, ColumnType, Table};
use crate::state_value;

/// **The most bytes a CSV file holds**, 1 MiB.
pub const CSV_BOUND: usize = 1 << 20;

/// A file past [`CSV_BOUND`].
pub const TOO_LARGE: &str = "The file is over 1 MiB.";
/// A file holding nothing, not even a header.
pub const NO_HEADER: &str = "The file holds no header row.";
/// A file holding a header and no record after it.
pub const NO_ROWS: &str = "The file holds no row after its header.";
/// A quoted field never closed.
pub const UNCLOSED: &str = "A quoted field is not closed before the file ends.";
/// Something after a closing quote but a comma or a line end.
pub const AFTER_QUOTE: &str =
    "A quoted field's closing quote is followed by a comma or a line end.";
/// A quote inside an unquoted field.
pub const STRAY_QUOTE: &str =
    "A field holding a double quote is quoted as a whole, its quotes doubled.";
/// A carriage return standing alone outside quotes.
pub const LONE_CR: &str = "A carriage return outside quotes ends a line only before a line feed.";
/// A header field with no name.
pub const UNNAMED: &str = "The header names a column with no name.";
/// An `integer` cell refused.
pub const NOT_AN_INTEGER: &str =
    "holds an integer from -2^63 to 2^63 - 1, written as an optional minus and digits";
/// A `boolean` cell refused.
pub const NOT_A_BOOLEAN: &str = "holds true or false, written so";

/// **Why a CSV file is refused**: the 1-based line of the file where the
/// refused record starts (the header is line 1), the column it names where
/// one, and a sentence for the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvRefused {
    pub line: usize,
    pub column: Option<String>,
    pub why: String,
}

impl std::fmt::Display for CsvRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.column {
            Some(column) => write!(f, "Line {}, column {column}: {}", self.line, self.why),
            None => write!(f, "Line {}: {}", self.line, self.why),
        }
    }
}

/// **A key held twice**, at `line`: a one-column key named as the column,
/// a two-column key in the sentence alone, since no column holds it.
pub fn key_twice(line: usize, key: &super::TableKey, held: &str) -> CsvRefused {
    match key {
        super::TableKey::One(name) => refused(line, Some(name), format!("holds the key {held}")),
        super::TableKey::Two(_) => refused(line, None, format!("holds the key ({key}) {held}")),
    }
}

fn refused(line: usize, column: Option<&str>, why: impl Into<String>) -> CsvRefused {
    CsvRefused {
        line,
        column: column.map(str::to_owned),
        why: why.into(),
    }
}

/// **The records of a file**, read one at a time, each with the line it
/// starts on.
struct Records<'a> {
    text: &'a str,
    at: usize,
    line: usize,
}

impl<'a> Records<'a> {
    fn new(text: &'a str) -> Records<'a> {
        Records {
            text,
            at: 0,
            line: 1,
        }
    }

    /// The next record, none past the file's end: a line break ending the
    /// last record leaves nothing after it, and nor do blank lines after it,
    /// which an editor or a spreadsheet often leaves.
    fn next_record(&mut self) -> Option<Result<(usize, Vec<String>), CsvRefused>> {
        if self.text.as_bytes()[self.at.min(self.text.len())..]
            .iter()
            .all(|b| *b == b'\n' || *b == b'\r')
        {
            return None;
        }
        Some(self.record())
    }

    fn record(&mut self) -> Result<(usize, Vec<String>), CsvRefused> {
        let start = self.line;
        let bytes = self.text.as_bytes();
        let mut fields = Vec::new();
        loop {
            let mut field = String::new();
            if bytes.get(self.at) == Some(&b'"') {
                self.at += 1;
                loop {
                    let Some(quote) = self.text[self.at..].find('"') else {
                        return Err(refused(start, None, UNCLOSED));
                    };
                    let chunk = &self.text[self.at..self.at + quote];
                    self.line += chunk.matches('\n').count();
                    field.push_str(chunk);
                    self.at += quote + 1;
                    if bytes.get(self.at) == Some(&b'"') {
                        field.push('"');
                        self.at += 1;
                    } else {
                        break;
                    }
                }
                match bytes.get(self.at) {
                    None | Some(b',' | b'\n') => {}
                    Some(b'\r') if bytes.get(self.at + 1) == Some(&b'\n') => {}
                    Some(_) => return Err(refused(start, None, AFTER_QUOTE)),
                }
            } else {
                let rest = &self.text[self.at..];
                let end = rest.find([',', '\n', '\r', '"']).unwrap_or(rest.len());
                field.push_str(&rest[..end]);
                self.at += end;
                match bytes.get(self.at) {
                    Some(b'"') => return Err(refused(start, None, STRAY_QUOTE)),
                    Some(b'\r') if bytes.get(self.at + 1) != Some(&b'\n') => {
                        return Err(refused(start, None, LONE_CR));
                    }
                    _ => {}
                }
            }
            fields.push(field);
            match bytes.get(self.at) {
                Some(b',') => self.at += 1,
                Some(b'\r') => {
                    self.at += 2;
                    self.line += 1;
                    break;
                }
                Some(b'\n') => {
                    self.at += 1;
                    self.line += 1;
                    break;
                }
                _ => break,
            }
        }
        Ok((start, fields))
    }
}

/// **The header's columns, in the file's order**: each a column of the
/// table, each once, every column named but an approval's two, which no
/// import carries (`fixed_rows`); refused at line 1 naming the column
/// otherwise.
fn header_columns<'t>(table: &'t Table, names: &[String]) -> Result<Vec<&'t Column>, CsvRefused> {
    let mut columns: Vec<&Column> = Vec::with_capacity(names.len());
    for (place, name) in names.iter().enumerate() {
        if name.is_empty() {
            return Err(refused(1, None, UNNAMED));
        }
        // **Named by its place, never by its text**: the file's text is not
        // said back, as nowhere in this module.
        let Some(column) = table.column(name) else {
            return Err(refused(
                1,
                None,
                format!(
                    "The header's name {} is not a column of the table {}.",
                    place + 1,
                    table.name
                ),
            ));
        };
        if columns.iter().any(|c| c.name == column.name) {
            return Err(refused(1, Some(name), "is named twice in the header"));
        }
        columns.push(column);
    }
    if let Some(missing) = table.columns.iter().find(|c| {
        let named = columns.iter().any(|named| named.name == c.name);
        let approval = super::fixed::shape(&table.name).is_some()
            && super::fixed_rows::is_approval_column(&table.name, &c.name);
        !named && !approval
    }) {
        return Err(refused(
            1,
            Some(&missing.name),
            "is a column of the table the header does not name",
        ));
    }
    Ok(columns)
}

/// An `integer` cell: an optional minus and digits, within i64.
fn integer(cell: &str) -> Option<i64> {
    let digits = cell.strip_prefix('-').unwrap_or(cell);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    cell.parse().ok()
}

/// **A non-empty cell's value by its column's type**, or why not.
fn cell_value(column: &Column, cell: &str) -> Result<Value, String> {
    match column.column_type {
        ColumnType::Text => Ok(Value::String(cell.to_owned())),
        ColumnType::Integer => integer(cell)
            .map(Value::from)
            .ok_or_else(|| NOT_AN_INTEGER.to_owned()),
        ColumnType::Boolean => match cell {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            _ => Err(NOT_A_BOOLEAN.to_owned()),
        },
        ColumnType::Json => {
            let written = state_value::written(cell).map_err(str::to_owned)?;
            serde_json::from_str(written.spelling()).map_err(|_| state_value::NOT_JSON.to_owned())
        }
    }
}

/// **A table's rows from a CSV file's text**, in the file's order, or the
/// first refusal; `appended` where some named append names the table.
pub fn rows_from_csv(
    table: &Table,
    appended: bool,
    text: &str,
) -> Result<Vec<RowValue>, CsvRefused> {
    Ok(lined_rows_from_csv(table, appended, text)?
        .into_iter()
        .map(|(_, row)| row)
        .collect())
}

/// **A table's rows from a CSV file's text, each with the line its record
/// starts on**, or the first refusal.
pub fn lined_rows_from_csv(
    table: &Table,
    appended: bool,
    text: &str,
) -> Result<Vec<(usize, RowValue)>, CsvRefused> {
    if text.len() > CSV_BOUND {
        return Err(refused(1, None, TOO_LARGE));
    }
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut records = Records::new(body);
    let (_, header) = match records.next_record() {
        None => return Err(refused(1, None, NO_HEADER)),
        Some(header) => header?,
    };
    let columns = header_columns(table, &header)?;
    let mut rows: Vec<(usize, RowValue)> = Vec::new();
    let mut keys: HashMap<String, usize> = HashMap::new();
    while let Some(record) = records.next_record() {
        let (line, fields) = record?;
        if fields.len() != columns.len() {
            return Err(refused(
                line,
                None,
                format!(
                    "The record holds {} field{}; the header names {}.",
                    fields.len(),
                    if fields.len() == 1 { "" } else { "s" },
                    columns.len()
                ),
            ));
        }
        let mut object = Map::new();
        for (column, cell) in columns.iter().zip(fields) {
            if cell.is_empty() {
                continue;
            }
            let value =
                cell_value(column, &cell).map_err(|why| refused(line, Some(&column.name), why))?;
            object.insert(column.name.clone(), value);
        }
        let row = judge_object(table, &object)
            .and_then(|row| {
                super::fixed_rows::judge_saved(&table.name, appended, &object).map(|()| row)
            })
            .map_err(|r| CsvRefused {
                line,
                column: r.column,
                why: r.why,
            })?;
        if let Some(first) = keys.get(row.key()) {
            return Err(key_twice(line, &table.key, &format!("line {first} holds")));
        }
        keys.insert(row.key().to_owned(), line);
        rows.push((line, row));
    }
    if rows.is_empty() {
        return Err(refused(records.line.max(2), None, NO_ROWS));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema_file::parse;

    fn table() -> Table {
        let file = parse(
            br#"
[[table]]
name = "node"
key = "id"
[[table.column]]
name = "id"
type = "integer"
required = true
[[table.column]]
name = "label"
type = "text"
required = true
[[table.column]]
name = "done"
type = "boolean"
required = false
[[table.column]]
name = "tags"
type = "json"
required = false
"#,
        )
        .unwrap();
        file.tables[0].clone()
    }

    fn spellings(text: &str) -> Vec<String> {
        rows_from_csv(&table(), false, text)
            .unwrap_or_else(|r| panic!("{r}"))
            .iter()
            .map(|r| r.spelling().to_owned())
            .collect()
    }

    fn refusal(text: &str) -> (usize, Option<String>, String) {
        let r = rows_from_csv(&table(), false, text).expect_err(text);
        (r.line, r.column, r.why)
    }

    /// **The header names the columns in any order**, a byte order mark
    /// read past, CRLF or LF ending records, the last line break optional,
    /// each row spelled in the table's order.
    #[test]
    fn rows_are_read_in_any_column_order() {
        let want = [
            r#"{"id":1,"label":"one","done":true}"#,
            r#"{"id":2,"label":"two","tags":["a"]}"#,
        ];
        for text in [
            "label,id,done,tags\none,1,true,\ntwo,2,,\"[\"\"a\"\"]\"\n",
            "\u{feff}label,id,done,tags\r\none,1,true,\r\ntwo,2,,\"[\"\"a\"\"]\"",
            "tags,done,id,label\n,true,1,one\n\"[\"\"a\"\"]\",,2,two",
        ] {
            assert_eq!(spellings(text), want, "{text:?}");
        }
    }

    /// **Quoted fields hold commas, doubled quotes and line breaks**, and
    /// a quoted line break moves every later record's line.
    #[test]
    fn quoted_fields_and_their_line_breaks() {
        assert_eq!(
            spellings("id,label,done,tags\n1,\"a, \"\"b\"\"\nc\",,\n"),
            [r#"{"id":1,"label":"a, \"b\"\nc"}"#]
        );
        let lined = lined_rows_from_csv(
            &table(),
            false,
            "id,label,done,tags\n1,\"x\r\ny\nz\",,\n2,w,,\r\n3,\"\n\",,\n",
        )
        .unwrap();
        assert_eq!(
            lined.iter().map(|(line, _)| *line).collect::<Vec<_>>(),
            [2, 5, 6]
        );
        assert_eq!(
            refusal("id,label,done,tags\n1,\"a\nb\nc\",,\n2,x,,\nbad,y,,\n"),
            (6, Some("id".into()), NOT_AN_INTEGER.into())
        );
    }

    /// **The header names exactly the table's columns, each once**,
    /// refused at line 1 naming the column otherwise; a name that is no
    /// column is named by its place, its text never said back.
    ///
    /// Perturbation (measured 2026-12-14): name the unknown column by its
    /// text, and the refusal repeats it.
    #[test]
    fn the_header_is_judged_at_line_1() {
        let (_, _, why) = refusal("id,label,done,tags,other\n1,x,,,\n");
        assert!(why.contains("name 5 is not a column"), "{why}");
        assert!(!why.contains("other"), "{why}");
        for (text, column) in [
            ("id,label,done,tags,other\n1,x,,,\n", None),
            ("id,label,done,label\n1,x,,\n", Some("label")),
            ("id,label,done\n1,x,\n", Some("tags")),
            ("id,label,done,tags,\n1,x,,,\n", None),
        ] {
            let (line, named, _) = refusal(text);
            assert_eq!((line, named.as_deref()), (1, column), "{text:?}");
        }
    }

    /// **Each record holds as many fields as the header.**
    #[test]
    fn a_record_holds_the_headers_count() {
        let (line, column, why) = refusal("id,label,done,tags\n1,x,,\n2,y,\n");
        assert_eq!((line, column), (3, None));
        assert_eq!(why, "The record holds 3 fields; the header names 4.");
        assert_eq!(refusal("id,label,done,tags\n1,x,,,,\n").0, 2);
    }

    /// **An empty cell is absent**: a key or required column left empty
    /// is refused, an optional one left out.
    #[test]
    fn an_empty_cell_is_absent() {
        assert_eq!(
            spellings("id,label,done,tags\n1,x,,\n"),
            [r#"{"id":1,"label":"x"}"#]
        );
        for (text, column) in [
            ("id,label,done,tags\n,x,,\n", "id"),
            ("id,label,done,tags\n1,,,\n", "label"),
            ("id,label,done,tags\n1,\"\",,\n", "label"),
        ] {
            let (line, named, _) = refusal(text);
            assert_eq!((line, named.as_deref()), (2, Some(column)), "{text:?}");
        }
    }

    /// **Each type's cell**: an integer an optional minus and digits
    /// within i64, a boolean `true` or `false`, a JSON cell of the write
    /// grammar, its string quoted; text as is.
    #[test]
    fn each_type_reads_its_cell() {
        assert_eq!(
            spellings(
                "id,label,done,tags\n-9223372036854775808, spaced ,false,\"{\"\"b\"\":1,\"\"a\"\":\"\"s\"\"}\"\n9223372036854775807,1,,\"\"\"q\"\"\"\n"
            ),
            [
                r#"{"id":-9223372036854775808,"label":" spaced ","done":false,"tags":{"a":"s","b":1}}"#,
                r#"{"id":9223372036854775807,"label":"1","tags":"q"}"#,
            ]
        );
        for (cell, column) in [
            ("+1,x,,", "id"),
            ("1.0,x,,", "id"),
            ("-,x,,", "id"),
            ("9223372036854775808,x,,", "id"),
            ("1,x,True,", "done"),
            ("1,x,1,", "done"),
            ("1,x,,q", "tags"),
            ("1,x,,null", "tags"),
            ("1,x,,1.5", "tags"),
        ] {
            let text = format!("id,label,done,tags\n{cell}\n");
            let (line, named, _) = refusal(&text);
            assert_eq!((line, named.as_deref()), (2, Some(column)), "{cell}");
        }
    }

    /// **A key twice is refused at the second record's line**, naming the
    /// key column and not the value.
    #[test]
    fn a_key_twice_is_refused_at_the_second() {
        let (line, column, why) = refusal("id,label,done,tags\n1,a,,\n2,b,,\n1,c,,\n");
        assert_eq!((line, column.as_deref()), (4, Some("id")));
        assert_eq!(why, "holds the key line 2 holds");
    }

    /// **A two-column key held twice is named in the sentence**, no column
    /// holding it alone (CodeRabbit on #460).
    #[test]
    fn a_two_column_key_twice_is_named_as_the_key() {
        let file = parse(
            b"[[table]]\nname = \"pair\"\nkey = [\"verb\", \"kind\"]\n\
              [[table.column]]\nname = \"verb\"\ntype = \"text\"\nrequired = true\n\
              [[table.column]]\nname = \"kind\"\ntype = \"text\"\nrequired = true\n",
        )
        .unwrap();
        let r = rows_from_csv(
            &file.tables[0],
            false,
            "verb,kind\ngo,object\ngo,place\ngo,object\n",
        )
        .expect_err("a pair twice");
        assert_eq!((r.line, r.column), (4, None));
        assert_eq!(r.why, "holds the key (verb and kind) line 2 holds");
    }

    /// **An import of one of the fixed tables is judged by its checks**, and
    /// never carries an approval in.
    #[test]
    fn an_import_of_routes_is_judged_and_carries_no_approval() {
        let routes = crate::schema_file::fixed::shape("routes").unwrap().table();
        let head = "position,caller_kind,caller,loop";
        let ok = rows_from_csv(&routes, false, &format!("{head}\n0,uid,1001,main\n"));
        assert!(ok.is_ok(), "{:?}", ok.err());
        let empty = format!("{head},approved_by\n0,uid,1001,main,\n");
        assert!(
            rows_from_csv(&routes, false, &empty).is_ok(),
            "an empty approval cell"
        );
        for (text, column) in [
            (format!("{head}\n0,uid,4294967296,main\n"), "caller"),
            (format!("{head}\n0,user,1001,main\n"), "caller_kind"),
            (
                format!("{head},approved_by\n0,uid,1001,main,pe-0000000000000001\n"),
                "approved_by",
            ),
        ] {
            let r = rows_from_csv(&routes, false, &text).expect_err(column);
            assert_eq!((r.line, r.column.as_deref()), (2, Some(column)));
        }
    }

    /// **The file's own bounds**: over 1 MiB, no header, no row after it.
    #[test]
    fn the_files_bounds() {
        let large = format!("id,label,done,tags\n1,{},,\n", "x".repeat(CSV_BOUND));
        assert_eq!(refusal(&large), (1, None, TOO_LARGE.into()));
        assert_eq!(refusal(""), (1, None, NO_HEADER.into()));
        assert_eq!(refusal("\u{feff}"), (1, None, NO_HEADER.into()));
        assert_eq!(refusal("id,label,done,tags"), (2, None, NO_ROWS.into()));
        assert_eq!(refusal("id,label,done,tags\r\n"), (2, None, NO_ROWS.into()));
    }

    /// **The grammar's refusals**, each at the line its record starts on.
    #[test]
    fn the_grammar_refuses() {
        for (text, line, why) in [
            ("id,label,done,tags\n1,a\"b,,\n", 2, STRAY_QUOTE),
            ("id,label,done,tags\n1,\"ab\"c,,\n", 2, AFTER_QUOTE),
            ("id,label,done,tags\n1,x,,\n2,\"open\n,,\n", 3, UNCLOSED),
            ("id,label,done,tags\n1,x\r,,\n", 2, LONE_CR),
        ] {
            let (at, column, said) = refusal(text);
            assert_eq!((at, column, said.as_str()), (line, None, why), "{text:?}");
        }
    }

    /// **A row past the write grammar's bound is refused by the column
    /// rules**, naming its line.
    #[test]
    fn a_row_past_the_bound_is_refused() {
        let text = format!("id,label,done,tags\n1,x,,\n2,{},,\n", "y".repeat(61_440));
        let (line, _, why) = refusal(&text);
        assert_eq!(line, 3);
        assert_eq!(why, state_value::TOO_LONG);
    }

    /// **Blank lines after the last record are no records**, which an
    /// editor or a spreadsheet often leaves; one between records still is.
    ///
    /// Perturbation (measured 2026-12-14): stop at the file's end alone, and
    /// the trailing blank line is refused as a record.
    #[test]
    fn trailing_blank_lines_are_no_records() {
        let rows = rows_from_csv(&table(), false, "id,label,done,tags\n1,x,,\n\n\r\n\n").unwrap();
        assert_eq!(rows.len(), 1);
        let (line, _, _) = refusal("id,label,done,tags\n1,x,,\n\n2,y,,\n");
        assert_eq!(line, 3);
    }
}

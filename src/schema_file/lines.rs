//! conforms: web-a-schema-template-is-kept-as-numbered-versions
//!
//! **The line a refusal names** (Spec 6.4): a [`super::Refused`]'s field,
//! a dotted path such as `table.0.column.1.type`, mapped to the 1-based
//! line of the source text that holds it, so the whole-file editor says
//! which line fails. The text is read again by `toml`'s spanned document
//! (`toml::de::DeTable`), never by a parse of this module's own.
//!
//! The path is followed as far as the text holds it: a member present is
//! named at its key, a list's item at the item, and a member absent (a
//! `MissingField`) at the nearest part above it that the text holds, which
//! is the table the member is missing from. A text that is not TOML names
//! the line its parse error points at, and a whole-file refusal line 1.

use std::ops::Range;

use toml::Spanned;
use toml::de::{DeTable, DeValue};

/// **The 1-based line holding `field`** in `source`, as described above.
pub fn line_of(source: &str, field: &str) -> usize {
    let document = match DeTable::parse(source) {
        Ok(document) => document,
        Err(e) => return e.span().map_or(1, |span| line_at(source, span.start)),
    };
    if field.is_empty() {
        return 1;
    }
    let mut at: Option<Range<usize>> = None;
    let mut here = Node::Table(document.get_ref());
    // **A quoted key may hold a dot** (`"a.b" = 1`), which the path joins
    // as `a.b`: at a table, the longest run of the path's parts that names a
    // key is taken first, so such a key is found at its own line.
    let parts: Vec<&str> = field.split('.').collect();
    let mut i = 0;
    while i < parts.len() {
        let next = match here {
            Node::Table(table) => (1..=parts.len() - i).rev().find_map(|run| {
                let name = parts[i..i + run].join(".");
                table
                    .iter()
                    .find(|(key, _)| key.get_ref().as_ref() == name)
                    .map(|(key, value)| (run, key.span(), value))
            }),
            Node::Array(items) => parts[i]
                .parse::<usize>()
                .ok()
                .and_then(|n| items.get(n))
                .map(|item| (1, item.span(), item)),
            Node::Leaf => None,
        };
        let Some((run, span, value)) = next else {
            break;
        };
        i += run;
        at = Some(span);
        here = Node::of(value);
    }
    at.map_or(1, |span| line_at(source, span.start))
}

/// Where the path stands while it is followed.
enum Node<'a, 'i> {
    Table(&'a DeTable<'i>),
    Array(&'a [Spanned<DeValue<'i>>]),
    Leaf,
}

impl<'a, 'i> Node<'a, 'i> {
    fn of(value: &'a Spanned<DeValue<'i>>) -> Node<'a, 'i> {
        match value.get_ref() {
            DeValue::Table(table) => Node::Table(table),
            DeValue::Array(items) => Node::Array(items),
            _ => Node::Leaf,
        }
    }
}

/// The 1-based line of byte `offset` in `source`.
fn line_at(source: &str, offset: usize) -> usize {
    let end = offset.min(source.len());
    source.as_bytes()[..end]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
        + 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema_file::{TEMPLATE_1, parse};

    /// The line of `source` whose text starts `with`, counted from 1.
    fn line_starting(source: &str, with: &str, nth: usize) -> usize {
        source
            .lines()
            .enumerate()
            .filter(|(_, l)| l.trim_start().starts_with(with))
            .nth(nth)
            .map(|(n, _)| n + 1)
            .unwrap_or_else(|| panic!("no line starts {with:?}"))
    }

    #[test]
    fn a_member_present_is_named_at_its_line() {
        // Template 1's second column's type, and the first query's sql.
        assert_eq!(
            line_of(TEMPLATE_1, "table.0.column.1.type"),
            line_starting(TEMPLATE_1, "type = \"json\"", 0)
        );
        assert_eq!(
            line_of(TEMPLATE_1, "query.0.sql"),
            line_starting(TEMPLATE_1, "sql =", 0)
        );
        assert_eq!(
            line_of(TEMPLATE_1, "table.0.key"),
            line_starting(TEMPLATE_1, "key = \"key\"", 0)
        );
        assert_eq!(
            line_of(TEMPLATE_1, "election.keys.1.kind"),
            line_starting(TEMPLATE_1, "{ kind = \"message.assistant\"", 0)
        );
        assert_eq!(line_of(TEMPLATE_1, "about"), 1);
    }

    /// Each refusal the parse gives names the line of the member it names.
    #[test]
    fn a_refusal_names_the_line_that_fails() {
        let bad_type = TEMPLATE_1.replacen("type = \"json\"", "type = \"float\"", 1);
        let refused = parse(bad_type.as_bytes()).unwrap_err();
        assert_eq!(refused.field, "table.0.column.1.type");
        assert_eq!(
            line_of(&bad_type, &refused.field),
            line_starting(&bad_type, "type = \"float\"", 0)
        );

        let unknown = TEMPLATE_1.replacen(
            "about = \"The value under one key.\"",
            "about = \"The value under one key.\"\nlimit = 3",
            1,
        );
        let refused = parse(unknown.as_bytes()).unwrap_err();
        assert_eq!(refused.field, "query.0.limit");
        assert_eq!(
            line_of(&unknown, &refused.field),
            line_starting(&unknown, "limit = 3", 0)
        );

        let bad_kind = TEMPLATE_1.replacen("message.assistant", "message.nobody", 1);
        let refused = parse(bad_kind.as_bytes()).unwrap_err();
        assert_eq!(refused.field, "election.keys.1.kind");
        assert_eq!(
            line_of(&bad_kind, &refused.field),
            line_starting(&bad_kind, "{ kind = \"message.nobody\"", 0)
        );
    }

    /// A member absent names the table it is missing from.
    #[test]
    fn a_member_missing_names_its_table() {
        let text = "about = \"x\"\n\n[[table]]\nname = \"t\"\nkey = \"k\"\n\n[[table.column]]\nname = \"k\"\ntype = \"text\"\nrequired = true\n\n[[table.column]]\nname = \"v\"\ntype = \"text\"\n";
        let refused = parse(text.as_bytes()).unwrap_err();
        assert_eq!(refused.field, "table.0.column.1.required");
        let line = line_of(text, &refused.field);
        // The second column's lines: its header, its name or its type.
        let header = line_starting(text, "[[table.column]]", 1);
        assert!(
            (header..=header + 2).contains(&line),
            "line {line}, the column's header at {header}"
        );
    }

    /// A text that is not TOML names its error's line; a whole-file
    /// refusal line 1.
    #[test]
    fn a_text_not_toml_names_its_errors_line() {
        let text = "about = \"x\"\n\n[[table]]\nname = \"t\nkey = \"k\"\n";
        assert!(parse(text.as_bytes()).is_err());
        assert_eq!(line_of(text, ""), 4);
        assert_eq!(line_of(TEMPLATE_1, ""), 1);
    }

    /// **A quoted key holding a dot is found at its own line**, not at the
    /// part of the path above it.
    ///
    /// Perturbation (measured 2026-12-14): follow the path one part at a
    /// time, and the key is named at line 1.
    #[test]
    fn a_quoted_key_holding_a_dot_is_found() {
        let source = format!("{TEMPLATE_1}\"a.b\" = 1\n");
        let refused = parse(source.as_bytes()).unwrap_err();
        assert!(refused.field.ends_with(".a.b"), "{refused:?}");
        assert_eq!(line_of(&source, &refused.field), source.lines().count());
    }
}

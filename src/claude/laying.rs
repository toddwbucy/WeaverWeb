//! conforms: web-the-prepared-state-is-kept-in-weaver-web
//!
//! **The prepared state laid for a turn** (Spec 6.4, Prepare state child
//! 4; the Planner's answer of 2026-12-11). Before a turn's `send`, the
//! server lays each live entry's file in the agent's folder's `state/`
//! through `lay_state` asks: every ask names the whole set of live entries
//! and carries the files that fit under the service's line bound, so no ask
//! is the last of a laying, one repeated leaves the same folder, and a
//! retired entry's file goes at the first.

use super::asks::{Ask, StateFile};
use super::service::REQUEST_BOUND;

/// **One entry's file**, as Claude Code reads it under `state/`: a JSON
/// object of the entry's identity, key, sentence and shape, the head's
/// version (0 where none is saved), and the head's value in its compact
/// spelling, `null` where none is saved; one line.
pub fn file_text(
    entry: &str,
    key: &str,
    sentence: &str,
    shape: &str,
    version: i64,
    value: Option<&str>,
) -> String {
    let s = |text: &str| serde_json::Value::String(text.to_owned()).to_string();
    format!(
        "{{\"entry\":{},\"key\":{},\"sentence\":{},\"shape\":{},\"version\":{version},\"value\":{}}}\n",
        s(entry),
        s(key),
        s(sentence),
        s(shape),
        value.unwrap_or("null")
    )
}

/// The bytes one head adds to an ask's line: its JSON and a comma.
fn head_bytes(head: &StateFile) -> usize {
    serde_json::to_vec(head).map_or(usize::MAX / 4, |json| json.len() + 1)
}

/// **The asks of one laying**: each names `live` whole and carries the
/// files that fit, in order, its line (newline included) within the
/// service's request bound; at least one ask, so a laying of no file still
/// removes what stands.
pub fn asks(agent: &str, live: &[String], files: Vec<StateFile>) -> Vec<Ask> {
    asks_within(agent, live, files, REQUEST_BOUND)
}

/// [`asks`] under `bound`, which a test sets small.
pub(crate) fn asks_within(
    agent: &str,
    live: &[String],
    files: Vec<StateFile>,
    bound: usize,
) -> Vec<Ask> {
    let ask = |heads: Vec<StateFile>| Ask::LayState {
        agent: agent.to_owned(),
        live: live.to_vec(),
        heads,
    };
    let empty = serde_json::to_vec(&ask(Vec::new())).map_or(0, |line| line.len() + 1);
    let mut asks = Vec::new();
    let mut heads = Vec::new();
    let mut used = empty;
    for file in files {
        let bytes = head_bytes(&file);
        if !heads.is_empty() && used + bytes > bound {
            asks.push(ask(std::mem::take(&mut heads)));
            used = empty;
        }
        used += bytes;
        heads.push(file);
    }
    asks.push(ask(heads));
    asks
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A laying splits over asks under the line bound**, each naming the
    /// live set whole, every file in exactly one, in order, each line
    /// within the bound; a laying of no file is one ask.
    ///
    /// Perturbation (measured 2026-12-11): name in each ask only the
    /// entries it carries, and the second ask's live set misses the first's.
    #[test]
    fn a_laying_splits_under_the_bound_each_ask_naming_every_live_entry() {
        let live: Vec<String> = (0..5).map(|n| format!("se-{n:016x}")).collect();
        let files: Vec<StateFile> = live
            .iter()
            .map(|entry| StateFile {
                entry: entry.clone(),
                text: file_text(
                    entry,
                    "k",
                    "s",
                    "text",
                    1,
                    Some(&format!("\"{}\"", "v".repeat(300))),
                ),
            })
            .collect();
        let bound = 1200;
        let asks = asks_within("ag-0123456789abcdef", &live, files.clone(), bound);
        assert!(asks.len() > 1, "{}", asks.len());
        let mut carried = Vec::new();
        for ask in &asks {
            let line = serde_json::to_vec(ask).unwrap().len() + 1;
            assert!(line <= bound, "{line}");
            let Ask::LayState {
                live: named, heads, ..
            } = ask
            else {
                panic!("a laying")
            };
            assert_eq!(named, &live);
            carried.extend(heads.iter().cloned());
        }
        assert_eq!(carried, files);
        let one = asks_within("ag-0123456789abcdef", &live, Vec::new(), bound);
        assert!(matches!(&one[..], [Ask::LayState { heads, .. }] if heads.is_empty()));
    }

    /// **An entry's file is one line of JSON** holding its value as
    /// spelled, `null` and version 0 where none is saved.
    #[test]
    fn an_entrys_file_holds_its_value_as_spelled() {
        let text = file_text(
            "se-0123456789abcdef",
            "plan\"",
            "What it holds.",
            "object",
            3,
            Some("{\"b\":1,\"a\":2}"),
        );
        assert_eq!(
            text,
            "{\"entry\":\"se-0123456789abcdef\",\"key\":\"plan\\\"\",\"sentence\":\"What it holds.\",\"shape\":\"object\",\"version\":3,\"value\":{\"b\":1,\"a\":2}}\n"
        );
        let none = file_text("se-0123456789abcdef", "k", "s", "text", 0, None);
        assert!(none.ends_with("\"version\":0,\"value\":null}\n"), "{none}");
    }
}

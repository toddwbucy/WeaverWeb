//! conforms: web-the-same-objects-in-the-same-order-assemble-the-same-bytes
//! conforms: web-a-board-ends-in-exactly-one-object-reaching-turn
//! conforms: web-an-assembly-names-the-passed-objects-that-made-it
//!
//! **The assembler, and its record** (Spec 6.3; the checkpoint's act C3).
//!
//! [`assemble`] builds the one loop file from an ordered list of object
//! versions in a fixed template, so the same objects in the same order
//! give the same bytes. It puts objects in order and writes no logic: the
//! file is its docstring (each object version's name, number, identity
//! and hash, in order), the three imports, every object's Python as saved,
//! and an `on_turn` that calls each object's function in order and stops
//! once the pass has ended (`board.ended`). It never edits an object's
//! text. Before it writes, it checks what the file needs of each object:
//! its card, its Python's top level (the imports and its one function,
//! the loop contract's grammar for a file that holds many), its asks
//! against its legs ([`super::loop_object::scan`]), and the board's one
//! end rule ([`end_rule`]).
//!
//! [`Store::save_assembled`] saves the file as the agent's next version
//! (`agent_loop`) and, in the same transaction, its record
//! (`loop_assembly`, migration `0048`), naming the file's sha256 and every
//! object version, in order. The record's trigger refuses an object
//! version with no passed test against its own files, so the save is
//! refused with it.

use super::loop_object::{Card, LoopObject, Refused, check_name, scan};
use super::loop_text::{Saved, WIRE_FILE_MOST, action};
use crate::store::{AgentId, Store};

/// The most objects one file calls.
pub const OBJECTS_MOST: usize = 64;

/// The imports a file may hold, by the loop contract's grammar (its
/// section 7), each whole.
pub const IMPORTS: [&str; 3] = ["import json", "import re", "import weaver_board"];

fn refused<T>(why: impl Into<String>) -> Result<T, Refused> {
    Err(Refused(why.into()))
}

/// **The board's end rule, in one place** (Spec 6.3): on today's seam,
/// version 1 of the loop contract (`weaver-loop/1`), exactly one object
/// reaches `turn`, an object reaching it where one of its legs names that
/// ask. Under the loop contract's version 2 this one function becomes:
/// every pass reaches `end` or `refuse`.
pub fn end_rule(objects: &[(&str, &Card)]) -> Result<(), Refused> {
    let reaching: Vec<&str> = objects
        .iter()
        .filter(|(_, card)| card.reaches_turn())
        .map(|(name, _)| *name)
        .collect();
    match reaching.as_slice() {
        [_] => Ok(()),
        [] => refused(
            "No object reaches turn: on today's seam exactly one object ends the pass with the turn.",
        ),
        many => refused(format!(
            "More than one object reaches turn ({}): on today's seam exactly one does.",
            many.join(", ")
        )),
    }
}

/// **An object's Python, at its top level, holds only the imports and its
/// one function** (the loop contract's grammar, section 7, for a file that
/// holds many objects): each line that is not blank, not indented and not
/// a comment is one of [`IMPORTS`] or the function's `def` line, once. An
/// object's constants and helpers live inside its function, so two objects
/// cannot collide on a name and no object holds a second docstring. A
/// string whose continuation lines are not indented reads as top level and
/// is refused; the check reads lines, not Python.
pub fn top_level(name: &str, python: &str) -> Result<(), Refused> {
    let def = format!("def {name}(board, text):");
    let mut defined = false;
    for line in python.lines() {
        if line.is_empty() || line.starts_with([' ', '\t', '#']) {
            continue;
        }
        if IMPORTS.contains(&line) {
            continue;
        }
        if line == def && !defined {
            defined = true;
            continue;
        }
        return refused(format!(
            "The object {name}'s Python holds `{}` at its top level; an object holds only the imports import json, import re and import weaver_board and its one function, with its constants inside it.",
            line.chars().take(80).collect::<String>()
        ));
    }
    if !defined {
        return refused(format!(
            "The object {name}'s Python does not define {def} at a line's start."
        ));
    }
    Ok(())
}

/// **The one loop file, from an ordered list of object versions**, or the
/// first reason it cannot be built. The same list gives the same bytes.
pub fn assemble(objects: &[LoopObject]) -> Result<String, Refused> {
    if objects.is_empty() || objects.len() > OBJECTS_MOST {
        return refused(format!(
            "A loop is assembled from 1 to {OBJECTS_MOST} objects; {} were given.",
            objects.len()
        ));
    }
    let mut names = std::collections::BTreeSet::new();
    for object in objects {
        if !names.insert(object.name.as_str()) {
            return refused(format!(
                "The object {} is named twice; a loop calls each object once.",
                object.name
            ));
        }
        // **The name rule again**, for a version stored before a name
        // was reserved: one object's name never hides another's call.
        check_name(&object.name)?;
        object.card.check()?;
        top_level(&object.name, &object.python)?;
        scan(&object.name, &object.python, &object.card)?;
    }
    let cards: Vec<(&str, &Card)> = objects.iter().map(|o| (o.name.as_str(), &o.card)).collect();
    end_rule(&cards)?;

    let mut file = format!(
        "\"\"\"Assembled by Weaver Web from {} object{}, called in this order:\n",
        objects.len(),
        if objects.len() == 1 { "" } else { "s" }
    );
    for (n, o) in objects.iter().enumerate() {
        file.push_str(&format!(
            "{}. {} version {} {} sha256 {}\n",
            n + 1,
            o.name,
            o.version,
            o.object_id,
            o.sha256
        ));
    }
    file.push_str("\"\"\"\n");
    for import in IMPORTS {
        file.push_str(import);
        file.push('\n');
    }
    for o in objects {
        file.push_str("\n\n");
        file.push_str(&o.python);
        if !o.python.ends_with('\n') {
            file.push('\n');
        }
    }
    file.push_str("\n\ndef on_turn(board, text):\n");
    for (n, o) in objects.iter().enumerate() {
        if n > 0 {
            file.push_str("    if board.ended:\n        return\n");
        }
        file.push_str(&format!("    {}(board, text)\n", o.name));
    }
    if file.len() > WIRE_FILE_MOST {
        return refused(format!(
            "The assembled file is {} bytes; a wire file is at most {WIRE_FILE_MOST}.",
            file.len()
        ));
    }
    Ok(file)
}

/// **The object versions a file was assembled from, said**: each its
/// name, number and identity, in calling order.
pub fn assembled_said(objects: &[(String, String, i32)]) -> String {
    let parts: Vec<String> = objects
        .iter()
        .map(|(id, name, version)| format!("{name} version {version} ({id})"))
        .collect();
    format!("Assembled from {}.", parts.join(", "))
}

/// **An assembled save's audit action**: a save's, and the object versions
/// that made it, in order, never a text.
pub fn assembled_action(sha256: &str, bytes: usize, objects: &[String]) -> String {
    format!(
        "{} assembled from {}",
        action(sha256, bytes),
        objects.join(" ")
    )
}

impl Store {
    /// **An assembled file saved as the agent's next version, with its
    /// record** (migration `0048`): the loop save's transaction, its
    /// session, grant and head checks and its outcome, with the record
    /// inserted beside the version before the commit. A record the trigger
    /// refuses, an object version with no passed test among them, fails the
    /// whole save.
    #[allow(clippy::too_many_arguments)]
    pub async fn save_assembled(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        read: i32,
        loop_id: &str,
        text: &str,
        objects: &[String],
        first: &str,
    ) -> anyhow::Result<Saved> {
        self.save_version(
            session_id,
            person,
            agent,
            read,
            loop_id,
            text,
            first,
            Some(objects),
        )
        .await
    }

    /// **The object versions an agent's file of this digest was assembled
    /// from**, in calling order, each its identity, name and number: what
    /// the page says of the loop that ran (Spec 6.3). None where no
    /// assembly of the agent's has that digest.
    pub async fn assembled_from(
        &self,
        agent: &AgentId,
        sha256: &str,
    ) -> anyhow::Result<Option<Vec<(String, String, i32)>>> {
        let objects: Option<Vec<String>> = sqlx::query_scalar(
            "SELECT objects FROM loop_assembly WHERE agent_id = $1 AND sha256 = $2 \
             ORDER BY assembled_at DESC, loop_id DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .bind(sha256)
        .fetch_optional(&self.pool)
        .await?;
        let Some(objects) = objects else {
            return Ok(None);
        };
        let rows: Vec<(String, String, i32)> = sqlx::query_as(
            "SELECT o.object_id, o.name, o.version FROM unnest($1::text[]) WITH ORDINALITY AS l(id, n) \
             JOIN loop_object o ON o.object_id = l.id AND o.agent_id = $2 ORDER BY l.n",
        )
        .bind(&objects)
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(Some(rows))
    }

    /// **The record of an assembled version**: the file's sha256 and its
    /// object versions in order, none where the version was saved as text.
    pub async fn assembly_of(
        &self,
        loop_id: &str,
    ) -> anyhow::Result<Option<(String, Vec<String>)>> {
        let row: Option<(String, Vec<String>)> =
            sqlx::query_as("SELECT sha256, objects FROM loop_assembly WHERE loop_id = $1")
                .bind(loop_id)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::loop_object::{Leg, Symbol};

    fn card(ask: &str) -> Card {
        Card {
            symbol: Symbol::Process,
            from: "gate".into(),
            to: "decoder".into(),
            legs: vec![Leg {
                when: "always".into(),
                verb: "ask".into(),
                noun: ask.into(),
                ask: ask.into(),
                keeps: "none".into(),
            }],
        }
    }

    fn object(n: u8, name: &str, ask: &str, body: &str) -> LoopObject {
        let python = format!("def {name}(board, text):\n{body}");
        LoopObject {
            object_id: format!("ob-{:016x}", n),
            name: name.into(),
            version: 1,
            card: card(ask),
            card_sha256: String::new(),
            python,
            python_sha256: String::new(),
            test: String::new(),
            test_sha256: String::new(),
            prompt_sha256: None,
            sha256: format!("{:064x}", n),
            saved_by: "bea".into(),
            saved_at: chrono::Utc::now(),
        }
    }

    fn room() -> LoopObject {
        object(1, "check_room", "fullness", "    board.fullness()\n")
    }

    fn put() -> LoopObject {
        object(2, "put_turn", "turn", "    board.turn([])\n")
    }

    /// **The same objects in the same order give the same bytes**, in the
    /// fixed template: the docstring naming each version's hash in order,
    /// the three imports, each object's Python as saved, and an `on_turn`
    /// that stops calling once the pass has ended.
    ///
    /// Perturbation: leave the object versions' hashes out of the
    /// docstring, and two lists differing only in a keeps entry give the
    /// same bytes.
    #[test]
    fn the_same_objects_in_the_same_order_give_the_same_bytes() {
        let file = assemble(&[room(), put()]).unwrap();
        assert_eq!(file, assemble(&[room(), put()]).unwrap());
        let mut kept = put();
        kept.sha256 = format!("{:064x}", 3);
        kept.card.legs[0].keeps = "the turn's text".into();
        assert_ne!(
            assemble(&[room(), kept]).unwrap(),
            file,
            "a keeps entry alone changes the file"
        );
        let expected = format!(
            "\"\"\"Assembled by Weaver Web from 2 objects, called in this order:\n\
             1. check_room version 1 ob-0000000000000001 sha256 {:064x}\n\
             2. put_turn version 1 ob-0000000000000002 sha256 {:064x}\n\
             \"\"\"\n\
             import json\nimport re\nimport weaver_board\n\
             \n\ndef check_room(board, text):\n    board.fullness()\n\
             \n\ndef put_turn(board, text):\n    board.turn([])\n\
             \n\ndef on_turn(board, text):\n    check_room(board, text)\n    if board.ended:\n        return\n    put_turn(board, text)\n",
            1, 2
        );
        assert_eq!(file, expected);
        assert_ne!(
            assemble(&[put(), room()]).unwrap(),
            file,
            "order is the file's"
        );
    }

    /// **A board ends in exactly one object reaching turn** on today's
    /// seam: none, or two, is refused, in one function.
    ///
    /// Perturbation: let the end rule take any count of objects reaching
    /// turn above zero, and two objects reaching it assemble.
    #[test]
    fn a_board_ends_in_exactly_one_object_reaching_turn() {
        assert!(assemble(&[room(), put()]).is_ok());
        let none = assemble(&[room()]).unwrap_err().0;
        assert!(none.starts_with("No object reaches turn"), "{none}");
        let again = object(3, "put_again", "turn", "    board.turn([])\n");
        let two = assemble(&[put(), again]).unwrap_err().0;
        assert!(
            two.contains("More than one object reaches turn (put_turn, put_again)"),
            "{two}"
        );
    }

    /// **An object's Python, at its top level, is its imports and its one
    /// function**, its asks its legs, and a list names each object once.
    ///
    /// Perturbation: skip the top-level check, and an object holding a
    /// constant at its top level assembles.
    #[test]
    fn what_the_file_needs_of_each_object_is_checked() {
        let mut constant = put();
        constant.python = format!("LIMIT = 3\n\n{}", constant.python);
        let mut helper = put();
        helper.python.push_str("\n\ndef helper():\n    pass\n");
        let mut docstring = put();
        docstring.python = format!("\"\"\"An object.\"\"\"\n{}", docstring.python);
        let mut alien = put();
        alien.python = format!("import os\n{}", alien.python);
        let mut imports = put();
        imports.python = format!(
            "import weaver_board\nimport json\n\n# a note\n{}",
            imports.python
        );
        assert!(assemble(&[room(), imports]).is_ok());
        for (bad, why) in [
            (constant, "a constant at the top level"),
            (helper, "a second function"),
            (docstring, "a docstring"),
            (alien, "another import"),
        ] {
            let refused = assemble(&[room(), bad]).unwrap_err().0;
            assert!(refused.contains("at its top level"), "{why}: {refused}");
        }
        let mut unlegged = put();
        unlegged.python.push_str("    board.shape()\n");
        assert!(
            assemble(&[room(), unlegged]).is_err(),
            "an ask no leg names"
        );
        assert!(assemble(&[room(), room(), put()]).is_err(), "named twice");
        assert!(assemble(&[]).is_err());
    }

    /// **An object named after a builtin never reaches the file**: an
    /// object `len` reading the room, and a `put_turn` that calls the
    /// builtin `len(text)`, each pass alone; assembled together, `len` would
    /// rebind the builtin for `put_turn`, whose call would then lack its
    /// `text`. The pair is refused, naming the builtin, whatever was stored.
    ///
    /// Perturbation: drop the name rule from the assembler, and the pair
    /// assembles.
    #[test]
    fn an_object_named_after_a_builtin_is_not_assembled() {
        let shadow = object(3, "len", "fullness", "    board.fullness()\n");
        let counts = object(
            2,
            "put_turn",
            "turn",
            "    if len(text) > 0:\n        board.turn([])\n",
        );
        assert!(assemble(std::slice::from_ref(&counts)).is_ok());
        let refused = assemble(&[shadow, counts]).unwrap_err().0;
        assert!(refused.contains("len is a Python builtin"), "{refused}");
    }
}

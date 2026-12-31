//! conforms: web-a-fork-stands-beside-the-turn-it-left
//!
//! **The words of a message that another one does not have** (Spec 6.7), so
//! that a person sees what was changed before a fork. The order of the words
//! counts, and the spaces between them do not.

use std::collections::HashSet;

/// The most that is held against each other word by word, two texts of about
/// 2000 words: past it a word is told as changed where the other text has it
/// nowhere.
const MOST: usize = 4_000_000;

/// **`new` in its parts, and whether each is not in `old`**, in their order and
/// with nothing left out.
pub(super) fn changed(old: &str, new: &str) -> Vec<(String, bool)> {
    let pieces = pieces(new);
    let words = |of: &[&str]| -> Vec<String> {
        let of = of.iter().filter(|piece| !blank(piece));
        of.map(|piece| (*piece).to_owned()).collect()
    };
    let (old, now) = (words(&self::pieces(old)), words(&pieces));
    let mut fresh = fresh(&old, &now).into_iter();
    let mut marked: Vec<Option<bool>> = pieces
        .iter()
        .map(|piece| (!blank(piece)).then(|| fresh.next().unwrap_or_default()))
        .collect();
    // A space is changed where the words on both its sides are.
    for n in 0..marked.len() {
        let beside = |at: Option<usize>| at.and_then(|at| marked.get(at).copied().flatten());
        if marked[n].is_none() {
            let both = [beside(n.checked_sub(1)), beside(Some(n + 1))];
            marked[n] = Some(both == [Some(true); 2]);
        }
    }
    let mut parts: Vec<(String, bool)> = Vec::new();
    for (piece, is) in pieces.into_iter().zip(marked) {
        let is = is.unwrap_or_default();
        match parts.last_mut() {
            Some((text, of)) if *of == is => text.push_str(piece),
            _ => parts.push((piece.to_owned(), is)),
        }
    }
    parts
}

fn blank(piece: &str) -> bool {
    piece.chars().all(char::is_whitespace)
}

/// `text` cut into words, the blanks between them, and each other sign alone.
fn pieces(text: &str) -> Vec<&str> {
    #[derive(PartialEq)]
    enum Of {
        Word,
        Blank,
        Sign,
    }
    let of = |c: char| match c {
        c if c.is_whitespace() => Of::Blank,
        c if c.is_alphanumeric() || c == '\'' || c == '_' => Of::Word,
        _ => Of::Sign,
    };
    let mut cut = Vec::new();
    let (mut from, mut last) = (0, None);
    for (at, c) in text.char_indices() {
        let kind = of(c);
        if at > from && (kind == Of::Sign || last.as_ref() != Some(&kind)) {
            cut.push(&text[from..at]);
            from = at;
        }
        last = Some(kind);
    }
    if from < text.len() {
        cut.push(&text[from..]);
    }
    cut
}

/// Which words of `new` are in no longest run of words that both have.
fn fresh(old: &[String], new: &[String]) -> Vec<bool> {
    let same = |(a, b): &(&String, &String)| a == b;
    let head = old.iter().zip(new).take_while(same).count();
    let (old, rest) = (&old[head..], &new[head..]);
    let tail = old.iter().rev().zip(rest.iter().rev());
    let tail = tail.take_while(same).count();
    let (old, middle) = (&old[..old.len() - tail], &rest[..rest.len() - tail]);
    let mut fresh = vec![false; new.len()];
    let of_middle = &mut fresh[head..head + middle.len()];
    let wide = middle.len() + 1;
    if (old.len() + 1).saturating_mul(wide) > MOST {
        let has: HashSet<&String> = old.iter().collect();
        for (is, word) in of_middle.iter_mut().zip(middle) {
            *is = !has.contains(word);
        }
        return fresh;
    }
    // The length of the longest run that both have from each two places on.
    let mut longest = vec![0u32; (old.len() + 1) * wide];
    for a in (0..old.len()).rev() {
        for b in (0..middle.len()).rev() {
            longest[a * wide + b] = match old[a] == middle[b] {
                true => longest[(a + 1) * wide + b + 1] + 1,
                false => longest[(a + 1) * wide + b].max(longest[a * wide + b + 1]),
            };
        }
    }
    let (mut a, mut b) = (0, 0);
    while b < middle.len() {
        if a < old.len() && old[a] == middle[b] {
            (a, b) = (a + 1, b + 1);
        } else if a < old.len() && longest[(a + 1) * wide + b] >= longest[a * wide + b + 1] {
            a += 1;
        } else {
            of_middle[b] = true;
            b += 1;
        }
    }
    fresh
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `new` with its changed parts in brackets.
    fn told(old: &str, new: &str) -> String {
        let parts = changed(old, new);
        let whole: String = parts.iter().map(|(text, _)| text.as_str()).collect();
        assert_eq!(whole, new, "nothing is left out");
        let of = |(text, is): &(String, bool)| match is {
            true => format!("[{text}]"),
            false => text.clone(),
        };
        parts.iter().map(of).collect()
    }

    /// **What was changed is what is told as changed**, and no more.
    ///
    /// Perturbations: tell a space between two changed words as unchanged;
    /// leave the tail out of what both have; or take the first word that fits
    /// for the longest run.
    #[test]
    fn the_changed_words_are_told_and_no_others() {
        let was = "Write me a planting plan for the whole year.";
        for (new, said) in [
            (was, was),
            (
                "Write me a planting plan for spring alone, one line for each month.",
                "Write me a planting plan for [spring alone, one line for each month].",
            ),
            (
                "Write me a short plan for the whole year.",
                "Write me a [short] plan for the whole year.",
            ),
            (
                "Please write a planting plan\nfor the whole  year!",
                "[Please write] a planting plan\nfor the whole  year[!]",
            ),
            ("Write me a plan.", "Write me a plan."),
            ("", ""),
        ] {
            assert_eq!(told(was, new), said);
        }
        assert_eq!(told("a b c d", "c x a b c d"), "[c x] a b c d");
        assert_eq!(told("a b c d", "c x a b c d e"), "[c x] a b c d [e]");
        assert_eq!(told("", "all new"), "[all new]");
        assert_eq!(
            told("caf\u{e9} noir", "caf\u{e9} au lait"),
            "caf\u{e9} [au lait]"
        );
    }

    /// Two long texts with nothing in common are told whole, and soon, and of
    /// two that have most in common the same words are not told as changed.
    #[test]
    fn a_long_text_is_told_whole() {
        let text = |word: &str| format!("start {}end", format!("{word} ").repeat(9_000));
        let parts = changed(&text("a"), &text("b"));
        assert_eq!(parts.len(), 3);
        assert_eq!(
            (parts[0].0.as_str(), parts[2].0.as_str()),
            ("start ", " end")
        );
        for words in [700, 5_000] {
            let text = |a: &str, b: &str| {
                let same: String = (0..words).map(|n| format!("w{n} ")).collect();
                format!("start {a} {same}{b} end")
            };
            let parts = changed(&text("a", "c"), &text("b", "d"));
            let new = parts.iter().filter(|(_, is)| *is);
            let new: Vec<&str> = new.map(|(text, _)| text.as_str()).collect();
            assert_eq!(new, ["b", "d"], "{words} words");
        }
    }
}

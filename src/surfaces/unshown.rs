//! conforms: web-a-loops-text-says-the-characters-that-do-not-show
//!
//! **The characters of a text that do not show** (Spec 6.5): a person reads
//! a loop's text on the page before they save it or install it, and a
//! character the browser draws nothing for is one they cannot read there.
//! The text is never changed and nothing is refused for it: one line counts
//! them and names the first and its line. A staged request's text, the loop
//! editor and the two pages that answer a read of a laid loop say it by this
//! one function.

/// **Whether the browser draws nothing for `c`**: a control character other
/// than tab, line feed and carriage return, or one of Unicode's default
/// ignorable code points (`DerivedCoreProperties.txt`), which hold the
/// zero-width characters, the direction-changing ones, the variation
/// selectors and the tag characters.
fn does_not_show(c: char) -> bool {
    if c.is_control() {
        return !matches!(c, '\t' | '\n' | '\r');
    }
    matches!(
        u32::from(c),
        0xAD | 0x34F
            | 0x61C
            | 0x115F..=0x1160
            | 0x17B4..=0x17B5
            | 0x180B..=0x180F
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0x3164
            | 0xFE00..=0xFE0F
            | 0xFEFF
            | 0xFFA0
            | 0xFFF0..=0xFFF8
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0000..=0xE0FFF
    )
}

/// **The line that counts them**, with the first one's code point and its
/// line from 1, or none where every character shows. A line ends at a line
/// feed, a carriage return or the two together, as Python reads them.
pub(crate) fn unshown(text: &str) -> Option<String> {
    let mut count = 0_usize;
    let mut first = None;
    let mut line = 1_usize;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if does_not_show(c) {
            count += 1;
            first.get_or_insert((c, line));
        } else if c == '\n' || (c == '\r' && chars.peek() != Some(&'\n')) {
            line += 1;
        }
    }
    let (c, at) = first?;
    let point = format!("U+{:04X}", u32::from(c));
    Some(if count == 1 {
        format!("One character of this text does not show: {point}, on line {at}.")
    } else {
        format!(
            "{count} characters of this text do not show, the first of them {point}, on line {at}."
        )
    })
}

/// **A text of the trace, for a page that shows it as it stands** (Spec
/// 6.7): without the control characters and the marks that turn a text's
/// direction, which could make it read as what it is not. Every other
/// character stays, a joiner that a word or a sign is spelled with among
/// them.
pub(crate) fn plain(text: &str) -> String {
    let turns = |c| matches!(c, '\u{61C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    let kept = |c: &char| matches!(c, '\t' | '\n') || !(c.is_control() || turns(*c));
    text.chars().filter(kept).collect()
}

#[cfg(test)]
mod tests {
    use super::unshown;

    /// **Each kind counts and a plain text says nothing.**
    ///
    /// Perturbations: in `does_not_show`, let every control character
    /// through, or drop the direction-changing range, and the kind so
    /// dropped is not counted; count a tab, and the plain text says a line.
    ///
    /// conforms: web-a-loops-text-says-the-characters-that-do-not-show
    #[test]
    fn each_kind_that_does_not_show_is_counted() {
        assert_eq!(
            unshown("def on_turn(board, text):\r\n\treturn 'caf\u{e9} \u{a0}\u{1f600}'\r\n"),
            None
        );
        assert_eq!(unshown(""), None);
        for c in [
            '\u{0}',
            '\u{b}',
            '\u{c}',
            '\u{1b}',
            '\u{7f}',
            '\u{85}',
            '\u{ad}',
            '\u{61c}',
            '\u{200b}',
            '\u{200d}',
            '\u{200e}',
            '\u{202e}',
            '\u{2060}',
            '\u{2066}',
            '\u{fe0f}',
            '\u{feff}',
            '\u{e0041}',
        ] {
            assert_eq!(
                unshown(&format!("one\ntwo{c}\n")),
                Some(format!(
                    "One character of this text does not show: U+{:04X}, on line 2.",
                    u32::from(c)
                ))
            );
        }
    }

    /// **The first one's line is counted as the text's lines end**, and
    /// every one is in the count.
    #[test]
    fn the_first_ones_line_is_named_with_the_count() {
        assert_eq!(
            unshown("a\r\nb\rc\nd\u{202e}e\u{200b}\n\u{200b}").as_deref(),
            Some("3 characters of this text do not show, the first of them U+202E, on line 4.")
        );
    }
}

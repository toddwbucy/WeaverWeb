//! **Claude Code's reply read as markdown** (Spec 2.16; the operator's walk
//! of 2026-12-10, which found the column's reply and its tool lines read as
//! one block of monospaced text; the Planner's answer D4 of the same day).
//!
//! A reply is CommonMark with tables and strikethrough, written as HTML by
//! `pulldown-cmark` in the column's reading font. **Nothing in a reply
//! reaches the page as markup of its own**, since the text is the model's
//! and a page that carried its markup would carry whatever a file or a web
//! page it read had planted:
//!
//! - **raw HTML is text**: an HTML block is drawn as a code block and
//!   inline HTML as its characters, each escaped by the writer, never
//!   passed through;
//! - **a link is its words and its address**, the address in code beside
//!   them, never an `<a>`, so a reply cannot send the person anywhere by a
//!   click;
//! - **an image is its alternative text and its address**, never an
//!   `<img>`, so a reply cannot make the browser fetch from any host.
//!
//! The writer escapes every text and attribute it writes.

use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd};

/// The words that open an image's alternative text where the image stood.
pub const IMAGE_SAID: &str = "image: ";

/// **A reply's HTML**: its markdown with raw HTML, links and images made
/// text, as this module's doc says.
pub fn reply_html(text: &str) -> String {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let mut events: Vec<Event<'_>> = Vec::new();
    // The addresses of the links and images open around the current text.
    let mut open: Vec<CowStr<'_>> = Vec::new();
    for event in Parser::new_ext(text, options) {
        match event {
            Event::Html(html) | Event::InlineHtml(html) => events.push(Event::Text(html)),
            Event::Start(Tag::HtmlBlock) => {
                events.push(Event::Start(Tag::CodeBlock(CodeBlockKind::Indented)));
            }
            Event::End(TagEnd::HtmlBlock) => events.push(Event::End(TagEnd::CodeBlock)),
            Event::Start(Tag::Link { dest_url, .. }) => open.push(dest_url),
            Event::Start(Tag::Image { dest_url, .. }) => {
                events.push(Event::Text(CowStr::Borrowed("[")));
                events.push(Event::Text(CowStr::Borrowed(IMAGE_SAID)));
                open.push(dest_url);
            }
            Event::End(end @ (TagEnd::Link | TagEnd::Image)) => {
                let address = open.pop().unwrap_or(CowStr::Borrowed(""));
                if end == TagEnd::Image {
                    events.push(Event::Text(CowStr::Borrowed("]")));
                }
                if !address.is_empty() {
                    events.push(Event::Text(CowStr::Borrowed(" (")));
                    events.push(Event::Code(address));
                    events.push(Event::Text(CowStr::Borrowed(")")));
                }
            }
            other => events.push(other),
        }
    }
    let mut html = String::with_capacity(text.len() + text.len() / 4);
    pulldown_cmark::html::push_html(&mut html, events.into_iter());
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A reply's markdown is drawn, and nothing in it is markup of its
    /// own** (Spec 2.16): headings, emphasis, lists, a table and code are
    /// drawn as such; raw HTML, inline or a block, is escaped text; a link
    /// is its words and its address in code, an image its alternative text
    /// and its address, with no `<a>`, no `<img>` and no element a reply
    /// wrote.
    ///
    /// Perturbations (measured 2026-12-10): pass raw HTML through, and the
    /// script element stands; keep the link's tag, and the `<a href` stands;
    /// keep the image's tag, and the `<img` stands.
    #[test]
    fn a_replys_markdown_is_drawn_and_none_of_its_markup() {
        let html = reply_html(
            "# The plan\n\nThis is **bold** and *slanted*, with `code`.\n\n- one\n- two\n\n\
             | key | holds |\n|---|---|\n| verbs | the list |\n\n\
             ```python\nprint(1)\n```\n",
        );
        for want in [
            "<h1>The plan</h1>",
            "<strong>bold</strong>",
            "<em>slanted</em>",
            "<code>code</code>",
            "<li>one</li>",
            "<table>",
            "<th>key</th>",
            "<td>the list</td>",
            "<pre><code class=\"language-python\">print(1)\n</code></pre>",
        ] {
            assert!(html.contains(want), "{want}: {html}");
        }

        let html = reply_html(
            "Before <script>alert(1)</script> after.\n\n<div onclick=\"x()\">\nblock\n</div>\n\n\
             See [the docs](https://example.org/a?b=1&c=2) and ![a chart](https://example.org/c.png).\n",
        );
        for never in ["<script", "<div", "<a ", "<a>", "<img"] {
            assert!(!html.contains(never), "{never}: {html}");
        }
        for want in [
            "&lt;script&gt;alert(1)&lt;/script&gt;",
            "<pre><code>&lt;div onclick=\"x()\"&gt;",
            "the docs (<code>https://example.org/a?b=1&amp;c=2</code>)",
            "[image: a chart] (<code>https://example.org/c.png</code>)",
        ] {
            assert!(html.contains(want), "{want}: {html}");
        }
    }
}

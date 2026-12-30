//! Words of a page and of a form, as the tests read and send them: a
//! page's text as a browser reads it, and a form's value as a browser
//! sends it.

/// The page's text with every character reference decoded, as a browser
/// reads it: askama writes `<`, `>`, `&`, `"` and `'` as references.
pub(crate) fn decoded(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(';').filter(|e| *e <= 8);
        let named = end.and_then(|e| match &rest[1..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n if n.starts_with("#x") => u32::from_str_radix(&n[2..], 16)
                .ok()
                .and_then(char::from_u32),
            n if n.starts_with('#') => n[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        });
        match (end, named) {
            (Some(e), Some(c)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A form's value percent-encoded as a browser sends it: every byte but
/// an unreserved one as `%XX`.
pub(crate) fn encoded(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 3);
    for b in bytes {
        if b.is_ascii_alphanumeric() || b"-._~".contains(b) {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A save's form as the page posts it, its text's line breaks sent as
/// CRLF, as a browser sends a textarea's.
pub(crate) fn save_form(text: &[u8], version: &str) -> String {
    let mut sent = Vec::with_capacity(text.len());
    for b in text {
        if *b == b'\n' {
            sent.extend_from_slice(b"\r\n");
        } else {
            sent.push(*b);
        }
    }
    format!("text={}&version={version}", encoded(&sent))
}

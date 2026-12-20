//! **A feed line's parts, joined at the server** (Spec 7.11, 8): admin-con
//! sends each line of the trace's feed as one or more `feed` frames, in
//! order and with no other line's part between them, of at most
//! [`FEED_PART_BYTES`] each, and the line at most [`FEED_LINE_BOUND`]. A part
//! that breaks that shape is a fault of the connection.

use crate::link::admin_service::is_id;
use crate::link::frames::{FEED_LINE_BOUND, FEED_PARTS_BOUND, WireBytes};

/// One line, joined from its parts.
#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    pub instance: String,
    pub n: u64,
    pub conn: u64,
    /// The line's bytes as the service sent them, without the newline.
    pub bytes: Vec<u8>,
}

/// The line whose parts are arriving.
#[derive(Default)]
pub struct Parts {
    open: Option<(Line, u32, u32)>,
}

impl Parts {
    /// **Take one part**: the line where it was the last, none where more
    /// follow, or why the part breaks the shape.
    pub fn take(
        &mut self,
        instance: String,
        n: u64,
        part: u32,
        parts: u32,
        conn: u64,
        bytes: &WireBytes,
    ) -> Result<Option<Line>, &'static str> {
        if !is_id(&instance) {
            return Err("a feed part's instance is not 16 hex digits");
        }
        if n == 0 {
            return Err("a feed part names line 0");
        }
        if parts == 0 || parts > FEED_PARTS_BOUND || part >= parts {
            return Err("a feed part's index or count is out of its bounds");
        }
        let chunk = bytes.decode_part()?;
        let (mut line, count, next) = match self.open.take() {
            None if part == 0 => (
                Line {
                    instance,
                    n,
                    conn,
                    bytes: Vec::new(),
                },
                parts,
                0,
            ),
            None => return Err("a feed part follows no part before it"),
            Some((line, count, next))
                if part == next
                    && count == parts
                    && line.n == n
                    && line.conn == conn
                    && line.instance == instance =>
            {
                (line, count, next)
            }
            Some(_) => return Err("a feed part does not continue the line before it"),
        };
        if line.bytes.len() + chunk.len() > FEED_LINE_BOUND {
            return Err("a feed line passes its bound");
        }
        line.bytes.extend_from_slice(&chunk);
        if next + 1 == count {
            if line.bytes.is_empty() {
                return Err("a feed line carries no bytes");
            }
            Ok(Some(line))
        } else {
            self.open = Some((line, count, next + 1));
            Ok(None)
        }
    }

    /// Whether a line's parts are still arriving.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::feed_door::parts;
    use crate::link::frames::{FEED_PART_BYTES, FromClient};

    const I: &str = "eb1e5a6400b40eb2";

    fn join(frames: Vec<FromClient>) -> Result<Vec<Line>, &'static str> {
        let mut at = Parts::default();
        let mut lines = Vec::new();
        for frame in frames {
            let FromClient::Feed {
                instance,
                n,
                part,
                parts,
                conn,
                bytes,
            } = frame
            else {
                panic!("not a feed part");
            };
            if let Some(line) = at.take(instance, n, part, parts, conn, &bytes)? {
                lines.push(line);
            }
        }
        assert!(!at.is_open(), "a line left open");
        Ok(lines)
    }

    /// **A line crosses in parts and joins byte for byte**, at one part,
    /// at a part's exact size and one past it, and at the line's bound.
    #[test]
    fn a_line_joins_byte_for_byte_from_its_parts() {
        for len in [1, 64, FEED_PART_BYTES, FEED_PART_BYTES + 1, FEED_LINE_BOUND] {
            let bytes: Vec<u8> = (0..len).map(|i| b"0123456789abcdef"[i % 16]).collect();
            let frames = parts(I, 7, 2, &bytes);
            assert_eq!(frames.len(), len.div_ceil(FEED_PART_BYTES));
            let lines = join(frames).unwrap();
            assert_eq!(lines.len(), 1);
            assert_eq!(lines[0].bytes, bytes, "at {len} bytes");
            assert_eq!((lines[0].n, lines[0].conn), (7, 2));
        }
    }

    /// **A line past its bound is a fault**, as is a part out of its order,
    /// a part of another line inside one, a count past the bound and a
    /// malformed instance.
    #[test]
    fn a_part_that_breaks_the_shape_is_a_fault() {
        let long: Vec<u8> = vec![b'a'; FEED_LINE_BOUND + 1];
        assert_eq!(
            join(parts(I, 1, 1, &long)).unwrap_err(),
            "a feed line passes its bound"
        );
        let mut two = parts(I, 1, 1, &vec![b'a'; FEED_PART_BYTES + 1]);
        two.swap(0, 1);
        assert!(join(two).is_err());
        let mut mixed = parts(I, 1, 1, &vec![b'a'; FEED_PART_BYTES + 1]);
        mixed.insert(1, parts(I, 2, 1, b"x").remove(0));
        assert_eq!(
            join(mixed).unwrap_err(),
            "a feed part does not continue the line before it"
        );
        assert!(join(parts("eb1e5a6400b40ebz", 1, 1, b"x")).is_err());
        assert!(join(parts(I, 0, 1, b"x")).is_err());
    }
}

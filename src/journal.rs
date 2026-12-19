//! **Each log line carries its level as the journal's priority** (#477).
//!
//! Every binary writes its log as plain text lines through
//! `tracing_subscriber::fmt`. A service manager's journal gives a line from
//! a service's output the stream's own priority (info), unless the line
//! opens with a syslog priority prefix, `<N>`, which the journal reads and
//! strips. Without the prefix a warning or an error is stored at info, and a
//! read of the journal at warning level and above never shows it.
//!
//! So, where the output is the journal's (the service manager sets
//! `JOURNAL_STREAM` for a process whose standard output or error it
//! connects to the journal), each event's first line opens with its level's
//! priority: `ERROR` err (3), `WARN` warning (4), `INFO` info (6), `DEBUG`
//! and `TRACE` debug (7). A run at a terminal, where `JOURNAL_STREAM` is
//! unset, writes its lines as before, with no prefix.

use std::fmt;

use tracing::{Event, Level, Subscriber};
use tracing_subscriber::fmt::format::{Format, Writer};
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields};
use tracing_subscriber::registry::LookupSpan;

/// **A level's journal priority**, syslog's numbering.
pub fn priority(level: &Level) -> u8 {
    match *level {
        Level::ERROR => 3,
        Level::WARN => 4,
        Level::INFO => 6,
        Level::DEBUG | Level::TRACE => 7,
    }
}

/// **An event's format, its priority before it** where `on`.
pub struct Prioritized<F> {
    inner: F,
    on: bool,
}

impl<F> Prioritized<F> {
    pub fn new(inner: F, on: bool) -> Self {
        Self { inner, on }
    }
}

impl<S, N, F> FormatEvent<S, N> for Prioritized<F>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
    F: FormatEvent<S, N>,
{
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        if self.on {
            write!(writer, "<{}>", priority(event.metadata().level()))?;
        }
        self.inner.format_event(ctx, writer, event)
    }
}

/// **Whether the output is the journal's**: the service manager sets
/// `JOURNAL_STREAM` where it connects standard output or error to it.
pub fn to_journal() -> bool {
    std::env::var_os("JOURNAL_STREAM").is_some()
}

/// **A binary's log, set up once at its start**: `RUST_LOG`, else
/// `default`, each line in the usual format, its priority before it where
/// the output is the journal's.
pub fn init(default: &str) {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| default.into()),
        )
        .event_format(Prioritized::new(Format::default(), to_journal()))
        .init();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// The lines a subscriber wrote.
    #[derive(Clone, Default)]
    struct Captured(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for Captured {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Captured {
        type Writer = Captured;
        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    /// One event of each level, written as `init`'s subscriber writes it,
    /// with or without the journal's prefix.
    fn written(on: bool) -> Vec<String> {
        let captured = Captured::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(captured.clone())
            .with_ansi(false)
            .with_max_level(Level::TRACE)
            .event_format(Prioritized::new(
                Format::default().with_ansi(false).without_time(),
                on,
            ))
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            tracing::error!("an error");
            tracing::warn!("a warning");
            tracing::info!("a note");
            tracing::debug!("a detail");
            tracing::trace!("a trace");
        });
        let bytes = captured.0.lock().unwrap().clone();
        String::from_utf8(bytes)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// **Each level opens its line with its journal priority** (#477),
    /// where the output is the journal's: err, warning, info, and debug for
    /// both of the lowest.
    ///
    /// Perturbation (measured 2026-12-19): write no prefix, and the
    /// warning's line opens with its level's name and is stored at info.
    #[test]
    fn each_level_opens_its_line_with_its_priority() {
        let lines = written(true);
        let expected = [
            ("<3>", "an error"),
            ("<4>", "a warning"),
            ("<6>", "a note"),
            ("<7>", "a detail"),
            ("<7>", "a trace"),
        ];
        assert_eq!(lines.len(), expected.len(), "{lines:?}");
        for (line, (prefix, message)) in lines.iter().zip(expected) {
            assert!(line.starts_with(prefix), "{line}");
            assert!(line.ends_with(message), "{line}");
        }
    }

    /// **At a terminal no line carries a prefix**: `JOURNAL_STREAM` unset,
    /// each line is the usual format's.
    #[test]
    fn a_line_not_for_the_journal_carries_no_prefix() {
        let lines = written(false);
        assert_eq!(lines.len(), 5, "{lines:?}");
        assert!(lines.iter().all(|l| !l.starts_with('<')), "{lines:?}");
        assert!(lines[1].trim_start().starts_with("WARN"), "{lines:?}");
    }

    /// **The mapping is syslog's**: err 3, warning 4, info 6, debug 7.
    #[test]
    fn a_levels_priority_is_syslogs() {
        assert_eq!(priority(&Level::ERROR), 3);
        assert_eq!(priority(&Level::WARN), 4);
        assert_eq!(priority(&Level::INFO), 6);
        assert_eq!(priority(&Level::DEBUG), 7);
        assert_eq!(priority(&Level::TRACE), 7);
    }
}

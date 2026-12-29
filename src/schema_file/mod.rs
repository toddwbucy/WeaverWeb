//! **The schema file on the server** (Spec 6.4): the grammar is
//! `weaver_link::schema_file`'s, which the connectors read too. What only the
//! server does with it stands here: the proof of a query, the edited text, and
//! a table's rows from a CSV file.

pub use weaver_link::schema_file::*;

pub mod csv;
pub mod lines;
#[cfg(feature = "schema")]
pub mod prove;

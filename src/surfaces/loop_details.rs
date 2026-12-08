//! conforms: web-details-shows-what-is-set-on-the-selection
//!
//! **Details, the Loop page's third side column** (Spec 6.3; the operator's
//! walk 3 of 2026-12-08: "this is why the columns are foldable and
//! resizeable", named Details on his word of that day). It shows what is
//! set on the selection and nothing else:
//!
//! - **for a saved object**, its script: the head's Python and its test,
//!   read only, and, where the version whose test last passed is another,
//!   that version's beside it, named;
//! - **for the tee and for state**, the state election as the declaration
//!   saved under the agent's name states it, or the ruled default where none
//!   is declared, read only, with the line that how the tee and state's
//!   schema are set is under decision, which is WeaverAgent's;
//! - **for anything else**, and with nothing selected, nothing: the column
//!   stands folded to its rail, saying so (`surfaces::columns`).
//!
//! **Nothing is staged from Details** (the Planner's hold of 2026-12-08,
//! the operator having reopened how an agent's state schema is set): no
//! form writes the election or a declaration here, and nothing here
//! writes. Every read is the Loop page's own, under its one grant check.

use crate::declaration::Document;
use crate::store::declarations::Saved;
use crate::store::loop_object::LoopObject;

/// What Details' rail says where the selection has nothing to set.
pub const NOTHING_TO_SET: &str = "nothing to set here";
/// **The one line on the election** (the Planner's hold of 2026-12-08).
pub const UNDER_DECISION: &str = "How the tee and state's schema are set is under decision.";
/// Whose decision it is, named with no link.
pub const DECISION_WHOSE: &str =
    "The decision is WeaverAgent's. Nothing here stages a change to the election.";
/// Where the election is read from.
pub const DECLARED_FROM: &str = crate::surfaces::loop_parts::DECLARED_FROM;
/// Where no election is declared under a saved declaration.
pub const RULED_DEFAULT_FROM: &str = "the ruled default: the declaration saved under this name declares no election, and admin resolves it to every kind with its envelope";
/// Where no declaration is saved under the agent's name.
pub const NO_DECLARATION_FROM: &str = "the ruled default: no declaration is saved under this name, and admin resolves an absent election to every kind with its envelope";
/// What the election is under the store `none`.
pub const STORE_NONE: &str = "none: the store none takes no election";
/// What the election's first row says, each way.
pub const ALL_KINDS: &str = "true: every kind crosses with its envelope";
pub const ONLY_NAMED: &str = "false: only the kinds named below cross";
/// A kind named with no key paths.
pub const PRESENCE_ALONE: &str = "its envelope alone, no key paths";

/// **One version of an object's script**: its version and identity, its
/// Python and its test.
pub struct Version {
    pub version: i32,
    pub object_id: String,
    pub python: String,
    pub test: String,
}

impl Version {
    fn of(object: &LoopObject) -> Version {
        Version {
            version: object.version,
            object_id: object.object_id.clone(),
            python: object.python.clone(),
            test: object.test.clone(),
        }
    }
}

/// **A saved object's script**: its name, its head's, and the version whose
/// test last passed where that is another.
pub struct Script {
    pub name: String,
    pub head: Version,
    pub passed: Option<Version>,
}

/// **The script of a saved object**, from its head and the version of its
/// name whose test last passed (`Store::object_last_passed`), that one
/// shown only where it is another version.
pub fn script(head: &LoopObject, last_passed: Option<&LoopObject>) -> Script {
    Script {
        name: head.name.clone(),
        head: Version::of(head),
        passed: last_passed
            .filter(|p| p.object_id != head.object_id)
            .map(Version::of),
    }
}

/// **The state election as declared, read only**, for the tee or state:
/// the piece selected, the `all_kinds` row and each kind with its key
/// paths, where it is read from; or, where no table stands (the store
/// `none`, or the declaration unread), one sentence.
pub struct Election {
    pub piece: &'static str,
    pub said: Option<String>,
    pub all_kinds: &'static str,
    pub kinds: Vec<(String, String)>,
    pub from: String,
}

/// **The election of the declaration saved under the agent's name**
/// (`named`, the Loop page's own read), as Details shows it for `piece`.
pub fn election(piece: &'static str, named: &anyhow::Result<Option<Saved>>) -> Election {
    use crate::surfaces::loop_parts::DECLARATION_UNREAD;
    let said = |said: &str, from: String| Election {
        piece,
        said: Some(said.to_owned()),
        all_kinds: ALL_KINDS,
        kinds: Vec::new(),
        from,
    };
    let ruled_default = |from: &str| Election {
        piece,
        said: None,
        all_kinds: ALL_KINDS,
        kinds: Vec::new(),
        from: from.to_owned(),
    };
    match named {
        Ok(Some(saved)) => match Document::read_saved(&saved.body) {
            Ok(document) => {
                let from = format!("{DECLARED_FROM}, version {}", saved.version);
                match (&document.state_election, document.store.word()) {
                    (Some(e), _) => Election {
                        piece,
                        said: None,
                        all_kinds: if e.all_kinds { ALL_KINDS } else { ONLY_NAMED },
                        kinds: e
                            .keys
                            .iter()
                            .map(|k| {
                                let paths = if k.paths.is_empty() {
                                    PRESENCE_ALONE.to_owned()
                                } else {
                                    k.paths.join(", ")
                                };
                                (k.kind.clone(), paths)
                            })
                            .collect(),
                        from,
                    },
                    (None, "none") => said(STORE_NONE, from),
                    (None, _) => ruled_default(RULED_DEFAULT_FROM),
                }
            }
            Err(_) => said(DECLARATION_UNREAD, DECLARED_FROM.to_owned()),
        },
        Ok(None) => ruled_default(NO_DECLARATION_FROM),
        Err(_) => said(DECLARATION_UNREAD, DECLARED_FROM.to_owned()),
    }
}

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
//! - **for anything else**, and with nothing selected, nothing: the column
//!   stands folded to its rail, saying so (`surfaces::columns`).
//!
//! **Nothing is staged from Details** (the Planner's hold of 2026-12-08):
//! nothing here writes. **The tee and state have nothing here**: their
//! election is the laid schema's (the operator's ruling of 2026-12-11), which
//! the data cycle page reads and sets, and their Contract cards link there.
//! Every read is the Loop page's own, under its one grant check.

use crate::store::loop_object::LoopObject;

/// What Details' rail says where the selection has nothing to set.
pub const NOTHING_TO_SET: &str = "nothing to set here";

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

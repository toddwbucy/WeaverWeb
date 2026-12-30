//! **The platform's pieces in words** (Spec 6.3): the link from a pane to
//! the agent's state election, and the two facts of the harness's that
//! Claude Code's facts say beside what a step can call of the SPU. Nothing
//! here reads or writes.

/// **Residency**, the harness's own act: no ask names it.
pub const RESIDENCY_AT_LOAD: &str = "the harness admits the model at the load's enter and releases it at its leave, on the SPU's organ channel; never a step's call";
/// **The harness's own classifier scoring**.
pub const CLASSIFIER_SCORING: &str =
    "the harness's own: it opens classify and score for itself, and no ask of the loop names them";

/// The link's words to the page that reads the laid schema's election.
pub const ELECTION_LINK: &str = "What the tee keeps, on the data cycle page";

/// The link to the agent's state election.
pub(crate) fn election_link(agent: &str) -> Option<(String, &'static str)> {
    Some((
        format!("/agents/{agent}/cycle?open=election"),
        ELECTION_LINK,
    ))
}

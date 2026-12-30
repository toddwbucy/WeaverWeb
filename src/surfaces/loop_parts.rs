//! **The platform's pieces in words** (Spec 6.3): what a fixed piece or a
//! port is called, as a send tied to one says it, the link from a pane to
//! the agent's state election, and the two facts of the harness's that
//! Claude Code's facts say beside the SPU's ports. Nothing here reads or
//! writes.

/// **A fixed piece or port in words**, as its link and its card say it.
pub fn part_said(part: &str) -> &'static str {
    match part {
        "gate" => "the gate",
        "harness" => "the harness",
        "spu" => "the SPU",
        "decoder" => "the SPU's decoder port",
        "adapter" => "an adapter's port on the SPU",
        "ste100" => "the SPU's STE100 port",
        "state" => "the state member",
        "tee" => "the tee",
        _ => "a part",
    }
}

/// **What kind of piece a part is**: a port of the SPU, else a fixture.
pub fn part_kind(part: &str) -> &'static str {
    match part {
        "decoder" | "adapter" | "ste100" => "port",
        _ => "fixture",
    }
}

/// **Residency**, the harness's own act: no port of the SPU's.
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

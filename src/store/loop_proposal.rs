//! conforms: web-a-drawing-file-is-not-taken
//!
//! **The drawing file Claude Code may still write** (Spec 2.16; the
//! operator's word of 2026-12-30: no page draws a step, so none takes a
//! drawing). A run that lists [`DRAWING_FILE`] is never read back: its turn
//! ends with the outcome `refused` and [`DRAWING_NOT_TAKEN`] in
//! `loop_proposal_said` (migration `0067`), so the file is not dropped in
//! silence. The rows older turns hold, in `loop_proposal` and
//! `loop_proposal_said` (migrations `0061` and `0067`), stay, and each
//! turn's box still says them.

/// **The one file a drawing is proposed in**, at the agent's folder's root.
pub const DRAWING_FILE: &str = "proposed-diagram.json";

/// **What the turn's box says of a drawing file a run wrote.**
pub const DRAWING_NOT_TAKEN: &str =
    "Weaver Web reads no drawing of a loop any more, so the file was not taken.";

/// **A proposal file an older turn's follow could not read back**, as that
/// turn's row holds it.
pub const NOT_READ_BACK: &str = "Weaver Web could not read the proposal file back from the agent's folder, so none of it is kept.";

/// **Whether a stored refusal is the read's, not the file's** (CodeRabbit on
/// #411), so the box says the file was not read back.
pub fn not_read_back(said: &str) -> bool {
    said == NOT_READ_BACK
}

/// **The refusal of a drawing file, kept with its turn's end**, in the end's
/// transaction.
pub(crate) async fn keep_refused(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    agent: &str,
    turn_id: &str,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO loop_proposal_said (turn_id, agent_id, outcome, said) \
         VALUES ($1, $2, 'refused', $3) ON CONFLICT (turn_id) DO NOTHING",
    )
    .bind(turn_id)
    .bind(agent)
    .bind(DRAWING_NOT_TAKEN)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

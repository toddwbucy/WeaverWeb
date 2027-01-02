//! **A piece of the platform in words** (Spec 6.3), which Claude Code's
//! facts say beside what a step can call of the SPU. Nothing here reads or
//! writes.

/// **Residency**, the harness's own act: no ask names it.
pub const RESIDENCY_AT_LOAD: &str = "the harness admits the model at the load's enter and releases it at its leave, on the SPU's organ channel; never a step's call";

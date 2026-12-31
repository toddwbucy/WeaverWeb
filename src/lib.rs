//! weaver-web: the WeaverTools suite's frontend (Spec section 1). The
//! server (`weaver-web`) presents HTTP, holds the store and the register
//! of agents, and listens for the two connectors over the link of Spec
//! section 8. The connectors, gate-con and admin-con, are this crate's
//! binaries beside the agent: gate-con (`link::gate_con`, relaying through
//! `adapters/gate.rs`) and admin-con (`link::admin_con`, reading the trace
//! through the weaver-admin service on the box's local socket, as the feed at
//! the operator contract's version 11 (`link::feed_door`) and through the
//! relay below it (`link::relay`), and answering verbs by asking the same
//! service, `link::service_invoker`, Spec 7.2, 7.11).

pub mod adapters;
#[cfg(all(test, feature = "passkeys"))]
mod admin_tests;
#[cfg(all(test, feature = "passkeys"))]
mod agents_tests;
pub mod alerting;
#[cfg(all(test, feature = "passkeys"))]
mod alerting_deadline_tests;
#[cfg(all(test, feature = "passkeys"))]
mod alerts_tests;
pub mod analysis;
#[cfg(all(test, feature = "passkeys"))]
mod analysis_fork_box_tests;
#[cfg(all(test, feature = "passkeys"))]
mod analysis_fork_tests;
#[cfg(all(test, feature = "passkeys"))]
mod analysis_plan_tests;
#[cfg(all(test, feature = "passkeys"))]
mod analysis_press_tests;
#[cfg(all(test, feature = "passkeys"))]
mod analysis_tab_tests;
#[cfg(test)]
mod analysis_tests;
pub mod benchmarks;
#[cfg(all(test, feature = "passkeys"))]
mod benchmarks_tests;
pub mod box_report;
#[cfg(test)]
mod box_report_tests;
#[cfg(test)]
mod browser_certificate_tests;
#[cfg(all(test, feature = "passkeys"))]
mod chat_tests;
pub mod claude;
#[cfg(all(test, feature = "passkeys"))]
mod claude_code_tests;
#[cfg(all(test, feature = "passkeys"))]
mod claude_column_tests;
#[cfg(all(test, feature = "passkeys"))]
mod claude_context_tests;
#[cfg(all(test, feature = "passkeys"))]
mod claude_conversation_tests;
#[cfg(test)]
mod claude_tests;
#[cfg(test)]
mod claude_units_tests;
pub mod config;
#[cfg(all(test, feature = "passkeys"))]
mod confirm_check_tests;
#[cfg(all(test, feature = "passkeys"))]
mod confirm_transfer_tests;
pub mod conversations;
pub mod cycle;
#[cfg(all(test, feature = "passkeys"))]
mod cycle_channels_tests;
#[cfg(all(test, feature = "passkeys", feature = "enrollment"))]
mod cycle_loop_tests;
#[cfg(all(test, feature = "passkeys", feature = "enrollment"))]
mod cycle_loops_tests;
#[cfg(all(test, feature = "passkeys"))]
mod cycle_routes_tests;
#[cfg(all(test, feature = "passkeys", feature = "enrollment"))]
mod cycle_schema_tests;
#[cfg(all(test, feature = "passkeys"))]
mod cycle_tables_tests;
pub(crate) mod deadline;
pub mod declaration;
#[cfg(all(test, feature = "passkeys"))]
mod declarations_tests;
#[cfg(all(test, feature = "passkeys"))]
mod declare_pane_tests;
#[cfg(all(test, feature = "passkeys", feature = "enrollment"))]
mod enrollment_tests;
#[cfg(all(test, feature = "passkeys"))]
mod entries_tests;
pub mod fault;
pub mod gguf;
#[cfg(all(test, feature = "passkeys"))]
mod grants_again_tests;
#[cfg(all(test, feature = "passkeys"))]
mod grants_tests;
#[cfg(all(test, feature = "passkeys"))]
mod held_tests;
pub mod hooks;
#[cfg(all(test, feature = "passkeys"))]
mod hooks_door_tests;
#[cfg(test)]
mod hooks_folder_tests;
#[cfg(test)]
mod hooks_tests;
pub mod host;
#[cfg(test)]
mod host_tests;
pub mod hugging_face;
#[cfg(all(test, feature = "passkeys"))]
mod hugging_face_tests;
#[cfg(all(test, feature = "passkeys"))]
mod program_door_tests;
#[cfg(all(test, feature = "passkeys"))]
mod program_reply_tests;
#[cfg(all(test, feature = "passkeys"))]
mod program_shown_tests;
#[cfg(all(test, feature = "passkeys"))]
mod programs_tests;
/// Each log line's journal priority (#477).
pub use weaver_link::journal;
#[cfg(all(test, feature = "passkeys"))]
mod keeping_tests;
#[cfg(all(test, feature = "passkeys"))]
mod keys_tests;
pub mod last_words;
pub mod link;
pub mod listen;
#[cfg(test)]
mod listen_tests;
#[cfg(all(test, feature = "passkeys"))]
mod loop_assemble_tests;
#[cfg(all(test, feature = "passkeys"))]
mod loop_draft_tests;
#[cfg(all(test, feature = "passkeys"))]
mod loop_hand_tests;
#[cfg(all(test, feature = "passkeys"))]
mod loop_install_tests;
pub mod loop_library;
#[cfg(all(test, feature = "passkeys"))]
mod loop_object_surface_tests;
#[cfg(all(test, feature = "passkeys"))]
mod loop_proposal_tests;
#[cfg(all(test, feature = "passkeys"))]
mod loop_tests;
#[cfg(all(test, feature = "passkeys"))]
mod loop_tie_tests;
pub mod marks;
#[cfg(test)]
mod marks_tests;
#[cfg(test)]
mod migration_0038_tests;
#[cfg(test)]
mod migration_0063_tests;
#[cfg(test)]
mod migration_0077_tests;
#[cfg(test)]
mod migration_0089_tests;
#[cfg(test)]
mod migration_0090_tests;
#[cfg(all(test, feature = "passkeys"))]
mod model_pull_tests;
#[cfg(all(test, feature = "passkeys"))]
mod navigation_tests;
pub mod pack;
/// The server's own work at the packs that stand (Spec 7.13).
mod pack_ahead;
#[cfg(test)]
mod pack_ahead_tests;
pub mod pack_job;
#[cfg(test)]
mod pack_tests;
pub mod packing;
#[cfg(test)]
mod packing_tests;
#[cfg(all(test, feature = "passkeys"))]
mod packs_tests;
#[cfg(all(test, feature = "passkeys"))]
mod page_words;
#[cfg(feature = "passkeys")]
pub mod passkeys;
#[cfg(all(test, feature = "passkeys"))]
mod passkeys_tests;
pub mod past_talk;
#[cfg(test)]
mod past_talk_tests;
#[cfg(all(test, feature = "passkeys"))]
mod play_on_tests;
#[cfg(all(test, feature = "passkeys"))]
mod prepare_console_tests;
#[cfg(all(test, feature = "passkeys"))]
mod prepare_import_tests;
#[cfg(all(test, feature = "passkeys"))]
mod prepare_move_tests;
#[cfg(all(test, feature = "passkeys"))]
mod prepare_routes_tests;
#[cfg(all(test, feature = "passkeys"))]
mod prepare_rows_tests;
#[cfg(all(test, feature = "passkeys"))]
mod prepare_schema_tests;
#[cfg(all(test, feature = "passkeys"))]
mod prepare_seed_tests;
#[cfg(all(test, feature = "passkeys"))]
mod prepare_tests;
#[cfg(all(test, feature = "passkeys"))]
mod prompt_box_tests;
#[cfg(all(test, feature = "passkeys"))]
mod reading_tests;
pub mod replay_ask;
#[cfg(all(test, feature = "passkeys"))]
mod replay_ask_tests;
#[cfg(all(test, feature = "passkeys"))]
mod replay_page_tests;
pub mod replay_stream;
#[cfg(all(test, feature = "passkeys"))]
mod replay_stream_tests;
#[cfg(all(test, feature = "passkeys"))]
mod replay_under_tests;
pub mod retention;
#[cfg(all(test, feature = "passkeys"))]
mod retention_tests;
pub mod row_change;
pub(crate) mod run_bytes;
pub mod schema_file;
#[cfg(all(test, feature = "passkeys"))]
mod setup_adapter_tests;
#[cfg(all(test, feature = "passkeys"))]
mod setup_grammar_tests;
#[cfg(all(test, feature = "passkeys"))]
mod setup_models_tests;
#[cfg(all(test, feature = "passkeys"))]
mod setup_panes_tests;
#[cfg(all(test, feature = "passkeys"))]
mod setup_place_tests;
#[cfg(all(test, feature = "passkeys", feature = "enrollment"))]
mod setup_pull_tests;
#[cfg(all(test, feature = "passkeys"))]
mod setup_queue_tests;
#[cfg(all(test, feature = "passkeys"))]
mod setup_reads_tests;
#[cfg(all(test, feature = "passkeys"))]
mod setup_refusal_tests;
#[cfg(all(test, feature = "passkeys"))]
mod setup_slots_tests;
#[cfg(all(test, feature = "passkeys"))]
mod setup_tests;
#[cfg(all(test, feature = "passkeys"))]
mod sign_in_tests;
#[cfg(all(test, feature = "passkeys"))]
mod sign_in_token_tests;
pub mod stage;
#[cfg(test)]
mod stage_tests;
#[cfg(all(test, feature = "passkeys", feature = "enrollment"))]
mod staging_tests;
#[cfg(all(test, feature = "passkeys"))]
mod standing_tests;
pub use weaver_link::state_value;
/// The mark on the save point that a talk is played on from (Spec 7.13).
pub(crate) mod play_mark;
#[cfg(test)]
mod stop_tests;
pub mod store;
pub mod surfaces;
pub mod survey;
#[cfg(test)]
mod survey_tests;
pub mod template_library;
#[cfg(test)]
mod test_dir;
#[cfg(test)]
mod test_hold;
#[cfg(test)]
mod test_log;
#[cfg(test)]
mod timeouts_tests;
pub mod trace_facts;
#[cfg(test)]
mod trace_facts_tests;
pub(crate) mod trace_reader;
#[cfg(all(test, feature = "passkeys"))]
mod trace_settings_tests;
pub use weaver_link::traceview;
#[cfg(all(test, feature = "passkeys", feature = "enrollment"))]
mod transfer_box_tests;
#[cfg(all(test, feature = "passkeys", feature = "enrollment"))]
mod transfer_link_tests;
#[cfg(all(test, feature = "passkeys"))]
mod transition_tests;
#[cfg(all(test, feature = "passkeys"))]
mod verbs_tests;
#[cfg(all(test, feature = "passkeys"))]
mod ways_to_a_loop_tests;
#[cfg(test)]
mod wire_test_tests;
#[cfg(all(test, feature = "passkeys"))]
mod workbench_build_tests;
#[cfg(all(test, feature = "passkeys"))]
mod workbench_load_tests;
#[cfg(all(test, feature = "passkeys"))]
mod workbench_start_tests;
#[cfg(all(test, feature = "passkeys"))]
mod workbench_talk_tests;
#[cfg(all(test, feature = "passkeys"))]
mod workbench_tests;

//! Consolidated host integration-test binary.
//!
//! `tests/common/mod.rs` is loaded once as `crate::common`; files that used
//! `mod common;` now use `use crate::common;`. Module names preserve the file
//! stems so the nextest `test(/e2e/)` tier filters keep working.
//!
//! Spec: `specs/native-test-architecture.md` phase 3.

#[path = "common/mod.rs"]
mod common;

#[path = "consolidated/additional_tool_parity_e2e.rs"]
mod additional_tool_parity_e2e;
#[path = "consolidated/all_tools_comprehensive_e2e.rs"]
mod all_tools_comprehensive_e2e;
#[path = "consolidated/ask_user_auto_resolution_e2e.rs"]
mod ask_user_auto_resolution_e2e;
#[path = "consolidated/ask_user_question_e2e.rs"]
mod ask_user_question_e2e;
#[path = "consolidated/attachment_context_e2e.rs"]
mod attachment_context_e2e;
#[path = "consolidated/background_bash_e2e.rs"]
mod background_bash_e2e;
#[path = "consolidated/background_notification_e2e.rs"]
mod background_notification_e2e;
#[path = "consolidated/background_subagent_e2e.rs"]
mod background_subagent_e2e;
#[path = "consolidated/background_task_tools_e2e.rs"]
mod background_task_tools_e2e;
#[path = "consolidated/bash_cancellation_e2e.rs"]
mod bash_cancellation_e2e;
#[path = "consolidated/branch_rerun_e2e.rs"]
mod branch_rerun_e2e;
#[path = "consolidated/child_sessions_e2e.rs"]
mod child_sessions_e2e;
#[path = "consolidated/cli_core_logic_integration.rs"]
mod cli_core_logic_integration;
#[path = "consolidated/commands_query_e2e.rs"]
mod commands_query_e2e;
#[path = "consolidated/commands_wired_e2e.rs"]
mod commands_wired_e2e;
#[path = "consolidated/compact_live.rs"]
mod compact_live;
#[path = "consolidated/controller_e2e.rs"]
mod controller_e2e;
#[path = "consolidated/conversation_resume_e2e.rs"]
mod conversation_resume_e2e;
#[path = "consolidated/e2e_stdio.rs"]
mod e2e_stdio;
#[path = "consolidated/file_rewind_e2e.rs"]
mod file_rewind_e2e;
#[path = "consolidated/goal_e2e.rs"]
mod goal_e2e;
#[path = "consolidated/headless_cli.rs"]
mod headless_cli;
#[path = "consolidated/history_failclosed_e2e.rs"]
mod history_failclosed_e2e;
#[path = "consolidated/hook_execution_e2e.rs"]
mod hook_execution_e2e;
#[path = "consolidated/hook_review_e2e.rs"]
mod hook_review_e2e;
#[path = "consolidated/late_subscribe_e2e.rs"]
mod late_subscribe_e2e;
#[path = "consolidated/local_ttft_e2e.rs"]
mod local_ttft_e2e;
#[path = "consolidated/mcp_e2e.rs"]
mod mcp_e2e;
#[path = "consolidated/mcp_http_e2e.rs"]
mod mcp_http_e2e;
#[path = "consolidated/mcp_version_negotiation_e2e.rs"]
mod mcp_version_negotiation_e2e;
#[path = "consolidated/nc_tools_integration.rs"]
mod nc_tools_integration;
#[path = "consolidated/nws_authoring_e2e.rs"]
mod nws_authoring_e2e;
#[path = "consolidated/pdf_pages_e2e.rs"]
mod pdf_pages_e2e;
#[path = "consolidated/permission_hardening_integration.rs"]
mod permission_hardening_integration;
#[path = "consolidated/permission_resume_e2e.rs"]
mod permission_resume_e2e;
#[path = "consolidated/plan_mode_e2e.rs"]
mod plan_mode_e2e;
#[path = "consolidated/protocol_comprehensive_e2e.rs"]
mod protocol_comprehensive_e2e;
#[path = "consolidated/protocol_methods_e2e.rs"]
mod protocol_methods_e2e;
#[path = "consolidated/provider_config_parity.rs"]
mod provider_config_parity;
#[path = "consolidated/provider_handoff_e2e.rs"]
mod provider_handoff_e2e;
#[path = "consolidated/queue_mutations_e2e.rs"]
mod queue_mutations_e2e;
#[path = "consolidated/read_session_context_e2e.rs"]
mod read_session_context_e2e;
#[path = "consolidated/resolve_interaction_unknown_id_e2e.rs"]
mod resolve_interaction_unknown_id_e2e;
#[path = "consolidated/session_events_e2e.rs"]
mod session_events_e2e;
#[path = "consolidated/session_management_comprehensive_e2e.rs"]
mod session_management_comprehensive_e2e;
#[path = "consolidated/session_memory_e2e.rs"]
mod session_memory_e2e;
#[path = "consolidated/sessions_index_e2e.rs"]
mod sessions_index_e2e;
#[path = "consolidated/share_attachment_e2e.rs"]
mod share_attachment_e2e;
#[path = "consolidated/throughput_e2e.rs"]
mod throughput_e2e;
#[path = "consolidated/todo_restart_e2e.rs"]
mod todo_restart_e2e;
#[path = "consolidated/tool_async_isolation.rs"]
mod tool_async_isolation;
#[path = "consolidated/tool_contract_integration.rs"]
mod tool_contract_integration;
#[path = "consolidated/tool_loop_e2e.rs"]
mod tool_loop_e2e;
#[path = "consolidated/tool_matrix_e2e.rs"]
mod tool_matrix_e2e;
#[path = "consolidated/tool_progress_e2e.rs"]
mod tool_progress_e2e;
#[path = "consolidated/tool_row_projection_e2e.rs"]
mod tool_row_projection_e2e;
#[path = "consolidated/usage_stats_e2e.rs"]
mod usage_stats_e2e;
#[path = "consolidated/workflow_actor_e2e.rs"]
mod workflow_actor_e2e;
#[path = "consolidated/workflow_graph_fixtures.rs"]
mod workflow_graph_fixtures;
#[path = "consolidated/workflow_settings_busy_e2e.rs"]
mod workflow_settings_busy_e2e;
#[path = "consolidated/workflow_settings_e2e.rs"]
mod workflow_settings_e2e;
#[path = "consolidated/workflow_tools_e2e.rs"]
mod workflow_tools_e2e;
#[path = "consolidated/workflow_v4_e2e.rs"]
mod workflow_v4_e2e;

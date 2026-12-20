mod drives;
mod firmware;
mod labels;
mod lifecycle;
mod nudge;
mod start;

pub use drives::refresh_drives;
pub use firmware::{
    extract_recovery_token_from_wrong_firmware, load_firmware, prompt_recovery_wrong_firmware,
};
pub use labels::{drive_label, firmware_basename, firmware_sha_prefix, flash_mode_label};
pub use lifecycle::{
    confirm_force_kill, confirm_force_quit_exit, confirm_graceful_stop, decline_force_kill,
    on_viewport_close_requested, request_app_quit, request_stop,
};
pub use nudge::{
    click_should_nudge_settings, settings_nudge_active, settings_nudge_highlight,
    SETTINGS_NUDGE_SECONDS,
};
pub use start::{
    backend_configured, can_start, execute_start, on_operation_mode_changed, start_disabled_reason,
    system_access, tool_path_status,
};

#[cfg(test)]
mod testkit;

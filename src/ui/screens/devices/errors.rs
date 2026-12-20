use rust_i18n::t;

pub(super) fn localized_settings_error(error: String) -> String {
    match error.as_str() {
        "folder_not_available" => t!("settings.folder_not_available").to_string(),
        "folder_picker_failed" => t!("settings.folder_picker_failed").to_string(),
        "pin_verifier_missing" => t!("settings.pin_verifier_missing").to_string(),
        "session_storage_unavailable" => t!("settings.session_storage_unavailable").to_string(),
        _ if error.starts_with("settings storage:") => t!("settings.save_failed").to_string(),
        _ => error,
    }
}

pub(super) fn localized_network_error(error: &str) -> String {
    match error {
        "mdns_unavailable" => t!("settings.network_mdns_unavailable").to_string(),
        "endpoint_unavailable" => t!("settings.network_endpoint_unavailable").to_string(),
        "local_network_permission_required" => {
            t!("settings.network_permission_required").to_string()
        }
        "local_network_permission_error" => t!("settings.network_permission_error").to_string(),
        "network_stopped" => t!("settings.network_stopped").to_string(),
        "network_changed" => t!("settings.network_changed").to_string(),
        _ => t!("settings.network_error").to_string(),
    }
}

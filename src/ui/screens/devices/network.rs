use crate::app::{AppState, NetworkServiceStatus};
use nsh_base::button;
use nsh_core::prelude::*;
use rust_i18n::t;

use super::super::super::theme;
use super::errors::localized_network_error;

pub(super) fn settings_group(state: AppState) -> AnyElement {
    #[cfg(target_os = "android")]
    {
        super::settings_group(
            t!("settings.network").to_string(),
            [
                network_status_row(state),
                super::super::settings_transport::transport_setting(state),
                network_actions(state),
                cloudflare_registration_status(state),
                local_network_permission_row(state),
            ],
        )
        .into_element()
    }
    #[cfg(not(target_os = "android"))]
    {
        super::settings_group(
            t!("settings.network").to_string(),
            [
                network_status_row(state),
                super::super::settings_transport::transport_setting(state),
                wifi_direct_setting(state),
                network_actions(state),
                cloudflare_registration_status(state),
            ],
        )
        .into_element()
    }
}

fn cloudflare_registration_status(state: AppState) -> AnyElement {
    dynamic(move || {
        let (label, color) = match state.cloudflare_status.get() {
            crate::services::cloudflare::CloudflareRuntimeStatus::Authenticating => (
                t!("settings.cloudflare_authenticating").to_string(),
                theme::ORANGE,
            ),
            crate::services::cloudflare::CloudflareRuntimeStatus::Registered(device_id) => (
                t!("settings.cloudflare_registered", device_id = device_id).to_string(),
                theme::SUCCESS,
            ),
            crate::services::cloudflare::CloudflareRuntimeStatus::PresenceChanged { online } => (
                t!(
                    "settings.cloudflare_registered",
                    device_id = state.cloudflare_device_id.get().unwrap_or_default()
                )
                .to_string(),
                if online { theme::SUCCESS } else { theme::MUTED },
            ),
            crate::services::cloudflare::CloudflareRuntimeStatus::InboxChanged => (
                t!(
                    "settings.cloudflare_registered",
                    device_id = state.cloudflare_device_id.get().unwrap_or_default()
                )
                .to_string(),
                theme::SUCCESS,
            ),
            crate::services::cloudflare::CloudflareRuntimeStatus::PeerSignal { .. } => (
                t!(
                    "settings.cloudflare_registered",
                    device_id = state.cloudflare_device_id.get().unwrap_or_default()
                )
                .to_string(),
                theme::SUCCESS,
            ),
            crate::services::cloudflare::CloudflareRuntimeStatus::IceRestartOffer { .. }
            | crate::services::cloudflare::CloudflareRuntimeStatus::IceRestartAnswer { .. } => (
                t!(
                    "settings.cloudflare_registered",
                    device_id = state.cloudflare_device_id.get().unwrap_or_default()
                )
                .to_string(),
                theme::SUCCESS,
            ),
            crate::services::cloudflare::CloudflareRuntimeStatus::IncomingTransferRequest(_)
            | crate::services::cloudflare::CloudflareRuntimeStatus::TransferDecision { .. }
            | crate::services::cloudflare::CloudflareRuntimeStatus::TransferCancelled(_) => (
                t!(
                    "settings.cloudflare_registered",
                    device_id = state.cloudflare_device_id.get().unwrap_or_default()
                )
                .to_string(),
                theme::SUCCESS,
            ),
            crate::services::cloudflare::CloudflareRuntimeStatus::Failed(error) => {
                (cloudflare_registration_error(&error), theme::ERROR)
            }
            crate::services::cloudflare::CloudflareRuntimeStatus::Stopped => {
                (t!("settings.cloudflare_stopped").to_string(), theme::MUTED)
            }
        };
        let mut row = view().flex_col().gap_1().px(px(16.0)).py(px(12.0)).child(
            text(label)
                .text_size(px(11.0))
                .text_color(theme::color(color)),
        );
        if let Some(device_id) = state.cloudflare_device_id.get() {
            row = row.child(
                text(t!("settings.cloudflare_device_id", device_id = device_id).to_string())
                    .text_size(px(11.0))
                    .text_color(theme::color(theme::SECONDARY)),
            );
        }
        row.into_element()
    })
    .into_element()
}

fn wifi_direct_setting(state: AppState) -> AnyElement {
    when(
        move || cfg!(target_os = "windows"),
        move || {
            super::super::super::components::settings_toggle_with_action(
                t!("settings.wifi_direct").to_string(),
                t!("settings.wifi_direct_hint").to_string(),
                move || state.settings.get().wifi_direct_enabled,
                move |value| state.set_wifi_direct_enabled(value),
            )
        },
    )
    .into_element()
}

fn cloudflare_registration_error(error: &str) -> String {
    match error {
        "identity_conflict" | "auth_identity_conflict" => {
            t!("settings.cloudflare_identity_conflict").to_string()
        }
        "invalid_device_proof" => t!("settings.cloudflare_identity_proof_failed").to_string(),
        "incoming_request_pending" | "incoming_request_coming" => {
            t!("settings.cloudflare_incoming_request_pending").to_string()
        }
        "cloudflare_transport" | "cloudflare_transport_connection" => {
            t!("settings.cloudflare_transport_connection").to_string()
        }
        "cloudflare_transport_timeout" => t!("settings.cloudflare_transport_timeout").to_string(),
        "cloudflare_transport_response" => t!("settings.cloudflare_transport_response").to_string(),
        "cloudflare_transport_request" | "cloudflare_transport_client" => {
            t!("settings.cloudflare_transport_request").to_string()
        }
        _ => t!("settings.cloudflare_registration_error", error = error).to_string(),
    }
}

pub(super) fn network_status_row(state: AppState) -> AnyElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(16.0))
        .py(px(14.0))
        .child(
            text(t!("settings.network_status").to_string())
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::TEXT)),
        )
        .child(dynamic(move || {
            let status = state.network_status.get();
            let (mut label, color) = match &status {
                NetworkServiceStatus::Starting
                | NetworkServiceStatus::Restarting
                | NetworkServiceStatus::Stopping => {
                    (t!("settings.network_working").to_string(), theme::ORANGE)
                }
                NetworkServiceStatus::Running => {
                    (t!("settings.network_running").to_string(), theme::SUCCESS)
                }
                NetworkServiceStatus::Stopped => {
                    (t!("settings.network_stopped").to_string(), theme::MUTED)
                }
                NetworkServiceStatus::Failed(error) => {
                    let detail = localized_network_error(error);
                    let label = format!("{} · {detail}", t!("settings.network_error"));
                    (label, theme::ERROR)
                }
            };
            if matches!(status, NetworkServiceStatus::Running)
                && let Some(port) = state.discovery.get().local.port
            {
                label = format!("{label} · {port}");
            }
            text(label)
                .text_size(px(12.0))
                .text_color(theme::color(color))
        }))
        .into_element()
}

pub(super) fn network_actions(state: AppState) -> AnyElement {
    view()
        .flex_row()
        .flex_wrap()
        .justify_end()
        .gap_2()
        .px(px(16.0))
        .pb(px(14.0))
        .child(dynamic(move || match state.network_status.get() {
            NetworkServiceStatus::Stopped => {
                settings_button(t!("settings.start_server").to_string(), move || {
                    state.request_network_action(crate::app::NetworkAction::Start)
                })
            }
            NetworkServiceStatus::Failed(_) => {
                settings_button(t!("settings.restart_server").to_string(), move || {
                    state.request_network_action(crate::app::NetworkAction::Restart)
                })
            }
            NetworkServiceStatus::Running => view()
                .flex_row()
                .gap_2()
                .child(settings_button(
                    t!("settings.restart_server").to_string(),
                    move || state.request_network_action(crate::app::NetworkAction::Restart),
                ))
                .child(settings_button(
                    t!("settings.stop_server").to_string(),
                    move || state.request_network_action(crate::app::NetworkAction::Stop),
                ))
                .into_element(),
            _ => view().into_element(),
        }))
        .into_element()
}

#[cfg(target_os = "android")]
pub(super) fn local_network_permission_row(state: AppState) -> AnyElement {
    view()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_3()
            .px(px(16.0))
            .py(px(14.0))
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap_1()
                    .child(
                        text(t!("settings.network_permission_title").to_string())
                            .text_size(px(13.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::color(theme::TEXT)),
                    )
                    .child(
                        text(t!("settings.network_permission_hint").to_string())
                            .text_size(px(11.0))
                            .text_color(theme::color(theme::SECONDARY)),
                    ),
            )
            .child(settings_button(
                t!("settings.request_network_permission").to_string(),
                move || {
                    spawn(async move {
                        match crate::services::discovery::request_local_network_permission_from_settings().await {
                            Ok(true) => {
                                state.network_error_toast.set(None);
                                state.network_restart.update(|count| *count += 1);
                            }
                            Ok(false) => state.network_error_toast.set(Some(
                                localized_network_error("local_network_permission_required"),
                            )),
                            Err(error) => state.network_error_toast.set(Some(error)),
                        }
                    });
                },
            ))
            .into_element()
}

pub(super) fn settings_button(label: String, action: impl Fn() + 'static) -> AnyElement {
    button()
        .px(px(14.0))
        .py(px(9.0))
        .rounded_full()
        .bg(theme::color(theme::SURFACE))
        .hover(|style| style.bg(theme::color(theme::SURFACE_HOVER)))
        .active(|style| style.opacity(0.85))
        .accessibility_label(label.clone())
        .on_press(action)
        .child(
            text(label)
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::TEXT)),
        )
        .into_element()
}

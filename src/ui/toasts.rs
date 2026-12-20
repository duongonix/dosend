use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use nsh_base::{
    Anchor, ToastManager, ToastMotion, ToastOptions, ToastStackState, button, toast, toast_stack,
};
use nsh_core::{prelude::*, time::now};
use rust_i18n::t;
use uuid::Uuid;

use crate::ui::{
    icons::{Icon, icon},
    theme,
};

mod text;

static NEXT_TOAST_ID: AtomicU64 = AtomicU64::new(1);
const MAX_FRIEND_REQUEST_TOASTS: usize = 128;
const FRIEND_ACTION_TIMEOUT_MS: u64 = 65_000;
type ToastPayload = (SharedString, Option<Uuid>, ToastKind);
type PendingToast = (String, Option<Uuid>, ToastKind);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToastKind {
    Success,
    Error,
    Warning,
    Info,
    FriendRequest,
}

pub fn layer(state: crate::app::AppState) -> AnyElement {
    let manager = stored(ToastManager::<u64, ToastPayload>::new(ToastMotion::sonner()));
    let shown = signal(Vec::new());
    let stack_state = ToastStackState::new();
    let timer_started = stored(false);
    let observed = stored(HashMap::<&'static str, (String, ToastKind)>::new());
    let sync = move || {
        shown.set(manager.with(|manager| {
            manager
                .visible(3)
                .map(|(id, message, status)| (*id, message.clone(), status))
                .collect::<Vec<_>>()
        }));
    };

    if !timer_started.replace(true) {
        set_interval(Duration::from_millis(50), move || {
            let current_ms = crate::services::requests::now_ms();
            if let Some(started_at) = state.friend_action_started_at_ms.get_untracked() {
                if current_ms.saturating_sub(started_at) >= FRIEND_ACTION_TIMEOUT_MS {
                    state.friend_action_started_at_ms.set(None);
                    state.friend_action_generation.set(
                        state
                            .friend_action_generation
                            .get_untracked()
                            .wrapping_add(1),
                    );
                    state.friend_action_request.set(None);
                    state
                        .friend_request_result_toast
                        .set(Some("friend_request_timeout".to_owned()));
                    state.refresh_internet_friends();
                }
            }
            if let Some(navigate_at) = state.pending_friend_navigation_at_ms.get_untracked() {
                if navigate_at <= current_ms {
                    state.pending_friend_navigation_at_ms.set(None);
                    state.page.set(crate::app::Page::Devices);
                    state
                        .device_list_tab
                        .set(crate::app::DeviceListTab::Friends);
                    state.refresh_internet_friends();
                }
            }
            if manager.with(|manager| manager.advance(now(), stack_state.is_expanded()).changed) {
                sync();
            }
        });
    }

    view()
        .absolute()
        .inset_0()
        .z_index(120)
        .pointer_events(PointerEvents::BoxNone)
        .child(dynamic(move || {
            let mut pending = Vec::<PendingToast>::new();
            macro_rules! observe {
                ($source:literal, $message:expr, $kind:expr) => {{
                    let message: Option<String> = $message;
                    let kind: ToastKind = $kind;
                    let is_new = observed.with(|seen| match message.as_ref() {
                        Some(message) => {
                            let value = (message.clone(), kind);
                            if seen.get($source) == Some(&value) {
                                false
                            } else {
                                seen.insert($source, value);
                                true
                            }
                        }
                        None => {
                            seen.remove($source);
                            false
                        }
                    });
                    if is_new
                        && let Some(message) = message
                        && !pending.iter().any(|(old, request, old_kind)| {
                            old == &message && request.is_none() && *old_kind == kind
                        })
                    {
                        pending.push((message, None, kind));
                    }
                }};
            }

            let network_error = state.network_error_toast.get();
            observe!(
                "network_error",
                network_error.as_deref().map(network_error_message),
                ToastKind::Error
            );
            if network_error.is_some() {
                state.network_error_toast.set(None);
            }

            let qr_notice = state.qr_notice_toast.get();
            let (qr_message, qr_kind) = match qr_notice.as_deref() {
                Some("connected") => (Some(t!("qr.connected").to_string()), ToastKind::Success),
                Some("qr_saved") => (Some(t!("qr.saved").to_string()), ToastKind::Success),
                Some(code) => (
                    Some(crate::ui::dialogs::qr::qr_error_message(code)),
                    ToastKind::Error,
                ),
                None => (None, ToastKind::Info),
            };
            observe!("qr_notice", qr_message, qr_kind);
            if qr_notice.is_some() {
                state.qr_notice_toast.set(None);
            }

            let friend_result = state.friend_request_result_toast.get();
            let (friend_message, friend_kind) = friend_result
                .as_deref()
                .map(friend_result_message)
                .unwrap_or((None, ToastKind::Info));
            observe!("friend_result", friend_message, friend_kind);
            if friend_result.is_some() {
                state.friend_request_result_toast.set(None);
            }

            let friend_action = state.friend_action_message.get();
            let (friend_action_text, friend_action_kind) = friend_action
                .as_deref()
                .map(friend_action_notice)
                .unwrap_or((None, ToastKind::Error));
            observe!("friend_action", friend_action_text, friend_action_kind);
            if friend_action.is_some() {
                state.friend_action_message.set(None);
            }

            observe!(
                "settings_error",
                state
                    .settings_error
                    .get()
                    .as_deref()
                    .map(settings_error_message),
                ToastKind::Error
            );
            observe!(
                "pin_error",
                state.pin_error.get().as_deref().map(pin_error_message),
                ToastKind::Error
            );
            observe!(
                "pin_sender_error",
                state
                    .pin_sender_error
                    .get()
                    .as_deref()
                    .map(pin_sender_error_message),
                ToastKind::Error
            );
            let send_notice = state.send_notice.get();
            let send_kind = send_notice
                .as_deref()
                .map(send_notice_kind)
                .unwrap_or(ToastKind::Info);
            observe!("send_notice", send_notice, send_kind);
            observe!(
                "incoming_error",
                state
                    .incoming_error
                    .get()
                    .as_deref()
                    .map(incoming_error_message),
                ToastKind::Error
            );

            let manual_status = state.manual_connect_status.get();
            let (manual_message, manual_kind) = manual_status_notice(&manual_status)
                .map_or((None, ToastKind::Info), |notice| (Some(notice.0), notice.1));
            observe!("manual_connect", manual_message, manual_kind);

            let cloudflare_status = state.cloudflare_status.get();
            let (cloudflare_message, cloudflare_kind) = match cloudflare_status {
                crate::services::cloudflare::CloudflareRuntimeStatus::Failed(error) => {
                    (Some(cloudflare_error_message(&error)), ToastKind::Error)
                }
                _ => (None, ToastKind::Error),
            };
            observe!("cloudflare_status", cloudflare_message, cloudflare_kind);

            let request_state = state.request_state.get();
            let (request_message, request_kind) = match request_state {
                crate::domain::request::RequestState::Failed(_, error) => (
                    Some(t!(crate::ui::request_notice::error_key(error)).to_string()),
                    ToastKind::Error,
                ),
                crate::domain::request::RequestState::Expired(_) => (
                    Some(t!("request.expired_detail").to_string()),
                    ToastKind::Warning,
                ),
                _ => (None, ToastKind::Error),
            };
            observe!("request_state", request_message, request_kind);

            if let Some((message, kind)) = transfer_result_notice(state) {
                observe!("transfer_result", Some(message), kind);
            } else {
                observe!("transfer_result", None, ToastKind::Info);
            }

            let requests = state.friend_requests.get();
            let current_time = crate::services::requests::now_ms();
            let mut notified = state.notified_friend_request_toasts.get_untracked();
            let previous_notified = notified.clone();
            notified.retain(|id| {
                requests.iter().any(|request| {
                    request.id == *id
                        && request.state == "pending"
                        && request.expires_at > current_time
                })
            });
            for request in &requests {
                if request.state != "pending"
                    || request.expires_at <= current_time
                    || notified.contains(&request.id)
                {
                    continue;
                }
                let name = if request.display_name.trim().is_empty() {
                    t!("devices.unknown_name").to_string()
                } else {
                    request.display_name.clone()
                };
                let message = t!("devices.friend_request_toast", name = name).to_string();
                pending.push((message, Some(request.id), ToastKind::FriendRequest));
                notified.push(request.id);
            }
            if notified.len() > MAX_FRIEND_REQUEST_TOASTS {
                notified.drain(..notified.len() - MAX_FRIEND_REQUEST_TOASTS);
            }
            if notified != previous_notified {
                state.notified_friend_request_toasts.set(notified);
            }

            for (message, request_id, kind) in &pending {
                let id = NEXT_TOAST_ID.fetch_add(1, Ordering::Relaxed);
                let timeout = match kind {
                    ToastKind::Error | ToastKind::Warning | ToastKind::FriendRequest => 12,
                    ToastKind::Success | ToastKind::Info => 7,
                };
                let _ = manager.with(|manager| {
                    manager.push(
                        id,
                        (message.clone().into(), *request_id, *kind),
                        ToastOptions::timeout(Some(Duration::from_secs(timeout))),
                        now(),
                    )
                });
            }
            if !pending.is_empty() {
                sync();
            }
            view().hidden()
        }))
        .child(
            view()
                .absolute()
                .right(px(20.0))
                .bottom(px(20.0))
                .w(px(380.0))
                .max_w(relative(0.9))
                .pointer_events(PointerEvents::BoxNone)
                .child(
                    toast_stack()
                        .placement(Anchor::BottomRight)
                        .state(stack_state)
                        .w_full()
                        .child(each(
                            shown,
                            |(id, _, _)| *id,
                            move |item, _| {
                                let content = dynamic(move || {
                                    let (message, request_id, kind) = item.get().1;
                                    let (glyph, accent) = toast_visual(kind);
                                    let content = view()
                                        .w_full()
                                        .min_w(px(0.0))
                                        .flex_row()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(
                                            view()
                                                .flex_shrink_0()
                                                .p(px(6.0))
                                                .rounded_full()
                                                .bg(rgb(accent).opacity(0.12))
                                                .child(icon(glyph, 18.0, accent)),
                                        )
                                        .child(
                                            text(text::break_long_tokens(&message))
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .text_size(px(13.0))
                                                .text_color(theme::color(theme::TEXT)),
                                        )
                                        .into_element();
                                    if request_id.is_some() {
                                        button()
                                            .max_w(relative(1.0))
                                            .min_w(px(0.0))
                                            .px(px(0.0))
                                            .py(px(0.0))
                                            .bg(theme::color(theme::SURFACE_ELEVATED))
                                            .hover(|style| {
                                                style.bg(theme::color(theme::SURFACE_HOVER))
                                            })
                                            .accessibility_label(message)
                                            .on_press(move || {
                                                let (toast_id, (_, request_id, _), _) = item.get();
                                                if request_id.is_none() {
                                                    return;
                                                }
                                                state.pending_friend_navigation_at_ms.set(Some(
                                                    crate::services::requests::now_ms()
                                                        .saturating_add(250),
                                                ));
                                                manager.with(|manager| {
                                                    manager.dismiss(&toast_id, now())
                                                });
                                                sync();
                                            })
                                            .child(content)
                                            .into_element()
                                    } else {
                                        content
                                    }
                                });
                                toast()
                                    .transition_status(move || item.get().2)
                                    .accessibility_label(move || Some(item.get().1.0.clone()))
                                    .on_dismiss_request(move || {
                                        manager
                                            .with(|manager| manager.dismiss(&item.get().0, now()));
                                    })
                                    .w_full()
                                    .min_w(px(0.0))
                                    .flex_col()
                                    .rounded(px(10.0))
                                    .border(px(1.0))
                                    .border_color(move || rgb(toast_visual(item.get().1.2).1))
                                    .p(px(14.0))
                                    .bg(theme::color(theme::SURFACE_ELEVATED))
                                    .shadow_lg()
                                    .transition_all()
                                    .duration(200.0)
                                    .starting_class("opacity-0 translate-y-4")
                                    .ending_class("opacity-0 translate-y-2")
                                    .child(content)
                            },
                        )),
                ),
        )
        .into_element()
}

fn toast_visual(kind: ToastKind) -> (Icon, u32) {
    match kind {
        ToastKind::Success => (Icon::CheckCircle, theme::SUCCESS),
        ToastKind::Error => (Icon::AlertTriangle, theme::ERROR),
        ToastKind::Warning => (Icon::Info, theme::TOAST_WARNING),
        ToastKind::Info => (Icon::Bell, theme::INFO),
        ToastKind::FriendRequest => (Icon::User, theme::PINK),
    }
}

fn friend_result_message(value: &str) -> (Option<String>, ToastKind) {
    match value {
        "friend_request_accepted" => (
            Some(t!("devices.friend_request_accepted").to_string()),
            ToastKind::Success,
        ),
        "friend_request_declined" => (
            Some(t!("devices.friend_request_declined").to_string()),
            ToastKind::Info,
        ),
        "friend_request_timeout" => (
            Some(t!("devices.friend_request_timeout").to_string()),
            ToastKind::Error,
        ),
        "friend_removed" => (
            Some(t!("devices.friend_removed").to_string()),
            ToastKind::Success,
        ),
        "friend_blocked" => (
            Some(t!("devices.friend_blocked").to_string()),
            ToastKind::Success,
        ),
        _ => (Some(value.to_owned()), ToastKind::Info),
    }
}

fn friend_action_notice(value: &str) -> (Option<String>, ToastKind) {
    match value {
        "friend_request_sent" => (
            Some(t!("devices.friend_request_sent").to_string()),
            ToastKind::Success,
        ),
        "invalid_device_id" => (
            Some(t!("devices.friend_id_invalid").to_string()),
            ToastKind::Warning,
        ),
        "incoming_request_pending" | "incoming_request_coming" => (
            Some(t!("devices.friend_request_pending").to_string()),
            ToastKind::Warning,
        ),
        _ => (
            Some(t!("settings.cloudflare_registration_error", error = value).to_string()),
            ToastKind::Error,
        ),
    }
}

fn network_error_message(error: &str) -> String {
    let localized = match error {
        "mdns_unavailable" => Some(t!("settings.network_mdns_unavailable").to_string()),
        "endpoint_unavailable" => Some(t!("settings.network_endpoint_unavailable").to_string()),
        "local_network_permission_required" => {
            Some(t!("settings.network_permission_required").to_string())
        }
        "local_network_permission_error" => {
            Some(t!("settings.network_permission_error").to_string())
        }
        "network_stopped" => Some(t!("settings.network_stopped").to_string()),
        "network_changed" => Some(t!("settings.network_changed").to_string()),
        _ => None,
    };
    localized.unwrap_or_else(|| t!("settings.network_failure_detail", error = error).to_string())
}

fn settings_error_message(error: &str) -> String {
    match error {
        "folder_not_available" => t!("settings.folder_not_available").to_string(),
        "folder_picker_failed" => t!("settings.folder_picker_failed").to_string(),
        "pin_verifier_missing" => t!("settings.pin_verifier_missing").to_string(),
        "device_name_invalid" => t!("settings.device_name_invalid").to_string(),
        "session_storage_unavailable" => t!("settings.session_storage_unavailable").to_string(),
        _ if error.starts_with("settings storage:") => t!("settings.save_failed").to_string(),
        _ => error.to_owned(),
    }
}

fn pin_error_message(error: &str) -> String {
    match error {
        "pin_invalid" => t!("settings.pin_invalid").to_string(),
        "pin_mismatch" => t!("settings.pin_mismatch").to_string(),
        "pin_wrong" => t!("settings.pin_wrong").to_string(),
        _ => settings_error_message(error),
    }
}

fn pin_sender_error_message(error: &str) -> String {
    match error {
        "pin_wrong" => t!("settings.pin_wrong").to_string(),
        "pin_rate_limited" => t!("request.pin_rate_limited").to_string(),
        _ => t!("settings.pin_invalid").to_string(),
    }
}

fn incoming_error_message(error: &str) -> String {
    match error {
        "folder_not_available" => t!("settings.folder_not_available").to_string(),
        "request.accept_unavailable" => t!("request.accept_unavailable").to_string(),
        _ => t!(error).to_string(),
    }
}

fn send_notice_kind(message: &str) -> ToastKind {
    let info = [
        t!("send.duplicates_skipped").to_string(),
        t!("request.rejected").to_string(),
        t!("incoming.declined").to_string(),
    ];
    let warning = [
        t!("send.enter_text_first").to_string(),
        t!("send.select_items_and_device").to_string(),
        t!("send.drop_local_only").to_string(),
        t!("send.non_local_dropped_skipped").to_string(),
        t!("send.p2p_receiver_unavailable").to_string(),
        t!("send.p2p_cleanup_pending").to_string(),
        t!("request.expired_detail").to_string(),
        t!("incoming.no_live_sender").to_string(),
    ];
    if info.iter().any(|value| value == message) {
        ToastKind::Info
    } else if warning.iter().any(|value| value == message) {
        ToastKind::Warning
    } else {
        ToastKind::Error
    }
}

fn manual_status_notice(status: &crate::app::ManualConnectStatus) -> Option<(String, ToastKind)> {
    match status {
        crate::app::ManualConnectStatus::InvalidAddress => {
            Some((t!("discovery.invalid_ip").to_string(), ToastKind::Warning))
        }
        crate::app::ManualConnectStatus::Connected(details) => Some((
            t!("discovery.manual_verified", details = details).to_string(),
            ToastKind::Success,
        )),
        crate::app::ManualConnectStatus::Failed(code) => {
            Some((qr_error_message(code), ToastKind::Error))
        }
        _ => None,
    }
}

fn qr_error_message(code: &str) -> String {
    crate::ui::dialogs::qr::qr_error_message(code)
}

fn cloudflare_error_message(error: &str) -> String {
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

fn transfer_result_notice(state: crate::app::AppState) -> Option<(String, ToastKind)> {
    state.approved_transfer.with(|approved| {
        let session = approved.as_ref()?;
        let (message, kind) = match session.progress.status {
            crate::domain::transfer::Status::Completed => {
                (t!("transfer_screen.completed"), ToastKind::Success)
            }
            crate::domain::transfer::Status::Failed => {
                (t!("transfer_screen.failed"), ToastKind::Error)
            }
            crate::domain::transfer::Status::ConnectionLost => {
                (t!("transfer_screen.connection_lost"), ToastKind::Error)
            }
            crate::domain::transfer::Status::Cancelled => {
                (t!("transfer_screen.cancelled"), ToastKind::Warning)
            }
            _ => return None,
        };
        Some((message.to_string(), kind))
    })
}

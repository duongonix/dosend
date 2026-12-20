//! Global metadata request notice; independent of navigation and the sender's file draft.
use crate::{
    app::{AppState, requests},
    domain::{request::*, send::format_size},
    ui::{
        icons::{Icon, icon},
        theme::{self, color},
    },
};
use nsh_base::button;
use nsh_core::prelude::*;
use rust_i18n::t;

pub fn layer(state: AppState) -> AnyElement {
    dynamic(move || {
        let selected = state.incoming_visible.get();
        let incoming = state.incoming_requests.with(|queue| {
            queue
                .iter()
                .filter(|entry| {
                    entry.request.expires_at_unix_ms > crate::services::requests::now_ms()
                })
                .find(|entry| Some(entry.request.request_id) == selected)
                .or_else(|| {
                    queue.iter().find(|entry| {
                        entry.request.expires_at_unix_ms > crate::services::requests::now_ms()
                    })
                })
                .cloned()
        });
        if let Some(incoming) = incoming {
            let id = incoming.request.request_id;
            nsh_base::dialog()
                .key(format!("incoming-request-{id}"))
                .animation(nsh_core::ModalAnimation::None)
                .close_on_backdrop_press(false)
                .label(t!("request.incoming_title").to_string())
                .on_cancel(move || requests::respond_incoming(state, id, Decision::Rejected))
                .child(modal_content(incoming_panel(state, incoming.request)))
                .into_element()
        } else if state.request_visible.get()
            && !matches!(
                state.request_state.get(),
                RequestState::Idle | RequestState::Accepted(_)
            )
        {
            nsh_base::dialog()
                .key("outgoing-request-notice")
                .animation(nsh_core::ModalAnimation::None)
                .close_on_backdrop_press(false)
                .label(t!("request.outgoing_title").to_string())
                .on_cancel(move || state.request_visible.set(false))
                .child(dynamic(move || modal_content(outgoing_panel(state))))
                .into_element()
        } else {
            view().into_element()
        }
    })
    .into_element()
}

fn modal_content(content: AnyElement) -> AnyElement {
    view()
        .absolute()
        .inset_0()
        .z_index(100)
        .p_safe_area()
        .bg(rgb(0x000000).opacity(0.82))
        .child(
            view()
                .w_full()
                .h_full()
                .p(px(16.0))
                .items_center()
                .justify_center()
                .child(content),
        )
        .into_element()
}

fn panel() -> nsh_core::element::View {
    view()
        .w(px(420.0))
        .max_w(relative(1.0))
        .max_h(relative(0.94))
        .flex_col()
        .gap(px(12.0))
        .p(px(18.0))
        .rounded(px(28.0))
        .bg(color(theme::SURFACE_ELEVATED))
}

fn title(label: String) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(icon(Icon::Send, 24.0, theme::ORANGE))
        .child(
            text(label)
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(theme::TEXT)),
        )
}

fn description(value: String) -> impl IntoElement {
    text(value)
        .text_size(px(12.0))
        .text_color(color(theme::SECONDARY))
}

fn action(
    label: String,
    accent: u32,
    foreground: u32,
    run: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    button()
        .flex_shrink_0()
        .px(px(16.0))
        .py(px(16.5))
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(color(accent))
        .hover(|style| style.bg(color(theme::accent_hover(accent))))
        .accessibility_label(label.clone())
        .on_press(run)
        .child(
            text(label)
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(foreground)),
        )
}

fn incoming_panel(state: AppState, request: TransferRequest) -> AnyElement {
    let id = request.request_id;
    let size = request
        .total_size
        .map(format_size)
        .unwrap_or_else(|| t!("files.size_unavailable").to_string());
    panel()
        .test_id("incoming-request")
        .child(title(t!("request.incoming_title").to_string()))
        .child(description(
            t!(
                "request.incoming_from",
                device = request.sender_name,
                platform = request.sender_platform
            )
            .to_string(),
        ))
        .child(description(
            t!("request.summary", count = request.item_count, size = size).to_string(),
        ))
        .child(
            view()
                .flex_col()
                .gap(px(6.0))
                .children(request.items.into_iter().take(5).map(|item| {
                    view()
                        .h(px(30.0))
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(icon(Icon::File, 17.0, theme::ORANGE))
                        .child(
                            text(item.name)
                                .flex_1()
                                .min_w(px(0.0))
                                .number_of_lines(1)
                                .text_overflow(nsh_core::EllipsizeMode::Tail)
                                .text_size(px(12.0))
                                .text_color(color(theme::TEXT)),
                        )
                        .child(
                            text(
                                item.size_bytes
                                    .map(format_size)
                                    .unwrap_or_else(|| t!("files.unknown").to_string()),
                            )
                            .text_size(px(11.0))
                            .text_color(color(theme::SECONDARY)),
                        )
                })),
        )
        .child(when(
            move || request.item_count > 5,
            move || {
                description(
                    t!(
                        "request.more_items",
                        count = request.item_count.saturating_sub(5)
                    )
                    .to_string(),
                )
            },
        ))
        .child(
            view()
                .test_id("incoming-request-footer")
                .flex_row()
                .w_full()
                .flex_shrink_0()
                .justify_end()
                .gap(px(10.0))
                .pt(px(8.0))
                .child(
                    action(
                        t!("common.cancel").to_string(),
                        theme::ERROR,
                        0xFFFFFF,
                        move || requests::respond_incoming(state, id, Decision::Rejected),
                    )
                    .test_id("incoming-request-reject")
                    .disabled(move || state.incoming_response_busy.get() == Some(id)),
                )
                .child(
                    action(
                        t!("request.accept").to_string(),
                        theme::LIME,
                        theme::DARK,
                        move || requests::respond_incoming(state, id, Decision::Accepted),
                    )
                    .test_id("incoming-request-accept")
                    .disabled(move || {
                        state.incoming_response_busy.get() == Some(id)
                            || !state.can_accept_request()
                    }),
                ),
        )
        .into_element()
}

fn outgoing_panel(state: AppState) -> AnyElement {
    let status = state.request_state.get();
    let key = match status {
        RequestState::SendingRequest(_) => "request.sending",
        RequestState::WaitingForRecipient(_) => "request.waiting",
        RequestState::Failed(_, _) => "request.failed",
        RequestState::Expired(_) => "request.expired",
        RequestState::Cancelled(_) => "request.cancelled",
        _ => "request.waiting",
    };
    let detail = match status {
        RequestState::Failed(_, error) => t!(error_key(error)).to_string(),
        RequestState::WaitingForRecipient(_) => t!("request.ack_detail").to_string(),
        RequestState::Expired(_) => t!("request.expired_detail").to_string(),
        _ => t!("request.metadata_only").to_string(),
    };
    let can_retry = matches!(status, RequestState::Failed(_, _));
    panel()
        .test_id("outgoing-request")
        .child(title(t!(key).to_string()))
        .child(description(detail))
        .child(when(
            move || state.request_attempt.get().is_some(),
            move || {
                let device = state.request_attempt.with(|attempt| {
                    attempt
                        .as_ref()
                        .map(|a| a.device.name.clone())
                        .unwrap_or_default()
                });
                description(t!("request.to_device", device = device).to_string())
            },
        ))
        .child(
            view()
                .w_full()
                .flex_row()
                .items_center()
                .justify_end()
                .gap(px(10.0))
                .pt(px(8.0))
                .child(when(
                    move || can_retry,
                    move || {
                        action(
                            t!("request.retry").to_string(),
                            theme::LIME,
                            theme::DARK,
                            move || requests::submit(state),
                        )
                    },
                ))
                .child(when(
                    move || {
                        matches!(
                            status,
                            RequestState::WaitingForRecipient(_) | RequestState::SendingRequest(_)
                        )
                    },
                    move || {
                        action(
                            t!("request.stop_waiting").to_string(),
                            theme::ERROR,
                            0xFFFFFF,
                            move || requests::cancel_local(state),
                        )
                    },
                ))
                .child(action(
                    t!("common.close").to_string(),
                    theme::SURFACE_HOVER,
                    theme::TEXT,
                    move || state.request_visible.set(false),
                )),
        )
        .into_element()
}

pub(crate) fn error_key(error: RequestError) -> &'static str {
    match error {
        RequestError::InvalidRequest => "request.error_request_rejected",
        RequestError::ClockSkew => "request.error_clock",
        RequestError::IncompatibleMetadata => "request.error_metadata_format",
        RequestError::PinUnsupported => "request.error_pin_unsupported",
        RequestError::Timeout => "request.error_timeout",
        RequestError::Unreachable => "request.error_unreachable",
        RequestError::ConnectionLost => "transfer_screen.connection_lost",
        RequestError::CertificateMismatch => "request.error_certificate",
        RequestError::Busy => "request.error_busy",
        RequestError::Expired => "request.expired_detail",
        RequestError::UnsupportedVersion => "request.error_version",
        RequestError::TransportUnavailable => "request.error_transport",
        RequestError::RecipientMismatch => "request.error_recipient",
        RequestError::PolicyRejected => "request.error_policy",
        RequestError::UnsupportedStorage => "request.error_storage",
        RequestError::StorageUnavailable => "request.error_storage",
        RequestError::IntegrityMismatch => "request.error_integrity",
        RequestError::SourceChanged => "request.error_source",
        _ => "request.error_invalid",
    }
}

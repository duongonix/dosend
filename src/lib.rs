//! Dosend's shared Rust application and Native Shell UI.

#[macro_use]
extern crate rust_i18n;

i18n!("locales", fallback = "en");

pub mod app;
pub mod domain;
pub mod fixtures;
#[cfg(debug_assertions)]
pub use fixtures::transfer_preview::TransferPreview;
pub mod i18n;
pub mod services;
pub mod ui;

use nsh_base::theme;
use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;

use crate::domain::send::SendFlowStep;

#[native_module("dosend/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
    #[cfg(debug_assertions)]
    registry.register::<fixtures::transfer_preview::TransferPreview>();
    registry.assets(assets!());
}

/// Shared native root: mobile composition on Android/iOS and desktop on macOS/Windows/Linux.
#[component]
pub fn App() -> impl IntoElement {
    if cfg!(target_os = "windows") {
        nsh_core::element::set_color_scheme(nsh_core::platform::Appearance::Dark);
    }
    let state = app::AppState::new();
    services::updates::install(state);
    if !state.p2p_cleanup_ready.get_untracked() {
        let cleanup_state = state;
        spawn(async move {
            let mut last_error = None;
            let mut retry_seconds = 5_u64;
            loop {
                match services::cloudflare::cleanup_pending_transfer_requests().await {
                    Ok(()) => {
                        cleanup_state.p2p_cleanup_ready.set(true);
                        break;
                    }
                    Err(error) => {
                        if last_error.as_deref() != Some(error.as_str()) {
                            log::warn!("Pending P2P request cleanup is waiting: {error}");
                            last_error = Some(error);
                        }
                        timer(std::time::Duration::from_secs(retry_seconds)).await;
                        retry_seconds = retry_seconds.saturating_mul(2).min(300);
                    }
                }
            }
        });
    }
    services::discovery::install(state);
    if cfg!(any(target_os = "android", target_os = "ios")) {
        let back_state = state;
        on_back_press(move || match back_state.send_flow.get() {
            None => false,
            Some(SendFlowStep::ContentSelection) => {
                ui::send::close_flow(back_state);
                true
            }
            Some(SendFlowStep::TextComposition | SendFlowStep::RecipientSelection) => {
                ui::send::back_to_content(back_state);
                true
            }
            Some(SendFlowStep::IncomingTransfer) => {
                ui::send::close_flow(back_state);
                true
            }
            Some(SendFlowStep::Transferring | SendFlowStep::Completed) => {
                ui::send::finish_mobile_flow(back_state);
                true
            }
        });
    }
    ui::send::install_metadata_dispatcher(state);
    let content = move || {
        dynamic(move || {
            let _language = state.language.get();
            let shell = if cfg!(any(target_os = "android", target_os = "ios")) {
                ui::mobile::mobile_layout(state).into_element()
            } else {
                ui::desktop::desktop_layout(state).into_element()
            };

            view()
                .flex_1()
                .bg(move || theme().background)
                .text_color(move || theme().foreground)
                .child(shell)
                .child(ui::request_notice::layer(state))
                .child(ui::toasts::layer(state))
        })
    };

    app_window()
        .id("main")
        .attributes(ui::desktop::window_attributes())
        .content(content)
}

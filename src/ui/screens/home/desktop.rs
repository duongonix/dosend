use crate::{
    app::{AppState, DialogKind},
    ui::{components::action_card, icons::Icon},
};
use nsh_core::prelude::*;
use rust_i18n::t;

use super::{advertisement, network_banner};

pub fn desktop_home(state: AppState) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(20.0))
        .p(px(28.0))
        .child(quick_actions(state))
        .child(network_banner::banner(false))
        .child(advertisement::desktop_banner(state))
}

fn quick_actions(state: AppState) -> impl IntoElement {
    view().flex_row().gap(px(14.0)).children([
        action_card(
            t!("home.send_files").to_string(),
            t!("home.send_hint").to_string(),
            Icon::Upload,
            crate::ui::theme::LIME,
            move || super::super::super::send::open_flow(state),
        ),
        action_card(
            t!("home.connect").to_string(),
            t!("home.connect_hint").to_string(),
            Icon::Qr,
            crate::ui::theme::PINK,
            move || {
                state.manual_connect_request.set(None);
                state
                    .manual_connect_status
                    .set(crate::app::ManualConnectStatus::Idle);
                state.dialog.set(Some(DialogKind::QrScanner));
            },
        ),
        action_card(
            t!("home.qr_code").to_string(),
            t!("home.qr_hint").to_string(),
            Icon::Qr,
            crate::ui::theme::LAVENDER,
            move || state.dialog.set(Some(DialogKind::Qr)),
        ),
    ])
}

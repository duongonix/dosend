mod devices;
mod home;
mod settings_transport;
mod transfers;

use crate::app::{AppState, Page};
use nsh_core::prelude::*;

pub fn desktop_screen(state: AppState) -> AnyElement {
    match state.page.get() {
        Page::Home => home::desktop_home(state).into_element(),
        Page::Transfers => transfers::transfers_screen(state, false).into_element(),
        Page::History => transfers::history_screen(state, false).into_element(),
        Page::Devices => devices::devices_screen(state, false).into_element(),
        Page::Settings => devices::settings_screen(state, false).into_element(),
    }
}

pub fn mobile_screen(state: AppState) -> AnyElement {
    match state.page.get() {
        Page::Home => home::mobile_home(state).into_element(),
        Page::Transfers => transfers::transfers_screen(state, true).into_element(),
        Page::History => transfers::history_screen(state, true).into_element(),
        Page::Devices => devices::devices_screen(state, true).into_element(),
        Page::Settings => devices::settings_screen(state, true).into_element(),
    }
}

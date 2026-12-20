use std::{sync::mpsc, thread};

use crate::services::discovery::ble::{self, BootstrapInfo};

pub(super) use crate::services::discovery::windows_ble::WindowsBleProvider;
pub(super) use crate::services::discovery::windows_wifi_direct::WindowsWifiDirectProvider;

pub(super) struct WindowsProviders {
    pub(super) ble: Option<WindowsBleProvider>,
    pub(super) wifi_direct: Option<WindowsWifiDirectProvider>,
}

pub(super) fn spawn_windows_start(
    mut info: BootstrapInfo,
    visible: bool,
    wifi_direct_enabled: bool,
) -> (mpsc::Receiver<WindowsProviders>, mpsc::Sender<()>) {
    let (ready_tx, ready_rx) = mpsc::sync_channel(1);
    let (cancel_tx, cancel_rx) = mpsc::channel();
    if let Err(error) = thread::Builder::new()
        .name("dosend-win-discovery-start".to_owned())
        .spawn(move || {
            if cancelled(&cancel_rx) {
                return;
            }
            let wifi_direct = if wifi_direct_enabled {
                WindowsWifiDirectProvider::start(visible)
                    .map_err(|error| {
                        log::warn!("Windows Wi-Fi Direct unavailable: {error}");
                        error
                    })
                    .ok()
            } else {
                None
            };
            if cancelled(&cancel_rx) {
                return;
            }
            if wifi_direct.is_some() {
                info.capabilities |= ble::CAP_WIFI_DIRECT;
            }
            let ble = WindowsBleProvider::start(info, visible)
                .map_err(|error| {
                    log::warn!("Windows BLE unavailable: {error}");
                    error
                })
                .ok();
            if cancelled(&cancel_rx) {
                return;
            }
            let _ = ready_tx.send(WindowsProviders { ble, wifi_direct });
        })
    {
        log::warn!("Windows discovery startup worker unavailable: {error}");
    }
    (ready_rx, cancel_tx)
}

fn cancelled(cancel: &mpsc::Receiver<()>) -> bool {
    !matches!(cancel.try_recv(), Err(mpsc::TryRecvError::Empty))
}

pub(super) fn spawn_windows_ble_start(
    info: BootstrapInfo,
    visible: bool,
) -> mpsc::Receiver<Option<WindowsBleProvider>> {
    let (ready_tx, ready_rx) = mpsc::sync_channel(1);
    if let Err(error) = thread::Builder::new()
        .name("dosend-win-ble-refresh".to_owned())
        .spawn(move || {
            let provider = WindowsBleProvider::start(info, visible)
                .map_err(|error| log::warn!("Windows BLE unavailable: {error}"))
                .ok();
            let _ = ready_tx.send(provider);
        })
    {
        log::warn!("Windows BLE startup worker unavailable: {error}");
    }
    ready_rx
}

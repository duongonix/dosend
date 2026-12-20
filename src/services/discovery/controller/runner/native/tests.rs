use super::*;

#[test]
fn no_endpoint_keeps_native_discovery_stopped() {
    let identity = LocalIdentity::load_or_create("Stopped native fixture").unwrap();
    let mut radio = NativeDiscovery::start(&identity, None, true);
    assert!(!radio.is_available());
    assert!(radio.poll().is_empty());
    radio.restart(&identity, None, false);
    assert!(!radio.is_available());
}

#[cfg(target_os = "windows")]
#[test]
fn stopping_native_discovery_cancels_pending_startup() {
    let identity = LocalIdentity::load_or_create("Native stop fixture").unwrap();
    let mut radio = NativeDiscovery::stopped(identity.id);
    let (cancel_tx, cancel_rx) = mpsc::channel();
    let (_ready_tx, ready_rx) = mpsc::channel();
    radio.pending_start = Some(ready_rx);
    radio.pending_start_cancel = Some(cancel_tx);
    assert!(
        !radio.is_available(),
        "pending startup is not a ready provider"
    );
    radio.restart(&identity, None, false);
    assert!(cancel_rx.try_recv().is_ok());
    assert!(radio.pending_start.is_none());
}

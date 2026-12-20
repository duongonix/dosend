//! Explicit Windows-only verification: two native UI windows, real loopback rustls requests.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(all(target_os = "windows", debug_assertions))]
use nsh_core::prelude::*;

#[cfg(all(target_os = "windows", debug_assertions))]
#[component]
fn HandshakeVerification() -> impl IntoElement {
    use nsh_app_dosend::{
        app::{self, AppState, DialogKind},
        domain::send::SendFlowStep,
        services::discovery::{self, test_support::Peer},
        ui,
    };
    let peer = Peer::start();
    let reverse_peer = Peer::start();
    let reverse_id = reverse_peer.device.id;
    let receiver = AppState::new();
    receiver.notifications.set(false);
    app::requests::install_inbox(receiver, peer.inbox.clone(), peer.events.clone());
    receiver.discovery.update(|snapshot| {
        snapshot.local.id = Some(peer.device.id);
        snapshot.devices = vec![reverse_peer.device.clone()];
        snapshot.local.name = "Reverse request fixture".into();
        snapshot.local.platform = "Android".into();
        snapshot.status = discovery::DiscoveryStatus::Ready;
    });
    let sender = AppState::new();
    sender.notifications.set(false);
    app::requests::install_inbox(
        sender,
        reverse_peer.inbox.clone(),
        reverse_peer.events.clone(),
    );
    sender.discovery.update(|snapshot| {
        snapshot.local.id = Some(reverse_id);
        snapshot.local.name = "Windows verification sender".into();
        snapshot.status = discovery::DiscoveryStatus::Ready;
        snapshot.devices = vec![peer.device.clone()];
    });
    ui::send::install_metadata_dispatcher(sender);
    ui::send::install_metadata_dispatcher(receiver);
    sender.send_draft.update(|draft| {
        draft.add_text("Owned verification text".into());
    });
    sender.send_flow.set(Some(SendFlowStep::RecipientSelection));
    spawn(async move {
        timer(std::time::Duration::from_millis(700)).await;
        sender.dialog.set(Some(DialogKind::Send));
    });
    cleanup(move || {
        drop(peer);
        drop(reverse_peer);
    });
    nsh_core::element::set_color_scheme(nsh_core::platform::Appearance::Dark);
    view()
        .child(
            nsh_core::element::desktop::window()
                .id("main")
                .title("Dosend handshake sender")
                .attributes(ui::desktop::window_attributes())
                .content(move || {
                    view()
                        .flex_1()
                        .child(dynamic(move || {
                            let _language = sender.language.get();
                            ui::desktop::desktop_layout(sender)
                        }))
                        .child(ui::request_notice::layer(sender))
                }),
        )
        .child(
            nsh_core::element::desktop::window()
                .id("receiver")
                .title("Dosend handshake receiver")
                .attributes(ui::desktop::window_attributes())
                .content(move || {
                    view()
                        .on_key_down(move |event: &nsh_core::element::KeyEvent| {
                            if event.key.as_ref() == "F7" {
                                ui::send::open_flow_for_device(receiver, reverse_id);
                                receiver.send_draft.update(|draft| {
                                    draft.add_text("Owned reverse request".into());
                                });
                                receiver
                                    .send_flow
                                    .set(Some(SendFlowStep::RecipientSelection));
                            }
                        })
                        .flex_1()
                        .child(dynamic(move || {
                            let _language = receiver.language.get();
                            ui::desktop::desktop_layout(receiver)
                        }))
                        .child(ui::request_notice::layer(receiver))
                }),
        )
}

#[cfg(all(target_os = "windows", debug_assertions))]
fn main() -> std::process::ExitCode {
    nsh_platform_windows::run_app(
        nsh_platform_windows::AppSource::Rust(nsh_platform_windows::Root::of::<
            HandshakeVerification,
        >()),
        nsh_platform_windows::AppOptions {
            title: "Dosend handshake verification".into(),
            app_id: "com.dosend.handshake-verification".into(),
            size: (1100, 760),
            ..Default::default()
        },
    )
}

#[cfg(not(all(target_os = "windows", debug_assertions)))]
fn main() {
    eprintln!("Run this isolated verification example as a Windows debug build.");
}

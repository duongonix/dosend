//! Isolated Windows visual fixture; no networking or file-content transfer.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
#[cfg(all(target_os = "windows", debug_assertions))]
fn main() -> std::process::ExitCode {
    nsh_platform_windows::run_app(
        nsh_platform_windows::AppSource::Rust(nsh_platform_windows::Root::of::<
            nsh_app_dosend::TransferPreview,
        >()),
        nsh_platform_windows::AppOptions {
            title: "Dosend transfer UI fixture — no file transfer".into(),
            app_id: "com.dosend.transfer-ui-fixture".into(),
            size: (1100, 650),
            ..Default::default()
        },
    )
}
#[cfg(not(all(target_os = "windows", debug_assertions)))]
fn main() {
    eprintln!("This visual fixture requires a Windows debug build.");
}

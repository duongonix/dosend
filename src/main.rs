//! Runs the Rust application directly on the machine's native backend.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn main() -> impl std::process::Termination {
    env_logger::Builder::from_env(env_logger::Env::default())
        .filter_module("rtc_ice", log::LevelFilter::Info)
        .init();
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<nsh_app_dosend::App>()),
        platform::AppOptions {
            title: "Dosend".to_owned(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            app_id: "com.dosend.app".to_owned(),
            size: (800, 800),
            ..Default::default()
        },
    )
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
compile_error!(
    "This binary is the desktop runner; mobile targets use Native Shell's generated platform runner."
);

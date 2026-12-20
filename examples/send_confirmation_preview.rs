//! Windows visual harness for the real desktop UI; F6 locale, F7 scenario.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
#[cfg(target_os = "windows")]
#[path = "support/send_confirmation.rs"]
mod support;

#[cfg(target_os = "windows")]
use nsh_core::prelude::*;

#[cfg(target_os = "windows")]
#[component]
fn ConfirmationPreview() -> impl IntoElement {
    use nsh_app_dosend::{
        app::{AppLanguage, AppState},
        ui,
    };
    let state = AppState::new();
    ui::send::install_metadata_dispatcher(state);
    let scenario = signal(0usize);
    support::apply(state, 0);
    nsh_core::element::set_color_scheme(nsh_core::platform::Appearance::Dark);
    let mut attributes = nsh_core::desktop::WindowAttributes::default();
    let mut title_bar = nsh_core::desktop::TitleBarOptions::default();
    title_bar.style = nsh_core::desktop::TitleBarStyle::Hidden;
    title_bar.height = Some(px(44.0));
    attributes.title_bar = Some(title_bar);
    nsh_core::element::desktop::window()
        .id("main")
        .attributes(attributes)
        .content(move || {
            view()
                .flex_1()
                .on_key_down(move |event: &nsh_core::element::KeyEvent| {
                    if event.key.as_ref() == "F6" {
                        let language = if state.language.get() == AppLanguage::English {
                            AppLanguage::Vietnamese
                        } else {
                            AppLanguage::English
                        };
                        // Preview locale switches do not overwrite the user's saved setting.
                        nsh_app_dosend::i18n::set_locale(language.code());
                        state.language.set(language);
                    } else if event.key.as_ref() == "F7" {
                        scenario.update(|index| *index = (*index + 1) % support::SCENE_COUNT);
                        support::apply(state, scenario.get());
                    }
                })
                .child(dynamic(move || {
                    let _ = state.language.get();
                    ui::desktop::desktop_layout(state).into_element()
                }))
        })
}

#[cfg(target_os = "windows")]
fn main() -> std::process::ExitCode {
    support::initialize();
    nsh_platform_windows::run_app(
        nsh_platform_windows::AppSource::Rust(
            nsh_platform_windows::Root::of::<ConfirmationPreview>(),
        ),
        nsh_platform_windows::AppOptions {
            title: "Dosend confirmation preview".to_owned(),
            app_id: "com.dosend.confirmation-preview".to_owned(),
            size: (1100, 760),
            ..Default::default()
        },
    )
}

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("This visual verification harness is Windows-only.");
}

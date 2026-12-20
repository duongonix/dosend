use crate::{
    app::AppState,
    domain::send::ContentType,
    ui::{
        icons::{Icon, icon},
        theme,
    },
};
use nsh_base::button;
use nsh_core::prelude::*;
use rust_i18n::t;

use super::{begin_content_selection, choose_paths, close_flow, components};

pub fn desktop_dialog(state: AppState) -> AnyElement {
    let body =
        view()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .gap(px(13.0))
            .child(components::flow_header(
                t!("send.content_title").to_string(),
                move || close_flow(state),
                move || close_flow(state),
            ))
            .child(
                text(t!("send.choose_prompt").to_string())
                    .text_size(px(12.0))
                    .text_color(theme::color(theme::SECONDARY)),
            )
            .child(
                view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        view()
                            .flex_row()
                            .gap(px(10.0))
                            .child(components::content_card(
                                t!("send.files").to_string(),
                                t!("send.any_file_type").to_string(),
                                Icon::File,
                                move || begin_content_selection(state, ContentType::Files),
                            ))
                            .child(components::content_card(
                                t!("send.folders").to_string(),
                                t!("send.entire_folders").to_string(),
                                Icon::Folder,
                                move || begin_content_selection(state, ContentType::Folders),
                            )),
                    )
                    .child(
                        view()
                            .flex_row()
                            .gap(px(10.0))
                            .child(components::content_card(
                                t!("send.photos_videos").to_string(),
                                t!("send.media_types").to_string(),
                                Icon::Image,
                                move || begin_content_selection(state, ContentType::Media),
                            ))
                            .child(components::content_card(
                                t!("send.text_clipboard").to_string(),
                                t!("send.text_links_notes").to_string(),
                                Icon::Clipboard,
                                move || begin_content_selection(state, ContentType::Text),
                            )),
                    ),
            )
            .child(drop_zone(state))
            .child(view().flex_row().items_center().justify_end().child(
                components::secondary_button(t!("common.cancel").to_string(), move || {
                    close_flow(state)
                }),
            ));
    components::desktop_dialog(state, body)
}

pub fn mobile_screen(state: AppState) -> AnyElement {
    components::mobile_page(
        view()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .child(mobile_header(state))
            .child(
                scroll().flex_1().px(px(16.0)).child(
                    view()
                        .flex_col()
                        .gap(px(12.0))
                        .pb(px(18.0))
                        .child(
                            text(t!("send.choose_prompt").to_string())
                                .text_size(px(14.0))
                                .text_color(theme::color(theme::SECONDARY)),
                        )
                        .child(components::mobile_content_card(
                            t!("send.files").to_string(),
                            t!("send.any_file_type").to_string(),
                            Icon::File,
                            move || begin_content_selection(state, ContentType::Files),
                        ))
                        .child(components::mobile_content_card(
                            t!("send.folders").to_string(),
                            t!("send.entire_folders").to_string(),
                            Icon::Folder,
                            move || begin_content_selection(state, ContentType::Folders),
                        ))
                        .child(components::mobile_content_card(
                            t!("send.photos_videos").to_string(),
                            t!("send.media_types").to_string(),
                            Icon::Image,
                            move || begin_content_selection(state, ContentType::Media),
                        ))
                        .child(components::mobile_content_card(
                            t!("send.text_clipboard").to_string(),
                            t!("send.text_links_notes").to_string(),
                            Icon::Clipboard,
                            move || begin_content_selection(state, ContentType::Text),
                        ))
                        .child(busy_note(state)),
                ),
            ),
    )
    .into_element()
}

fn mobile_header(state: AppState) -> impl IntoElement {
    view()
        .h(px(58.0))
        .flex_row()
        .items_center()
        .gap_3()
        .px(px(16.0))
        .child(crate::ui::components::icon_button(
            Icon::ArrowLeft,
            t!("common.back").to_string(),
            move || close_flow(state),
        ))
        .child(
            text(t!("send.content_title").to_string())
                .text_size(px(19.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(theme::TEXT)),
        )
}

fn drop_zone(state: AppState) -> impl IntoElement {
    button()
        .p(px(20.0))
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .rounded(px(24.0))
        .bg(move || {
            theme::color(if state.send_drop_active.get() {
                theme::LIME
            } else {
                theme::SURFACE
            })
        })
        .hover(move |style| {
            style.bg(move || {
                theme::color(if state.send_drop_active.get() {
                    theme::accent_hover(theme::LIME)
                } else {
                    theme::SURFACE_HOVER
                })
            })
        })
        .on_file_drag_enter(move |_: &nsh_core::element::FileDragEvent| {
            state.send_drop_active.set(true)
        })
        .on_file_drag_leave(move || state.send_drop_active.set(false))
        .on_file_drop(move |event: &nsh_core::element::FileDropEvent| {
            super::handle_drop(state, &event.uris)
        })
        .accessibility_label(t!("send.drop_zone_label").to_string())
        .on_press(move || {
            choose_paths(
                state,
                ContentType::Files,
                crate::domain::send::SendFlowStep::ContentSelection,
            )
        })
        .child(dynamic(move || {
            icon(
                Icon::Upload,
                28.0,
                if state.send_drop_active.get() {
                    theme::DARK
                } else {
                    theme::TEXT
                },
            )
        }))
        .child(dynamic(move || {
            text(if state.send_drop_active.get() {
                t!("send.drop_to_add").to_string()
            } else {
                t!("send.drag_drop_here").to_string()
            })
            .text_size(px(13.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || {
                theme::color(if state.send_drop_active.get() {
                    theme::DARK
                } else {
                    theme::TEXT
                })
            })
        }))
        .child(
            text(t!("send.or_click_to_select").to_string())
                .text_size(px(10.5))
                .text_color(theme::color(theme::SECONDARY)),
        )
}

fn busy_note(state: AppState) -> impl IntoElement {
    dynamic(move || {
        if state.send_busy.get() {
            text(t!("send.reading_details").to_string())
                .text_size(px(11.0))
                .text_color(theme::color(theme::SECONDARY))
                .into_element()
        } else {
            view().hidden().into_element()
        }
    })
}

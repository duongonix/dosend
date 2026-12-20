use nsh_core::{
    element::{ImageSrc, svg},
    prelude::*,
};

#[derive(Clone, Copy)]
pub enum Icon {
    Home,
    Upload,
    Download,
    Qr,
    History,
    Desktop,
    Laptop,
    Phone,
    Tablet,
    Settings,
    Search,
    Refresh,
    More,
    Info,
    AlertTriangle,
    ChevronRight,
    ChevronDown,
    ArrowLeft,
    ArrowRight,
    Check,
    CheckCircle,
    Circle,
    Close,
    Pause,
    Play,
    Stop,
    File,
    Archive,
    Image,
    Camera,
    FileText,
    Video,
    Audio,
    Folder,
    Clipboard,
    Wifi,
    Shield,
    Clock,
    Send,
    Bell,
    User,
    Link,
    Plus,
    Monitor,
    Star,
}

pub fn icon(kind: Icon, size: f32, color: u32) -> impl IntoElement {
    let path = match kind {
        Icon::Home => r#"<path d="m3 10 9-7 9 7"/><path d="M5 9v11h14V9M9 20v-6h6v6"/>"#,
        Icon::Upload => r#"<path d="M12 16V4m0 0L7 9m5-5 5 5"/><path d="M5 15v5h14v-5"/>"#,
        Icon::Download => r#"<path d="M12 4v12m0 0 5-5m-5 5-5-5"/><path d="M5 16v4h14v-4"/>"#,
        Icon::Qr => {
            r#"<path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4z"/><path d="M14 14h2v2h-2zM18 14h2m-6 4h2m2-2v4"/>"#
        }
        Icon::History | Icon::Clock => r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>"#,
        Icon::Desktop | Icon::Monitor => {
            r#"<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8m-4-4v4"/>"#
        }
        Icon::Laptop => {
            r#"<rect x="5" y="4" width="14" height="11" rx="1.5"/><path d="M2.5 19h19l-1.5-4H4z"/>"#
        }
        Icon::Phone => {
            r#"<rect x="6" y="2.5" width="12" height="19" rx="2.5"/><path d="M10 18.5h4"/>"#
        }
        Icon::Tablet => {
            r#"<rect x="4" y="2.5" width="16" height="19" rx="2.5"/><path d="M11 18.5h2"/>"#
        }
        Icon::Settings => {
            r#"<path d="M4 6h7m4 0h5M4 12h3m4 0h9M4 18h9m4 0h3"/><circle cx="13" cy="6" r="2"/><circle cx="9" cy="12" r="2"/><circle cx="15" cy="18" r="2"/>"#
        }
        Icon::Search => r#"<circle cx="10.8" cy="10.8" r="6.8"/><path d="m16 16 4.5 4.5"/>"#,
        Icon::Refresh => {
            r#"<path d="M21 2v6h-6"/><path d="M3 12a9 9 0 0 1 15-6.7L21 8"/><path d="M3 22v-6h6"/><path d="M21 12a9 9 0 0 1-15 6.7L3 16"/>"#
        }
        Icon::More => {
            r#"<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>"#
        }
        Icon::Info => r#"<circle cx="12" cy="12" r="9"/><path d="M12 11v5m0-9h.01"/>"#,
        Icon::AlertTriangle => {
            r#"<path d="m10.3 3.9-8.4 14.5A2 2 0 0 0 3.6 21h16.8a2 2 0 0 0 1.7-2.6L13.7 3.9a2 2 0 0 0-3.4 0Z"/><path d="M12 9v4m0 4h.01"/>"#
        }
        Icon::ChevronRight => r#"<path d="m9 18 6-6-6-6"/>"#,
        Icon::ChevronDown => r#"<path d="m6 9 6 6 6-6"/>"#,
        Icon::ArrowLeft => r#"<path d="M20 12H5m6 6-6-6 6-6"/>"#,
        Icon::ArrowRight => r#"<path d="M4 12h15m-6-6 6 6-6 6"/>"#,
        Icon::Check => r#"<path d="m5 12 4 4L19 6"/>"#,
        Icon::CheckCircle => r#"<circle cx="12" cy="12" r="9"/><path d="m8 12 2.5 2.5L16 9"/>"#,
        Icon::Circle => r#"<circle cx="12" cy="12" r="9"/>"#,
        Icon::Close => r#"<path d="m6 6 12 12M18 6 6 18"/>"#,
        Icon::Pause => r#"<path d="M8 5h3v14H8zm5 0h3v14h-3z" fill="currentColor" stroke="none"/>"#,
        Icon::Play => r#"<path d="m8 5 11 7-11 7z" fill="currentColor" stroke="none"/>"#,
        Icon::Stop => {
            r#"<rect x="5" y="5" width="14" height="14" rx="2" fill="currentColor" stroke="none"/>"#
        }
        Icon::File => r#"<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v5h5M9 13h6m-6 4h6"/>"#,
        Icon::Archive => {
            r#"<path d="M4 4h16v5H4zM6 9v11h12V9m-8 4h4"/><path d="m9 3 1 2m3-2 1 2"/>"#
        }
        Icon::Camera => {
            r#"<path d="M8 6l2-3h4l2 3h3a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z"/><circle cx="12" cy="13" r="4"/>"#
        }
        Icon::Image => {
            r#"<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="8.5" cy="9" r="1.5"/><path d="m21 15-5-5L5 20"/>"#
        }
        Icon::FileText => r#"<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v5h5M9 13h6m-6 4h6"/>"#,
        Icon::Video => {
            r#"<rect x="3" y="5" width="13" height="14" rx="2"/><path d="m16 10 5-3v10l-5-3z"/>"#
        }
        Icon::Audio => {
            r#"<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>"#
        }
        Icon::Folder => r#"<path d="M3 6h7l2 2h9v11H3z"/>"#,
        Icon::Clipboard => {
            r#"<rect x="5" y="4" width="14" height="17" rx="2"/><path d="M9 4.5h6a1.5 1.5 0 0 0-1.5-2h-3A1.5 1.5 0 0 0 9 4.5zm0 6h6m-6 4h6"/>"#
        }
        Icon::Wifi => {
            r#"<path d="M5 9a11 11 0 0 1 14 0M8 12a6.5 6.5 0 0 1 8 0m-5 4h2"/><circle cx="12" cy="19" r=".7" fill="currentColor"/>"#
        }
        Icon::Shield => {
            r#"<path d="M12 22s8-4 8-11V5l-8-3-8 3v6c0 7 8 11 8 11z"/><path d="m9 12 2 2 4-4"/>"#
        }
        Icon::Send => r#"<path d="m22 2-7 20-4-9-9-4Z"/><path d="M22 2 11 13"/>"#,
        Icon::Bell => {
            r#"<path d="M18 8a6 6 0 0 0-12 0c0 7-3 7-3 9h18c0-2-3-2-3-9"/><path d="M10 21h4"/>"#
        }
        Icon::User => r#"<circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/>"#,
        Icon::Link => {
            r#"<path d="M10 13a5 5 0 0 0 7.1 0l2-2a5 5 0 0 0-7.1-7.1l-1.1 1.1"/><path d="M14 11a5 5 0 0 0-7.1 0l-2 2A5 5 0 0 0 12 20.1l1.1-1.1"/>"#
        }
        Icon::Plus => r#"<path d="M12 5v14m-7-7h14"/>"#,
        Icon::Star => {
            r#"<path d="m12 3 2.7 5.5 6.1.9-4.4 4.3 1 6.1-5.4-2.9-5.4 2.9 1-6.1-4.4-4.3 6.1-.9z"/>"#
        }
    };
    let markup = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\" color=\"#{color:06x}\" fill=\"none\" stroke=\"#{color:06x}\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\">{path}</svg>"
    );
    svg(ImageSrc::svg_markup(&markup)).w(px(size)).h(px(size))
}

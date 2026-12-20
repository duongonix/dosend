use crate::domain::DeviceKind;

pub(super) fn normalize_platform(platform: &str) -> String {
    match platform.to_ascii_lowercase().as_str() {
        "windows" => "Windows".to_owned(),
        "android" => "Android".to_owned(),
        "macos" => "macOS".to_owned(),
        "ios" => "iOS".to_owned(),
        "linux" => "Linux".to_owned(),
        _ => "Unknown".to_owned(),
    }
}

pub(super) fn parse_kind(kind: &str) -> DeviceKind {
    match kind.to_ascii_lowercase().as_str() {
        "phone" => DeviceKind::Phone,
        "tablet" => DeviceKind::Tablet,
        "desktop" => DeviceKind::Desktop,
        "laptop" => DeviceKind::Laptop,
        _ => DeviceKind::Unknown,
    }
}

pub(super) fn kind_name(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Phone => "phone",
        DeviceKind::Tablet => "tablet",
        DeviceKind::Desktop => "desktop",
        DeviceKind::Laptop => "laptop",
        DeviceKind::Unknown => "unknown",
    }
}

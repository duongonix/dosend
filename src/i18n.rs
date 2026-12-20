/// Change the process locale used by `t!`; callers also update a reactive signal
/// so the mounted UI is rebuilt with the new strings.
pub fn set_locale(language: &str) {
    rust_i18n::set_locale(language);
}

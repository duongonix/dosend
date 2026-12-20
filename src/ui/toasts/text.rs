/// Allow the native text layout to wrap long identifiers and URLs.
pub(super) fn break_long_tokens(message: &str) -> String {
    let mut result = String::with_capacity(message.len());
    let mut run = 0;
    for ch in message.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-') {
            if run == 16 {
                result.push('\u{200b}');
                run = 0;
            }
            run += 1;
        } else {
            run = 0;
        }
        result.push(ch);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_text_and_adds_breaks_to_long_tokens() {
        let message = "Lỗi kết nối: abcdefghijklmnopqrstuvwxyz0123456789";
        let wrapped = break_long_tokens(message);
        assert!(wrapped.contains('\u{200b}'));
        assert_eq!(wrapped.replace('\u{200b}', ""), message);
        assert_eq!(break_long_tokens("Đã lưu mã QR"), "Đã lưu mã QR");
    }
}

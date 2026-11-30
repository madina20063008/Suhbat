//! Uzbek phone number helpers: cleaning user input, formatting and validation.
//!
//! Numbers are stored as the 9 local digits (e.g. "901234567");
//! the +998 country code is shown separately in the UI.

/// Two-digit mobile operator codes accepted after +998.
pub const OPERATOR_CODES: &[&str] = &[
    "20", "33", "50", "55", "77", "88", "90", "91", "93", "94", "95", "97", "98", "99",
];

/// Keeps only the ASCII digits from `input`.
pub fn digits_only(input: &str) -> String {
    input.chars().filter(|c| c.is_ascii_digit()).collect()
}

/// Turns whatever the user typed or pasted into at most 9 local digits.
/// A full international number ("+998 90 123 45 67") has its 998 removed.
pub fn normalize(input: &str) -> String {
    let mut d = digits_only(input);
    if d.len() >= 12 && d.starts_with("998") {
        d.drain(..3);
    }
    d.truncate(9);
    d
}

/// "901234567" -> "90 123 45 67" (also works on partial input while typing).
pub fn format_local(digits: &str) -> String {
    let mut out = String::with_capacity(12);
    for (i, c) in digits.chars().enumerate() {
        if matches!(i, 2 | 5 | 7) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// "901234567" -> "+998 90 123 45 67"
pub fn format_international(digits: &str) -> String {
    format!("+998 {}", format_local(digits))
}

/// True for exactly 9 digits that start with a known operator code.
pub fn is_valid(digits: &str) -> bool {
    digits.len() == 9
        && digits.chars().all(|c| c.is_ascii_digit())
        && OPERATOR_CODES.contains(&&digits[..2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_spaces_and_symbols() {
        assert_eq!(normalize("90 123-45-67"), "901234567");
    }

    #[test]
    fn strips_country_code_from_pasted_number() {
        assert_eq!(normalize("+998 (90) 123 45 67"), "901234567");
    }

    #[test]
    fn local_number_starting_with_99_is_kept() {
        // 99 is an operator code, so "998..." with only 9 digits is a local number.
        assert_eq!(normalize("998123456"), "998123456");
    }

    #[test]
    fn limits_to_nine_digits() {
        assert_eq!(normalize("9012345678"), "901234567");
    }

    #[test]
    fn formats_while_typing() {
        assert_eq!(format_local("90"), "90");
        assert_eq!(format_local("901"), "90 1");
        assert_eq!(format_local("901234567"), "90 123 45 67");
        assert_eq!(format_international("901234567"), "+998 90 123 45 67");
    }

    #[test]
    fn validates_numbers() {
        assert!(is_valid("901234567"));
        assert!(is_valid("331234567"));
        assert!(!is_valid("90123456")); // too short
        assert!(!is_valid("121234567")); // unknown operator code
        assert!(!is_valid("90123456a"));
    }
}

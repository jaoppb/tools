//! Color values read from literals.

/// A color as `#rrggbb`, or `#rrggbbaa` when it is not opaque.
pub fn hex(r: f64, g: f64, b: f64, a: f64) -> String {
    let byte = |channel: f64| channel.round().clamp(0.0, 255.0) as u8;
    if (a - 255.0).abs() < 0.5 {
        format!("#{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b))
    } else {
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            byte(r),
            byte(g),
            byte(b),
            byte(a)
        )
    }
}

/// Whether `hex` is pure black or pure white (any alpha).
pub fn is_pure(hex: &str) -> bool {
    matches!(hex.get(..7), Some("#000000" | "#ffffff"))
}

/// The color of `0xRRGGBB` or `0xRRGGBBAA`, from the text of a `color!` argument.
pub fn from_literal(text: &str) -> Option<String> {
    let digits = text
        .trim()
        .strip_prefix("0x")
        .or_else(|| text.trim().strip_prefix("0X"))?;
    let digits: String = digits.chars().filter(|c| *c != '_').collect();
    match digits.len() {
        6 => Some(format!("#{}", digits.to_lowercase())),
        8 => Some(format!("#{}", digits.to_lowercase())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_become_hex() {
        assert_eq!(hex(10.0, 10.0, 10.0, 255.0), "#0a0a0a");
        assert_eq!(hex(255.0, 0.0, 0.0, 128.0), "#ff000080");
    }

    #[test]
    fn pure_colors_are_black_and_white_only() {
        assert!(is_pure("#000000") && is_pure("#ffffff") && is_pure("#ffffff80"));
        assert!(!is_pure("#0a0a0a"));
    }

    #[test]
    fn a_macro_argument_is_read_as_hex() {
        assert_eq!(from_literal(" 0x0A0a0A ").as_deref(), Some("#0a0a0a"));
        assert_eq!(from_literal("1234"), None);
    }
}

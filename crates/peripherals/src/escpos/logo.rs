//! The business's logo, which the Hub sends already as dots: the app neither downloads nor decodes
//! an image format.

use super::builder::EscposBuilder;
use super::graphic::Strip;
use base64::Engine;
use serde_json::Value;

/// The narrow roll's width, so the same logo fits both rolls.
const MAX_WIDTH_DOTS: u64 = 384;
const MAX_HEIGHT_DOTS: u64 = 200;

/// Puts the document's `logo` on paper drawn as an image. One that is malformed is left out with a
/// log line: a ticket must never fail because of its logo.
pub(super) fn print_logo(b: &mut EscposBuilder, data: &Value) {
    if b.profile().is_none() {
        return;
    }
    match data.get("logo").filter(|logo| !logo.is_null()).map(parse) {
        Some(Ok(logo)) => {
            b.logo(logo);
        }
        Some(Err(reason)) => {
            tracing::warn!(
                reason,
                "the document's logo is malformed; printing without it"
            );
        }
        None => {}
    }
}

/// `{width, height, data}`: `data` is base64 of `height` rows of `width / 8` bytes, each row's
/// leftmost dot in the high bit of its first byte, 1 for black.
fn parse(logo: &Value) -> Result<Strip, &'static str> {
    let size = |key, max| {
        logo.get(key)
            .and_then(Value::as_u64)
            .filter(|n| (1..=max).contains(n))
            .map(|n| n as usize)
    };
    let width = size("width", MAX_WIDTH_DOTS)
        .ok_or("`width` is not a whole number of dots from 1 to 384")?;
    let height = size("height", MAX_HEIGHT_DOTS)
        .ok_or("`height` is not a whole number of dots from 1 to 200")?;
    if !width.is_multiple_of(8) {
        return Err("`width` is not a multiple of 8 dots");
    }
    let encoded = logo
        .get("data")
        .and_then(Value::as_str)
        .ok_or("`data` is not a text")?;
    let bits = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| "`data` is not base64")?;
    if bits.len() != width / 8 * height {
        return Err("`data` is not `height` rows of `width / 8` bytes");
    }
    Ok(Strip {
        width,
        height,
        bits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_rows_become_the_strip_as_they_came() {
        let logo = json!({ "width": 16, "height": 2, "data": "gAEA/w==" });
        assert_eq!(
            parse(&logo),
            Ok(Strip {
                width: 16,
                height: 2,
                bits: vec![0x80, 0x01, 0x00, 0xff]
            })
        );
    }

    #[test]
    fn each_malformed_logo_says_what_is_wrong_with_it() {
        let cases = [
            (
                json!({ "width": 12, "height": 1, "data": "AAA=" }),
                "multiple of 8",
            ),
            (json!({ "width": 392, "height": 1, "data": "" }), "`width`"),
            (json!({ "width": 8, "height": 0, "data": "" }), "`height`"),
            (json!({ "width": 8, "height": 1, "data": "@" }), "base64"),
            (json!({ "width": 8, "height": 2, "data": "AA==" }), "rows"),
            (json!({ "width": 8, "height": 1, "data": 0 }), "`data`"),
        ];
        for (logo, reason) in cases {
            let got = parse(&logo).expect_err("malformed");
            assert!(got.contains(reason), "{logo}: {got}");
        }
    }
}

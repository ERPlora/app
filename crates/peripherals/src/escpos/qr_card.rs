//! The QR card of a table: what scanning does, the QR of the table's page and the table with its
//! zone under it, as the card of the A4 sheet lays them out.

use super::builder::{print_headline, print_wrapped, Align, EscposBuilder};
use super::fields::{is_truthy, str_field};

/// 35 mm: read from the seat, and with its white margin it still fits across the 58 mm roll.
const QR_CARD_SIDE_DOTS: usize = 280;

pub(super) fn render_qr_card(b: &mut EscposBuilder, data: &serde_json::Value) {
    b.set(Align::Center, true, false, false);
    if is_truthy(data, "scan") {
        print_wrapped(b, str_field(data, "scan", ""));
    }
    b.set(Align::Center, false, false, false);
    b.qr_of_side(str_field(data, "qr_data", ""), QR_CARD_SIDE_DOTS);
    if is_truthy(data, "title") {
        print_headline(b, Align::Center, str_field(data, "title", ""));
    }
    b.set(Align::Center, false, false, false);
    if is_truthy(data, "detail") {
        print_wrapped(b, str_field(data, "detail", ""));
    }
    b.cut();
}

/// A card is its code: without the address it opens it would send nobody anywhere.
pub(super) fn check_qr_card(data: &serde_json::Value) -> crate::Result<()> {
    if data
        .get("qr_data")
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.is_empty())
    {
        return Ok(());
    }
    Err(crate::PeripheralError::InvalidPayload(
        "a QR card carries the address its code opens in `qr_data`; this one has none".to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_card_without_the_address_its_code_opens_is_refused() {
        for data in [
            json!({ "title": "Mesa 4" }),
            json!({ "title": "Mesa 4", "qr_data": "" }),
            json!({ "title": "Mesa 4", "qr_data": 42 }),
        ] {
            let err = check_qr_card(&data).expect_err("a card without its code");
            assert_eq!(err.code(), "invalid_payload", "{data}");
        }
    }

    #[test]
    fn a_card_with_its_address_passes() {
        let data = json!({ "qr_data": "https://bar.erplora.com/p/bar/order/9f3K2xQ7aB" });
        assert!(check_qr_card(&data).is_ok());
    }
}

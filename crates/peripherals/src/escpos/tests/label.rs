use super::*;

/// The lines of a shelf label printed on a UTF-8 text printer of 58 mm, trimmed.
fn label_lines(data: &serde_json::Value) -> Vec<String> {
    let utf8 = text_mode::profile(PrintMode::Text, Encoding::Utf8, None, PaperWidth::Mm58);
    let printed = render_document_with(DocumentType::BarcodeLabel, data, Some(&utf8)).expect("a valid label");
    text_mode::utf8_lines(&printed.bytes).iter().map(|l| l.trim().to_string()).collect()
}

/// A label without its barcode, which the paper's reader in these tests cannot cut (its command has no fixed length).
fn prawns(price_per: serde_json::Value) -> serde_json::Value {
    json!({ "product_name": "Gambas", "price": 32.0, "locale": "es", "currency_symbol": "€", "price_per": price_per })
}

/// A product sold by a measure is priced for an amount of it, and its label says which: on the shelf, «32,00 €»
/// alone reads as the price of a portion.
#[test]
fn the_price_of_a_product_sold_by_a_measure_says_what_it_is_for() {
    assert!(label_lines(&prawns(json!("kg"))).contains(&"32,00 € / kg".to_string()));
    let mut saffron = prawns(json!("100 g"));
    saffron["price"] = json!(6.5);
    assert!(label_lines(&saffron).contains(&"6,50 € / 100 g".to_string()));
}

/// A price for units says nothing more, and a label from an older Hub (no `price_per`) or an odd one prints as it
/// always did.
#[test]
fn a_price_for_units_or_from_an_older_hub_prints_alone() {
    for nothing in [json!(""), json!(null), json!(3), json!(["kg"])] {
        let lines = label_lines(&prawns(nothing.clone()));
        assert!(lines.contains(&"32,00 €".to_string()), "{nothing}: {lines:#?}");
    }
    let mut older = prawns(json!("kg"));
    older.as_object_mut().unwrap().remove("price_per");
    assert!(label_lines(&older).contains(&"32,00 €".to_string()));
}

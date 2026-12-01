//! The currency symbol beside every amount, placed as the paper's language writes money.
use super::graphic::{graphic, right_edge};
use super::text_mode::{profile, utf8_lines};
use super::*;
use crate::escpos::builder::{Op, Style};
use crate::escpos::graphic::{draw, Strip};

/// A paid ticket with accented names, a discount and change.
fn ticket(locale: &str, symbol: serde_json::Value) -> serde_json::Value {
    json!({
        "business_name": "Bar Manolo",
        "receipt_id": "T-42",
        "date": "01/12/2026 21:55",
        "locale": locale,
        "currency_symbol": symbol,
        "items": [
            { "name": "Menú del día", "quantity": 2, "total": 22.0 },
            { "name": "Café", "quantity": 1, "total": 1.1 },
        ],
        "subtotal": 20.09,
        "tax_amount": 2.01,
        "discount": 1.0,
        "total": 22.1,
        "payment_method": "Efectivo",
        "paid": 30.0,
        "change": 7.9,
    })
}

/// The amounts of [`ticket`]: two lines, subtotal, tax, discount, total, paid and change.
const TICKET_AMOUNTS: usize = 8;

fn without_symbol(mut data: serde_json::Value) -> serde_json::Value {
    data.as_object_mut().expect("an object").remove("currency_symbol");
    data
}

fn cash_report(symbol: serde_json::Value) -> serde_json::Value {
    json!({
        "receipt_id": "S-7 (Z)",
        "date": "01/12/2026 23:10",
        "locale": "es",
        "currency_symbol": symbol,
        "opening_balance": 100.0,
        "transactions": [
            { "label": "Esperado", "amount": 250.0 },
            { "label": "Descuadre", "amount": -1.5 },
        ],
    })
}

fn shelf_label(symbol: serde_json::Value) -> serde_json::Value {
    json!({ "product_name": "Vino", "price": 7.5, "locale": "es", "currency_symbol": symbol })
}

fn utf8(width: PaperWidth) -> PrintProfile {
    profile(PrintMode::Text, Encoding::Utf8, None, width)
}

/// The paper of `doc` on a UTF-8 text printer of `width`, line by line as printed.
fn text_paper(doc: DocumentType, data: &serde_json::Value, width: PaperWidth) -> Vec<String> {
    let printed = render_document_with(doc, data, Some(&utf8(width))).expect("a valid document");
    utf8_lines(&printed.bytes)
}

fn assert_amounts(paper: &[String], expected: &[(&str, &str)]) {
    for (label, amount) in expected {
        let line = line_of(paper, label);
        assert!(line.ends_with(&format!(" {amount}")), "{label}: {line:?}");
    }
}

#[test]
fn spanish_paper_writes_the_symbol_after_every_amount() {
    let paper = text_paper(DocumentType::Receipt, &ticket("es", json!("€")), PaperWidth::Mm80);
    assert_amounts(
        &paper,
        &[
            ("2x Menú del día", "22,00 €"),
            ("1x Café", "1,10 €"),
            ("Subtotal", "20,09 €"),
            ("IVA", "2,01 €"),
            ("Descuento", "-1,00 €"),
            ("TOTAL", "22,10 €"),
            ("Efectivo", "30,00 €"),
            ("Cambio", "7,90 €"),
        ],
    );
}

#[test]
fn english_paper_writes_a_sign_symbol_right_before_the_digits() {
    let paper = text_paper(DocumentType::Receipt, &ticket("en", json!("€")), PaperWidth::Mm80);
    assert_amounts(
        &paper,
        &[
            ("2x Menú del día", "€22.00"),
            ("Subtotal", "€20.09"),
            ("VAT", "€2.01"),
            ("Discount", "-€1.00"),
            ("TOTAL", "€22.10"),
            ("Efectivo", "€30.00"),
            ("Change", "€7.90"),
        ],
    );
}

#[test]
fn english_paper_keeps_a_symbol_that_ends_in_a_letter_apart_from_the_digits() {
    for (symbol, total, discount) in [
        ("$", "$22.10", "-$1.00"),
        ("£", "£22.10", "-£1.00"),
        ("CHF", "CHF 22.10", "-CHF 1.00"),
        ("lei", "lei 22.10", "-lei 1.00"),
        ("kr.", "kr. 22.10", "-kr. 1.00"),
        ("R$ ", "R$ 22.10", "-R$ 1.00"),
    ] {
        let paper = text_paper(DocumentType::Receipt, &ticket("en", json!(symbol)), PaperWidth::Mm80);
        assert_amounts(&paper, &[("TOTAL", total), ("Discount", discount)]);
    }
}

#[test]
fn spanish_paper_writes_any_symbol_after_the_amount() {
    for symbol in ["$", "CHF", "lei", "EUROS"] {
        let paper = text_paper(DocumentType::Receipt, &ticket("es", json!(symbol)), PaperWidth::Mm80);
        assert_amounts(&paper, &[("TOTAL", &format!("22,10 {symbol}"))]);
    }
}

#[test]
fn only_amounts_carry_the_symbol_never_a_quantity_or_a_rate() {
    let paper = text_paper(DocumentType::Receipt, &ticket("es", json!("€")), PaperWidth::Mm80);
    assert_eq!(paper.join("\n").matches('€').count(), TICKET_AMOUNTS, "{paper:#?}");
    let mut kilos = ticket("es", json!("€"));
    kilos["items"] = json!([{ "name": "Jamón", "quantity": 0.35, "unit": "kg", "total": 7.0 }]);
    let paper = text_paper(DocumentType::Receipt, &kilos, PaperWidth::Mm80);
    assert!(line_of(&paper, "0,35").ends_with(" 7,00 €"), "{paper:#?}");
    assert_eq!(line_of(&paper, "0,35").matches('€').count(), 1);
}

#[test]
fn every_amount_with_its_symbol_ends_on_the_last_column_of_the_roll() {
    for width in [PaperWidth::Mm58, PaperWidth::Mm80] {
        for (locale, symbol) in [("es", "€"), ("en", "€"), ("en", "CHF"), ("es", "lei")] {
            let paper = text_paper(DocumentType::Receipt, &ticket(locale, json!(symbol)), width);
            let amounts: Vec<&String> = paper.iter().filter(|l| l.contains(symbol)).collect();
            assert_eq!(amounts.len(), TICKET_AMOUNTS, "{width:?} {symbol}: {paper:#?}");
            for line in amounts {
                assert_eq!(line.chars().count(), width.columns(), "{width:?}: {line:?}");
            }
        }
    }
}

/// Without a profile the paper is cp437: `€` prints as `EUR` and `£` as itself, and the accented
/// name used to leave its amount one column short.
#[test]
fn the_paper_without_a_profile_lines_the_symbol_up_on_its_32_columns() {
    for (symbol, printed) in [("€", "EUR"), ("£", "£"), ("$", "$")] {
        let paper = roll_lines(&render_document(DocumentType::Receipt, &ticket("es", json!(symbol))).unwrap());
        let amounts: Vec<&String> = paper.iter().filter(|l| l.ends_with(&format!(" {printed}"))).collect();
        assert_eq!(amounts.len(), TICKET_AMOUNTS, "{symbol}: {paper:#?}");
        for line in amounts {
            assert_eq!(line.chars().count(), LINE_WIDTH, "{symbol}: {line:?}");
        }
    }
}

#[test]
fn a_name_with_no_room_left_wraps_by_words_and_keeps_the_amount_whole() {
    let mut data = ticket("es", json!("€"));
    data["items"][0]["name"] = json!("Hamburguesa de buey con queso curado");
    let paper = text_paper(DocumentType::Receipt, &data, PaperWidth::Mm58);
    assert!(paper.iter().all(|l| l.chars().count() <= 32), "{paper:#?}");
    let at = paper
        .iter()
        .position(|l| l.starts_with("2x Hamburguesa"))
        .expect("the item");
    assert_eq!(paper[at], format!("2x Hamburguesa de buey{}22,00 €", " ".repeat(3)));
    assert_eq!(paper[at + 1], "con queso curado");
    assert_eq!(line_of(&paper, "TOTAL"), format!("TOTAL{}22,10 €", " ".repeat(20)));
}

#[test]
fn a_label_wraps_only_when_one_space_before_its_amount_no_longer_fits() {
    let mut data = cash_report(json!("€"));
    data["transactions"] = json!([
        { "label": "Propinas de la sala nueva", "amount": 1.0 },
        { "label": "Propinas de la sala nuevas", "amount": 1.0 },
    ]);
    let paper = text_paper(DocumentType::CashSessionReport, &data, PaperWidth::Mm58);
    assert!(paper.contains(&"Propinas de la sala nueva 1,00 €".to_string()), "{paper:#?}");
    let at = paper
        .iter()
        .position(|l| l.starts_with("Propinas de la sala") && !l.contains("nueva "))
        .expect("the wrapped figure");
    assert_eq!(paper[at], format!("Propinas de la sala{}1,00 €", " ".repeat(7)));
    assert_eq!(paper[at + 1], "nuevas");
}

/// A single word that leaves no room for the amount prints alone, and the amount under it.
#[test]
fn a_word_wider_than_the_room_puts_the_amount_on_its_own_line() {
    let mut data = cash_report(json!("€"));
    data["transactions"] = json!([{ "label": "Supercalifragilisticoespialidoso", "amount": 250.0 }]);
    let paper = text_paper(DocumentType::CashSessionReport, &data, PaperWidth::Mm58);
    let at = paper
        .iter()
        .position(|l| l.starts_with("Supercalifragilistico"))
        .expect("the figure");
    assert_eq!(paper[at], "Supercalifragilisticoespialidoso");
    assert_eq!(paper[at + 1], format!("{}250,00 €", " ".repeat(24)));
}

#[test]
fn the_full_invoice_breakdown_carries_the_symbol_in_its_columns() {
    let mut data = full_invoice();
    data["currency_symbol"] = json!("€");
    for width in [PaperWidth::Mm58, PaperWidth::Mm80] {
        let paper = text_paper(DocumentType::Invoice, &data, width);
        for rate in ["IVA 10%", "IVA 21%"] {
            let row = paper.iter().find(|l| l.starts_with(rate)).expect(rate);
            assert_eq!(row.chars().count(), width.columns(), "{row:?}");
            assert_eq!(row.matches('€').count(), 2, "the base and the tax, never the rate: {row:?}");
        }
    }
    let paper = roll_lines(&render_document(DocumentType::Invoice, &data).unwrap());
    for rate in ["IVA 10%", "IVA 21%"] {
        let row = paper.iter().find(|l| l.starts_with(rate)).expect(rate);
        assert_eq!(row.chars().count(), LINE_WIDTH, "{row:?}");
        assert_eq!(row.matches(" EUR").count(), 2, "{row:?}");
    }
}

#[test]
fn the_bill_carries_the_symbol_on_its_lines_and_totals() {
    let paper = text_paper(DocumentType::Prebill, &ticket("es", json!("€")), PaperWidth::Mm58);
    assert_eq!(paper.join("\n").matches('€').count(), 6, "{paper:#?}");
    assert_amounts(&paper, &[("2x Menú del día", "22,00 €"), ("Descuento", "-1,00 €"), ("TOTAL", "22,10 €")]);
}

#[test]
fn the_cash_report_carries_the_symbol_on_every_figure() {
    let paper = text_paper(DocumentType::CashSessionReport, &cash_report(json!("€")), PaperWidth::Mm58);
    assert_amounts(&paper, &[("Apertura", "100,00 €"), ("Esperado", "250,00 €"), ("Descuadre", "-1,50 €")]);
}

#[test]
fn the_shelf_label_price_carries_the_symbol() {
    let paper = text_paper(DocumentType::BarcodeLabel, &shelf_label(json!("€")), PaperWidth::Mm58);
    assert!(paper.iter().any(|l| l.trim() == "7,50 €"), "{paper:#?}");
}

#[test]
fn the_delivery_note_has_no_amount_to_carry_it() {
    let mut data = ticket("es", json!("€"));
    data["delivery_address"] = json!("Calle Mayor 3");
    let paper = text_paper(DocumentType::DeliveryNote, &data, PaperWidth::Mm58);
    assert!(!paper.join("\n").contains('€'), "{paper:#?}");
}

/// An older or odd producer never stops a ticket: what is not a usable symbol is ignored.
#[test]
fn a_symbol_that_is_missing_empty_too_long_or_not_text_leaves_the_paper_as_today() {
    let documents = [
        (DocumentType::Receipt, without_symbol(ticket("es", json!(null)))),
        (DocumentType::Invoice, full_invoice()),
        (DocumentType::Prebill, without_symbol(ticket("es", json!(null)))),
        (DocumentType::CashSessionReport, without_symbol(cash_report(json!(null)))),
        (DocumentType::BarcodeLabel, without_symbol(shelf_label(json!(null)))),
    ];
    for (doc, data) in documents {
        let today = render_document(doc, &data).unwrap();
        let today_text = render_document_with(doc, &data, Some(&utf8(PaperWidth::Mm80))).unwrap();
        for odd in [json!(""), json!("EUROS€"), json!(978), json!(["€"]), json!(null), json!({ "symbol": "€" })] {
            let mut with = data.clone();
            with["currency_symbol"] = odd.clone();
            assert_eq!(render_document(doc, &with).unwrap(), today, "{doc:?} {odd}");
            let text = render_document_with(doc, &with, Some(&utf8(PaperWidth::Mm80))).unwrap();
            assert_eq!(text, today_text, "{doc:?} {odd}");
        }
    }
}

#[test]
fn a_text_printer_whose_table_lacks_the_symbol_keeps_the_road_it_already_had() {
    let cp437 = profile(PrintMode::Text, Encoding::Cp437, None, PaperWidth::Mm80);
    let printed = render_document_with(DocumentType::Receipt, &ticket("es", json!("€")), Some(&cp437)).unwrap();
    assert_eq!(printed.path, PaperPath::Text, "the euro is written EUR, as it always was");
    let body = printed.bytes.strip_prefix(&[0x1b, 0x40, 0x1c, 0x2e]).expect("reset, single-byte mode");
    let amounts: Vec<String> = roll_lines(body).into_iter().filter(|l| l.ends_with(" EUR")).collect();
    assert_eq!(amounts.len(), TICKET_AMOUNTS, "{amounts:#?}");
    assert!(amounts.iter().all(|l| l.chars().count() == 48), "{amounts:#?}");

    let cp858 = profile(PrintMode::Text, Encoding::Cp858, None, PaperWidth::Mm80);
    let printed = render_document_with(DocumentType::Receipt, &ticket("en", json!("₹")), Some(&cp858)).unwrap();
    assert_eq!(printed.path, PaperPath::GraphicFallback, "a symbol the table lacks prints as an image");
}

/// The right edge of each amount line drawn alone in its style. Bold inks one dot further right,
/// as the printer's emphasised mode does, so the bold TOTAL ends one dot past the others.
#[test]
fn in_the_image_every_amount_and_its_symbol_end_on_the_same_dot() {
    for width in [PaperWidth::Mm58, PaperWidth::Mm80] {
        let profile = graphic(width, GraphicCommand::Raster);
        let ops = lay_out(DocumentType::Receipt, &ticket("es", json!("€")), Some(profile))
            .unwrap()
            .into_ops();
        let mut style = Style::default();
        let mut edges = Vec::new();
        for op in &ops {
            match op {
                Op::Style(s) => style = *s,
                Op::Text(text) if text.contains('€') => {
                    let mut image = Strip::new(width.dots(), 0);
                    draw(&[Op::Style(style), Op::Text(text.clone())], &profile, &mut image).expect("drawn");
                    edges.push(right_edge(&image, 0..image.height) - usize::from(style.bold));
                }
                _ => {}
            }
        }
        assert_eq!(edges.len(), TICKET_AMOUNTS, "{width:?}");
        assert!(edges.iter().all(|e| *e == edges[0]), "{width:?}: {edges:?}");
        assert!(edges[0] > width.dots() - 12, "{width:?}: in the last column, {edges:?}");
    }
}

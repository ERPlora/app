use super::*;

// ── The decimal mark of the paper ──────────────────────────────────────────────────────────
//
// The paper writes the numbers it composes itself (amounts, quantities, VAT rates) with the
// decimal mark of its language, as the business's screen does: «10,00» in Spanish, «10.00» in
// English. The language is the document's `locale`, the same one that picks the labels; a
// document without it prints the Spanish paper.

/// The bill of the reported case: two dishes, 10.00 with VAT included.
fn bill(locale: Option<&str>) -> serde_json::Value {
    let mut data = json!({
        "business_name": "Bar Manolo",
        "customer_name": "Mesa 4",
        "date": "28/11/2026 12:48",
        "items": [
            { "name": "Croquetas", "quantity": 1, "total": 8.5 },
            { "name": "Cafe", "quantity": 1, "total": 1.5 },
        ],
        "subtotal": 9.09,
        "tax_amount": 0.91,
        "total": 10.0,
    });
    if let Some(locale) = locale {
        data["locale"] = json!(locale);
    }
    data
}

/// The paper of `doc` read line by line, the QR commands stepped over.
fn lines(doc: DocumentType, data: &serde_json::Value) -> Vec<String> {
    roll_lines(&render_document(doc, data).expect("a valid document"))
        .into_iter()
        .map(|l| l.trim().to_string())
        .collect()
}

/// Whether a number with a decimal POINT («10.00», «0.35») is on the paper.
fn has_decimal_point(lines: &[String]) -> bool {
    lines.iter().any(|line| {
        let chars: Vec<char> = line.chars().collect();
        chars
            .windows(3)
            .any(|w| w[0].is_ascii_digit() && w[1] == '.' && w[2].is_ascii_digit())
    })
}

#[test]
fn a_spanish_bill_writes_its_amounts_with_a_comma() {
    let paper = lines(DocumentType::Prebill, &bill(Some("es")));
    assert!(line_of(&paper, "1x Croquetas").ends_with(" 8,50"), "{paper:#?}");
    assert!(line_of(&paper, "1x Cafe").ends_with(" 1,50"), "{paper:#?}");
    assert!(line_of(&paper, "Subtotal").ends_with(" 9,09"), "{paper:#?}");
    assert!(line_of(&paper, "IVA").ends_with(" 0,91"), "{paper:#?}");
    assert!(line_of(&paper, "TOTAL").ends_with(" 10,00"), "{paper:#?}");
}

#[test]
fn an_english_bill_keeps_the_decimal_point() {
    let paper = lines(DocumentType::Prebill, &bill(Some("en")));
    assert!(line_of(&paper, "Subtotal").ends_with(" 9.09"), "{paper:#?}");
    assert!(line_of(&paper, "TOTAL").ends_with(" 10.00"), "{paper:#?}");
}

/// A document without `locale` is the Spanish paper, its numbers included, and a regional
/// `en-GB` is English.
#[test]
fn the_mark_follows_the_same_language_as_the_labels() {
    let without = lines(DocumentType::Prebill, &bill(None));
    assert!(without.iter().any(|l| l == "CUENTA"), "{without:#?}");
    assert!(line_of(&without, "TOTAL").ends_with(" 10,00"), "{without:#?}");
    let regional = lines(DocumentType::Prebill, &bill(Some("en-GB")));
    assert!(line_of(&regional, "BILL").starts_with("BILL"), "{regional:#?}");
    assert!(line_of(&regional, "TOTAL").ends_with(" 10.00"), "{regional:#?}");
}

#[test]
fn a_spanish_ticket_writes_the_payment_and_change_with_a_comma() {
    let mut data = bill(Some("es"));
    data["receipt_id"] = json!("TICKET-2026-000001");
    data["payment_method"] = json!("Efectivo");
    data["paid"] = json!(5.0);
    data["change"] = json!(1.5);
    data["total"] = json!(3.5);
    let paper = lines(DocumentType::Receipt, &data);
    assert!(line_of(&paper, "TOTAL").ends_with(" 3,50"), "{paper:#?}");
    assert!(line_of(&paper, "Efectivo").ends_with(" 5,00"), "{paper:#?}");
    assert!(line_of(&paper, "Cambio").ends_with(" 1,50"), "{paper:#?}");
}

/// The rate of the VAT breakdown is written by the paper too: «IVA 5,2%», not «IVA 5.2%».
#[test]
fn a_spanish_invoice_writes_its_breakdown_and_rate_with_a_comma() {
    let mut data = full_invoice();
    data["locale"] = json!("es");
    data["tax_breakdown"] = json!([{ "rate": 5.2, "base": 10.0, "tax": 0.52 }]);
    let paper = lines(DocumentType::Invoice, &data);
    let row = line_of(&paper, "IVA 5,2%");
    assert!(row.contains(" 10,00") && row.ends_with(" 0,52"), "{paper:#?}");
}

#[test]
fn a_spanish_cash_report_writes_its_figures_with_a_comma() {
    let paper = lines(
        DocumentType::CashSessionReport,
        &json!({
            "locale": "es",
            "receipt_id": "CAJA-1 (X)",
            "date": "28/11/2026 12:53",
            "opening_balance": 50.0,
            "transactions": [
                { "label": "Ventas", "amount": 10.0 },
                { "label": "Esperado", "amount": 60.0 },
            ],
        }),
    );
    assert!(line_of(&paper, "Apertura").ends_with(" 50,00"), "{paper:#?}");
    assert!(line_of(&paper, "Ventas").ends_with(" 10,00"), "{paper:#?}");
    assert!(line_of(&paper, "Esperado").ends_with(" 60,00"), "{paper:#?}");
}

/// A dish sold by measure and a half ration are quantities the paper writes: «0,35 kg» and
/// «1,5x» in Spanish, as the screen of the till writes them.
#[test]
fn spanish_quantities_are_written_with_a_comma() {
    let chit = lines(
        DocumentType::KitchenOrder,
        &json!({
            "locale": "es",
            "items": [
                { "name": "Gambas al peso", "quantity": 0.35, "unit": "kg" },
                { "name": "Flan", "quantity": -0.5 },
            ],
        }),
    );
    assert!(chit.iter().any(|l| l == "0,35 kg Gambas al peso"), "{chit:#?}");
    assert!(chit.iter().any(|l| l == "-0,5x Flan"), "{chit:#?}");
    let note = lines(
        DocumentType::DeliveryNote,
        &json!({ "locale": "es", "items": [{ "name": "Jamon", "quantity": 1.5 }] }),
    );
    assert!(note.iter().any(|l| l == "1,5x Jamon"), "{note:#?}");
    let english = lines(
        DocumentType::KitchenOrder,
        &json!({ "locale": "en", "items": [{ "name": "Prawns", "quantity": 0.35, "unit": "kg" }] }),
    );
    assert!(english.iter().any(|l| l == "0.35 kg Prawns"), "{english:#?}");
}

/// A quantity the producer already wrote as text (the invoice sends it in the business's
/// language) prints as it came: the paper only writes the numbers it formats itself.
#[test]
fn a_quantity_sent_as_text_prints_as_it_came() {
    let mut data = bill(Some("es"));
    data["items"] = json!([{ "name": "Queso", "quantity": "1.234,5", "total": 12.0 }]);
    let paper = lines(DocumentType::Prebill, &data);
    assert!(line_of(&paper, "1.234,5x Queso").ends_with(" 12,00"), "{paper:#?}");
}

#[test]
fn a_spanish_shelf_label_writes_its_price_with_a_comma() {
    let label = lines(
        DocumentType::BarcodeLabel,
        &json!({ "locale": "es", "product_name": "Te verde", "price": 2.5 }),
    );
    assert!(label.iter().any(|l| l == "2,50"), "{label:#?}");
}

/// **Every document the paper composes, in Spanish, without a single decimal point.** The sweep
/// is what keeps a new figure on any of them from coming back with a point; the same documents in
/// English must show one, or the sweep would pass on paper that prints no numbers at all.
#[test]
fn no_spanish_document_prints_a_decimal_point() {
    let documents = |locale: &str| {
        let mut invoice = full_invoice();
        invoice["tax_breakdown"] = json!([{ "rate": 5.2, "base": 10.0, "tax": 0.52 }]);
        let mut ticket = bill(Some(locale));
        ticket["paid"] = json!(20.0);
        ticket["change"] = json!(10.0);
        let weighed = json!([{ "name": "Gambas", "quantity": 0.35, "unit": "kg" }]);
        let mut all = vec![
            (DocumentType::Prebill, bill(Some(locale))),
            (DocumentType::Receipt, ticket),
            (DocumentType::Invoice, invoice),
            (DocumentType::KitchenOrder, json!({ "items": weighed })),
            (DocumentType::DeliveryNote, json!({ "items": [{ "name": "Jamon", "quantity": 1.5 }] })),
            (DocumentType::BarcodeLabel, json!({ "product_name": "Te", "price": 2.5 })),
            (
                DocumentType::CashSessionReport,
                json!({ "opening_balance": 50.5, "transactions": [{ "label": "Ventas", "amount": 9.9 }] }),
            ),
        ];
        for (_, data) in &mut all {
            data["locale"] = json!(locale);
        }
        all
    };
    for (doc, data) in documents("es") {
        let paper = lines(doc, &data);
        assert!(!has_decimal_point(&paper), "{doc:?} in Spanish:\n{paper:#?}");
    }
    for (doc, data) in documents("en") {
        let paper = lines(doc, &data);
        assert!(has_decimal_point(&paper), "{doc:?} in English shows no number:\n{paper:#?}");
    }
}

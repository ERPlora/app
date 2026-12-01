use super::*;

// ── The payment and the words of the paper ─────────────────────────────────────────────────
//
// The paper says what the screen's ticket says: the payment method with the amount handed over
// («Tarjeta 2,20», «Efectivo 5,00») and the change only when there is any — never «Entregado»
// under a card payment. And in Spanish the fiscal paper is a «tique», as everywhere else in the
// product: never «ticket» nor the Catalan «tiquet».

/// A ticket of 2.20 charged with `method`, handing over `paid` with `change` back.
fn charged(locale: &str, method: Option<&str>, paid: Option<f64>, change: f64) -> serde_json::Value {
    let mut data = json!({
        "locale": locale,
        "business_name": "Bar Manolo",
        "receipt_id": "T-2026-000002",
        "date": "28/11/2026 19:03",
        "items": [{ "name": "Cafe", "quantity": 1, "total": 2.2 }],
        "total": 2.2,
        "change": change,
    });
    if let Some(method) = method {
        data["payment_method"] = json!(method);
    }
    if let Some(paid) = paid {
        data["paid"] = json!(paid);
    }
    data
}

/// The paper of a receipt, line by line, trimmed.
fn receipt_lines(data: &serde_json::Value) -> Vec<String> {
    roll_lines(&render_document(DocumentType::Receipt, data).expect("a valid receipt"))
        .into_iter()
        .map(|l| l.trim().to_string())
        .collect()
}

fn mentions(lines: &[String], word: &str) -> bool {
    lines.iter().any(|l| l.contains(word))
}

#[test]
fn a_card_payment_prints_the_method_with_its_amount_and_nothing_handed_over() {
    let paper = receipt_lines(&charged("es", Some("Tarjeta"), Some(2.2), 0.0));
    assert!(line_of(&paper, "Tarjeta").ends_with(" 2,20"), "{paper:#?}");
    assert!(!mentions(&paper, "Entregado"), "a card hands nothing over:\n{paper:#?}");
    assert!(!mentions(&paper, "Pago:"), "the method is the line, not a label of its own:\n{paper:#?}");
    assert!(!mentions(&paper, "Cambio"), "no change without change:\n{paper:#?}");
}

#[test]
fn a_cash_payment_prints_what_was_handed_over_and_the_change() {
    let paper = receipt_lines(&charged("es", Some("Efectivo"), Some(5.0), 2.8));
    assert!(line_of(&paper, "Efectivo").ends_with(" 5,00"), "{paper:#?}");
    assert!(line_of(&paper, "Cambio").ends_with(" 2,80"), "{paper:#?}");
    assert!(!mentions(&paper, "Entregado"), "{paper:#?}");
}

/// A split payment arrives as one name («Efectivo + Tarjeta») and one amount: one line.
#[test]
fn a_split_payment_prints_its_methods_on_one_line() {
    let paper = receipt_lines(&charged("es", Some("Efectivo + Tarjeta"), Some(3.0), 0.8));
    assert!(line_of(&paper, "Efectivo + Tarjeta").ends_with(" 3,00"), "{paper:#?}");
    assert!(line_of(&paper, "Cambio").ends_with(" 0,80"), "{paper:#?}");
}

#[test]
fn an_english_card_payment_reads_as_the_english_screen() {
    let paper = receipt_lines(&charged("en", Some("Card"), Some(2.2), 0.0));
    assert!(line_of(&paper, "Card").ends_with(" 2.20"), "{paper:#?}");
    assert!(!mentions(&paper, "Tendered") && !mentions(&paper, "Payment:"), "{paper:#?}");
}

/// The payment line is the method's, as each row on the screen is a payment's: a sale nobody paid
/// for (a comped one comes with no method name and 0 handed over) prints no payment line, and a
/// method without an amount still says how it was paid.
#[test]
fn a_payment_line_needs_its_method_and_takes_the_amount_when_there_is_one() {
    for unnamed in [None, Some(" ")] {
        let mut data = charged("es", unnamed, Some(0.0), 0.0);
        data["total"] = json!(0.0);
        let paper = receipt_lines(&data);
        let zeros = paper.iter().filter(|l| l.ends_with("0,00")).count();
        assert_eq!(zeros, 1, "only the TOTAL says 0,00:\n{paper:#?}");
        assert!(!mentions(&paper, "Pago"), "{paper:#?}");
    }
    let unpaid = receipt_lines(&charged("es", Some("Bizum"), None, 0.0));
    assert!(unpaid.iter().any(|l| l == "Bizum"), "{unpaid:#?}");
}

/// What another app added to the payment (a tip) is its own line, under what was handed over
/// and before the change, as the screen's ticket says it: never inside the sale's total.
#[test]
fn a_tip_prints_under_what_was_handed_over_and_before_the_change() {
    let mut data = charged("es", Some("Efectivo"), Some(5.0), 2.3);
    data["added"] = json!([{ "label": "Propina", "amount": 0.5 }]);
    let paper = receipt_lines(&data);
    let at = |label: &str| paper.iter().position(|l| l.starts_with(label)).unwrap_or(usize::MAX);
    assert!(line_of(&paper, "Propina").ends_with(" 0,50"), "{paper:#?}");
    assert!(line_of(&paper, "TOTAL").ends_with(" 2,20"), "{paper:#?}");
    assert!(at("Efectivo") < at("Propina") && at("Propina") < at("Cambio"), "{paper:#?}");

    let mut card = charged("es", Some("Tarjeta"), Some(2.7), 0.0);
    card["added"] = json!([{ "label": "Propina", "amount": 0.5 }, { "label": " ", "amount": 1.0 }]);
    let paper = receipt_lines(&card);
    assert!(line_of(&paper, "Propina").ends_with(" 0,50"), "{paper:#?}");
    assert!(!paper.iter().any(|l| l.ends_with("1,00")), "a row without a name prints nothing:\n{paper:#?}");
}

#[test]
fn spanish_paper_calls_the_fiscal_paper_a_tique() {
    let paper = receipt_lines(&charged("es", Some("Tarjeta"), Some(2.2), 0.0));
    assert!(paper.iter().any(|l| l == "Tique: T-2026-000002"), "{paper:#?}");
    let bill = roll_lines(
        &render_document(
            DocumentType::Prebill,
            &json!({ "locale": "es", "items": [{ "name": "Cafe", "quantity": 1, "total": 2.2 }] }),
        )
        .expect("a valid bill"),
    )
    .join(" ");
    assert!(bill.contains("El tique fiscal se entrega al cobrar."), "{bill}");
}

/// Whether `word` is on the paper as a word of its own, whatever its case: «Etiqueta» carries
/// «tiquet» inside it and is not the word.
fn says_word(lines: &[String], word: &str) -> bool {
    lines.iter().any(|line| {
        line.split(|c: char| !c.is_alphanumeric())
            .any(|w| w.eq_ignore_ascii_case(word) || w.eq_ignore_ascii_case(&format!("{word}s")))
    })
}

/// **Every document in Spanish, without «ticket» or «tiquet».** The sweep keeps a new label of
/// the catalogue from bringing either word back; the English receipt has to say «Ticket», or the
/// sweep would pass on paper that names nothing.
#[test]
fn no_spanish_document_says_ticket_or_tiquet() {
    let item = json!([{ "name": "Cafe", "quantity": 1, "total": 2.2 }]);
    let documents = |locale: &str| {
        let mut invoice = full_invoice();
        invoice["locale"] = json!(locale);
        vec![
            (DocumentType::Receipt, charged(locale, Some("Efectivo"), Some(5.0), 2.8)),
            (DocumentType::Invoice, invoice),
            (DocumentType::Prebill, json!({ "locale": locale, "items": item })),
            (DocumentType::KitchenOrder, json!({ "locale": locale, "items": item })),
            (DocumentType::DeliveryNote, json!({ "locale": locale, "items": item })),
            (DocumentType::CashSessionReport, json!({ "locale": locale, "receipt_id": "C-1 (Z)" })),
            (DocumentType::Generic, json!({ "locale": locale })),
        ]
    };
    for (doc, data) in documents("es") {
        let paper = roll_lines(&render_document(doc, &data).expect("a valid document"));
        for word in ["ticket", "tiquet"] {
            assert!(!says_word(&paper, word), "{doc:?} in Spanish says «{word}»:\n{paper:#?}");
        }
    }
    let (doc, english) = documents("en").remove(0);
    let paper = roll_lines(&render_document(doc, &english).expect("a valid receipt"));
    assert!(says_word(&paper, "ticket"), "the English receipt names its number:\n{paper:#?}");
}

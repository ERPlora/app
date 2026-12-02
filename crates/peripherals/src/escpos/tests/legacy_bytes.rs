//! **Without a profile the paper does not change by one byte.**
//!
//! A hub or a web client older than the print profile sends no profile, and the venue's printer
//! must keep receiving exactly what it printed before. The fixtures in `legacy_bytes/` were
//! captured from the renderer as it was before the profile existed; nothing regenerates them.
use super::*;

/// A ticket with every field the receipt reads: both QRs, a duplicate mark, menu components,
/// supplements, a note, a payment with change, and text with accents, a dash and a euro.
fn receipt() -> serde_json::Value {
    json!({
        "qr_heading": "QR tributario:",
        "qr_data": "https://www2.agenciatributaria.gob.es/wlpl/TIKE-CONT/ValidarQR?nif=B11111111&numserie=T-42&fecha=01-12-2026&importe=23.10",
        "qr_legend": "VERI*FACTU",
        "business_name": "Bar Manolo — Café",
        "business_address": "Calle Mayor 3, 28013 Madrid, una dirección bastante larga para partirla",
        "vat_number": "B11111111",
        "phone": "910000000",
        "duplicate": true,
        "receipt_id": "T-42",
        "date": "01/12/2026 10:30",
        "cashier": "Ana",
        "customer_name": "Talleres Paco SL",
        "items": [
            { "name": "Menú del día", "quantity": 2, "total": 22.0,
              "components": ["Ensalada", "Albóndigas con un nombre muy largo que no cabe en la línea"] },
            { "name": "Café", "quantity": 1, "total": 1.1, "modifiers": [{ "name": "Leche de avena" }] },
            { "name": "CRUSTÁCEOS", "quantity": 0.35, "unit": "kg", "total": 7.0, "notes": "sin sal" }
        ],
        "subtotal": 25.0,
        "tax_amount": 2.5,
        "discount": 1.0,
        "total": 26.5,
        "payment_method": "Efectivo",
        "paid": 30.0,
        "change": 3.5,
        "claim_note": "Pide tu factura en este enlace o con el localizador",
        "claim_qr_data": "https://hub.example/claim/ABC123",
        "claim_locator": "ABC-123",
        "receipt_header": "Bienvenidos",
        "receipt_footer": "Precios en € con IVA incluido…",
        "promo_note": "Déjanos tu opinión",
        "promo_qr": "https://g.page/r/bar-manolo/review",
    })
}

/// One document per type, with every field its renderer reads, so a change to any line of any
/// renderer shows up here.
pub(super) fn documents() -> Vec<(&'static str, DocumentType, serde_json::Value)> {
    let receipt = receipt();
    let mut receipt_en = receipt.clone();
    receipt_en["locale"] = json!("en");
    let mut invoice = full_invoice();
    invoice["date"] = json!("01/12/2026 10:30");
    invoice["tax_breakdown"][1]["label"] = json!("RE 5,2% recargo de equivalencia");
    let kitchen = json!({
        "receipt_id": "42",
        "priority": "HIGH",
        "allergy": "ALERGIA: frutos secos",
        "label": "Mesa 4",
        "waiter": "Luis",
        "round_number": 2,
        "time": "21:15",
        "items": [
            { "name": "Croquetas", "quantity": 2, "modifiers": [{ "name": "Sin gluten, por favor, que es celíaco" }], "notes": "bien hechas" },
            { "name": "Hamburguesa", "quantity": 1, "combo_ref": "c1", "combo_name": "Menú burger" },
            { "name": "Patatas", "quantity": 1, "combo_ref": "c1" }
        ],
    });
    let prebill = json!({
        "business_name": "Bar Manolo",
        "business_address": "Calle Mayor 3",
        "customer_name": "Mesa 4",
        "date": "01/12/2026 10:30",
        "items": [{ "name": "Caña", "quantity": 3, "total": 6.0, "notes": "fría" }],
        "subtotal": 5.45,
        "tax_amount": 0.55,
        "total": 6.0,
    });
    let delivery = json!({
        "receipt_id": "A-7",
        "customer_name": "Talleres Paco SL",
        "delivery_address": "Polígono 5",
        "items": [{ "name": "Caja de vino", "quantity": 2 }],
    });
    let cash = json!({
        "receipt_id": "S-9 (Z)",
        "cashier": "Ana",
        "date": "01/12/2026 23:00",
        "opening_balance": 100.0,
        "closing_balance": 350.25,
        "transactions": [{ "label": "Esperado", "amount": 350.25 }, { "label": "Contado", "amount": 349.0 }],
    });
    vec![
        ("receipt", DocumentType::Receipt, receipt),
        ("receipt_en", DocumentType::Receipt, receipt_en),
        ("invoice", DocumentType::Invoice, invoice),
        ("kitchen_order", DocumentType::KitchenOrder, kitchen),
        ("prebill", DocumentType::Prebill, prebill),
        ("delivery_note", DocumentType::DeliveryNote, delivery),
        (
            "barcode_label_ean13",
            DocumentType::BarcodeLabel,
            json!({ "product_name": "Vino", "barcode": "841234567890", "price": 7.5 }),
        ),
        (
            "barcode_label_code128",
            DocumentType::BarcodeLabel,
            json!({ "product_name": "Caja", "barcode": "BOX-ñ-1", "price": 3 }),
        ),
        ("cash_session_report", DocumentType::CashSessionReport, cash),
        (
            "generic",
            DocumentType::Generic,
            json!({ "title": "Nota", "texto": "Hola €", "n": 3 }),
        ),
    ]
}

fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/src/escpos/tests/legacy_bytes/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(&path).unwrap_or_else(|e| panic!("fixture {path}: {e}"))
}

/// The two documents that print the device's clock (the delivery note and the test page) are
/// compared with the digits of that clock masked.
fn mask_clock(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    for shape in [&b"dd/dd/dddd dd:dd"[..], &b"dddd-dd-dd dd:dd:dd"[..]] {
        for start in 0..out.len().saturating_sub(shape.len() - 1) {
            let window = &out[start..start + shape.len()];
            let fits = window.iter().zip(shape).all(|(b, s)| match s {
                b'd' => b.is_ascii_digit() || *b == b'#',
                _ => b == s,
            });
            if fits {
                for (i, s) in shape.iter().enumerate() {
                    if *s == b'd' {
                        out[start + i] = b'#';
                    }
                }
            }
        }
    }
    out
}

#[test]
fn every_document_without_a_profile_prints_the_bytes_it_always_printed() {
    for (name, doc, data) in documents() {
        let printed = render_document(doc, &data).expect("a valid document");
        assert_eq!(mask_clock(&printed), mask_clock(&fixture(name)), "{name}");
        let through_the_profile_door =
            render_document_with(doc, &data, None).expect("a valid document");
        assert_eq!(
            through_the_profile_door.bytes, printed,
            "{name}: the same door without a profile"
        );
        assert_eq!(through_the_profile_door.path, PaperPath::Legacy, "{name}");
    }
}

#[test]
fn the_test_page_without_a_profile_prints_the_bytes_it_always_printed() {
    let data = json!({ "business_name": "Bar Manolo", "locale": "es" });
    let printed = render_test_page("network:192.168.1.50:9100", &data);
    assert_eq!(mask_clock(&printed), mask_clock(&fixture("test_page")));
    let through_the_profile_door =
        render_test_page_with("network:192.168.1.50:9100", &data, None).expect("a test page");
    assert_eq!(
        mask_clock(&through_the_profile_door.bytes),
        mask_clock(&printed)
    );
    assert_eq!(through_the_profile_door.path, PaperPath::Legacy);
}

#[test]
fn the_clock_mask_hides_the_clock_and_nothing_else() {
    assert_eq!(
        mask_clock(b"Fecha: 01/12/2026 10:30\n"),
        b"Fecha: ##/##/#### ##:##\n"
    );
    assert_eq!(
        mask_clock(b"2026-12-01 17:05:09 T-42"),
        b"####-##-## ##:##:## T-42"
    );
}

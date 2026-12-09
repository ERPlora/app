//! The paper with a profile in text mode: the printer's font, its character table and its width.
use super::*;

pub(super) fn profile(
    print_mode: PrintMode,
    encoding: Encoding,
    code_table: Option<u8>,
    paper_width: PaperWidth,
) -> PrintProfile {
    PrintProfile {
        paper_width,
        print_mode,
        graphic_command: GraphicCommand::Raster,
        encoding,
        code_table,
        auto_cut: true,
    }
}

fn text(encoding: Encoding, code_table: Option<u8>) -> PrintProfile {
    profile(PrintMode::Text, encoding, code_table, PaperWidth::Mm80)
}

/// A bill with an accented label, a euro in its notice and no QR, so its text reads back whole.
fn bill() -> serde_json::Value {
    json!({
        "business_name": "Bar Manolo",
        "date": "01/12/2026 10:30",
        "items": [{ "name": "Menú del día", "quantity": 2, "total": 22.0 }],
        "subtotal": 20.0,
        "tax_amount": 2.0,
        "total": 22.0,
        "notice": "Precios en € — IVA incluido",
    })
}

fn print(data: &serde_json::Value, profile: &PrintProfile) -> Printed {
    render_document_with(DocumentType::Prebill, data, Some(profile)).expect("a valid bill")
}

/// The text lines of a UTF-8 paper, its reset and table selection skipped.
pub(super) fn utf8_lines(bytes: &[u8]) -> Vec<String> {
    let body = bytes
        .strip_prefix(&[0x1b, 0x40])
        .expect("the paper starts with ESC @");
    String::from_utf8_lossy(&strip_commands(body)).lines().map(str::to_string).collect()
}

#[test]
fn text_mode_resets_the_printer_leaves_the_double_byte_mode_and_then_selects_its_table() {
    let printed = print(&bill(), &text(Encoding::Cp858, Some(19)));
    assert_eq!(printed.path, PaperPath::Text);
    assert_eq!(
        &printed.bytes[..7],
        &[0x1b, 0x40, 0x1c, 0x2e, 0x1b, 0x74, 19],
        "ESC @ first, then FS ., then ESC t 19"
    );
}

#[test]
fn every_single_byte_table_leaves_the_double_byte_mode_with_or_without_a_table() {
    for encoding in [
        Encoding::Cp437,
        Encoding::Cp850,
        Encoding::Cp852,
        Encoding::Cp858,
        Encoding::Cp1252,
    ] {
        let bytes = print(&bill(), &text(encoding, None)).bytes;
        assert_eq!(
            &bytes[..4],
            &[0x1b, 0x40, 0x1c, 0x2e],
            "{encoding:?}: ESC @ then FS ., the printer's own table"
        );
        assert_ne!(
            &bytes[4..6],
            &[0x1b, 0x74],
            "{encoding:?}: no ESC t after FS ."
        );
        let bytes = print(&bill(), &text(encoding, Some(2))).bytes;
        assert_eq!(
            &bytes[..7],
            &[0x1b, 0x40, 0x1c, 0x2e, 0x1b, 0x74, 2],
            "{encoding:?}"
        );
    }
}

#[test]
fn utf8_mode_sends_no_double_byte_command() {
    for code_table in [None, Some(255)] {
        let bytes = print(&bill(), &text(Encoding::Utf8, code_table)).bytes;
        assert!(
            !bytes.windows(2).any(|w| w == [0x1c, 0x2e]),
            "{code_table:?}: no FS ."
        );
    }
}

#[test]
fn without_a_table_none_is_selected() {
    for encoding in [Encoding::Cp858, Encoding::Utf8] {
        let bytes = print(&bill(), &text(encoding, None)).bytes;
        assert!(bytes.starts_with(&[0x1b, 0x40]), "{encoding:?}");
        assert!(
            !bytes.windows(2).any(|w| w == [0x1b, 0x74]),
            "{encoding:?}: no ESC t"
        );
    }
    let bytes = print(&bill(), &text(Encoding::Utf8, Some(255))).bytes;
    assert_eq!(
        &bytes[..5],
        &[0x1b, 0x40, 0x1b, 0x74, 255],
        "a table asked for is selected"
    );
}

#[test]
fn the_euro_reaches_the_paper_as_the_euro_of_the_table() {
    for (encoding, euro) in [
        (Encoding::Cp858, &[0xD5][..]),
        (Encoding::Cp1252, &[0x80][..]),
    ] {
        let bytes = print(&bill(), &text(encoding, None)).bytes;
        assert!(
            bytes.windows(euro.len()).any(|w| w == euro),
            "{encoding:?}: the euro byte"
        );
        assert!(
            !bytes.windows(3).any(|w| w == b"EUR"),
            "{encoding:?}: not rewritten as EUR"
        );
    }
}

#[test]
fn a_table_without_the_euro_still_writes_eur() {
    let printed = print(&bill(), &text(Encoding::Cp437, None));
    assert_eq!(printed.path, PaperPath::Text);
    assert!(printed.bytes.windows(3).any(|w| w == b"EUR"));
}

#[test]
fn utf8_mode_sends_utf8() {
    let lines = utf8_lines(&print(&bill(), &text(Encoding::Utf8, None)).bytes);
    assert!(
        lines.iter().any(|l| l.starts_with("2x Menú del día")),
        "{lines:#?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Precios en € - IVA incluido")),
        "{lines:#?}"
    );
}

#[test]
fn the_roll_decides_the_width_of_every_line() {
    for (width, columns) in [(PaperWidth::Mm58, 32), (PaperWidth::Mm80, 48)] {
        let profile = profile(PrintMode::Text, Encoding::Utf8, None, width);
        let lines = utf8_lines(&print(&bill(), &profile).bytes);
        assert!(
            lines.contains(&"=".repeat(columns)),
            "{width:?}: {lines:#?}"
        );
        assert!(
            lines.contains(&"-".repeat(columns)),
            "{width:?}: {lines:#?}"
        );
        for amount_line in lines.iter().filter(|l| l.ends_with(",00")) {
            assert_eq!(
                amount_line.chars().count(),
                columns,
                "{width:?}: {amount_line:?}"
            );
        }
        assert!(
            lines.iter().all(|l| l.chars().count() <= columns),
            "{width:?}: {lines:#?}"
        );
    }
}

#[test]
fn every_renderer_takes_the_width_of_the_roll() {
    let wide = profile(PrintMode::Text, Encoding::Utf8, None, PaperWidth::Mm80);
    let mut kitchen = json!({ "receipt_id": "42", "time": "21:15", "label": "Mesa 4",
        "items": [{ "name": "Croquetas", "quantity": 2 }] });
    for (doc, data) in [
        (DocumentType::KitchenOrder, kitchen.clone()),
        (
            DocumentType::CashSessionReport,
            json!({ "receipt_id": "S-9 (X)", "date": "d" }),
        ),
        (DocumentType::DeliveryNote, json!({ "receipt_id": "A-7" })),
        (DocumentType::Generic, json!({ "title": "Nota" })),
    ] {
        let lines = utf8_lines(&render_document_with(doc, &data, Some(&wide)).unwrap().bytes);
        assert!(lines.contains(&"=".repeat(48)), "{doc:?}: {lines:#?}");
    }
    // A table label of 24 characters still fits in double width on 48 columns.
    kitchen["label"] = json!("Terraza del fondo mesa 4");
    let bytes = render_document_with(DocumentType::KitchenOrder, &kitchen, Some(&wide))
        .unwrap()
        .bytes;
    assert!(double_width_of(&bytes, "Terraza del fondo mesa 4"));
}

#[test]
fn without_auto_cut_the_paper_feeds_but_is_not_cut() {
    let mut profile = text(Encoding::Cp858, None);
    profile.auto_cut = false;
    let bytes = print(&bill(), &profile).bytes;
    assert!(bytes.ends_with(b"\n\n\n"), "fed out to the tear bar");
    assert!(!bytes.windows(2).any(|w| w == [0x1d, 0x56]), "no GS V");
    profile.auto_cut = true;
    assert!(print(&bill(), &profile)
        .bytes
        .ends_with(&[0x1d, 0x56, 0x01]));
}

#[test]
fn a_character_the_table_lacks_prints_the_job_as_an_image_instead_of_a_question_mark() {
    for (encoding, data) in [
        (Encoding::Cp858, json!({ "title": "Total 120 ₹" })),
        (Encoding::Cp437, json!({ "title": "CRUSTÁCEOS" })),
        (Encoding::Cp1252, json!({ "title": "Brașov" })),
    ] {
        let printed =
            render_document_with(DocumentType::Generic, &data, Some(&text(encoding, None)))
                .expect("a valid document");
        assert_eq!(printed.path, PaperPath::GraphicFallback, "{encoding:?}");
        assert!(
            printed
                .bytes
                .windows(4)
                .any(|w| w == [0x1d, 0x76, 0x30, 0x00]),
            "{encoding:?}: drawn with the profile's raster command"
        );
    }
    let printed = render_document_with(
        DocumentType::Generic,
        &json!({ "title": "CRUSTÁCEOS" }),
        Some(&text(Encoding::Cp858, None)),
    )
    .unwrap();
    assert_eq!(printed.path, PaperPath::Text, "cp858 has Á: it stays text");
}

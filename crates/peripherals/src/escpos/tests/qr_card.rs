//! The QR card of a table on the receipt printer: what scanning does, the QR of the table's page
//! and the table under it, so a business without an A4 printer can put a new card on a table.
use super::fiscal_qr::{measured, mm, printer_module_sizes, symbol_modules, ROLLS};
use super::graphic::{bitmap, graphic};
use super::receipt::position;
use super::text_mode::profile;
use super::*;

const TABLE_URL: &str = "https://bar-manolo.erplora.com/p/bar-manolo/order/9f3K2xQ7aB";

/// The longest address a table's page takes: a business name as long as a web address allows.
const LONG_TABLE_URL: &str = "https://restaurante-casa-manolo-y-familia-del-centro-historico.erplora.com/p/restaurante-casa-manolo-y-familia-del-centro-historico/order/9f3K2xQ7aB";

fn qr_card_type() -> DocumentType {
    DocumentType::parse("qr_card").expect("`qr_card` is a document this printer knows")
}

fn card(url: &str) -> serde_json::Value {
    json!({
        "title": "Mesa 4",
        "detail": "Terraza",
        "scan": "Escanea para pedir",
        "qr_data": url,
    })
}

#[test]
fn a_qr_card_is_a_document_of_the_wire() {
    assert_eq!(
        serde_json::to_value(qr_card_type()).unwrap(),
        json!("qr_card"),
        "the queue stores this name and the frame carries it"
    );
}

/// Read top to bottom as the card on the A4 sheet: what scanning does, the code, the table and
/// its zone, and then the cut.
#[test]
fn the_card_says_what_scanning_does_above_its_qr_and_the_table_below() {
    let bytes = render_document(qr_card_type(), &card(TABLE_URL)).expect("printed");
    assert_eq!(qr_symbols(&bytes), 1, "one code, the table's");
    let scan = position(&bytes, "Escanea para pedir");
    let code = position(&bytes, TABLE_URL);
    let table = position(&bytes, "Mesa 4");
    let zone = position(&bytes, "Terraza");
    assert!(scan < code, "what scanning does goes above the code");
    assert!(code < table, "the table goes under the code");
    assert!(table < zone, "and its zone under the table");
    let cut = bytes
        .windows(2)
        .rposition(|w| w == [0x1d, 0x56])
        .expect("the card is cut");
    assert!(zone < cut, "the cut closes the card");
}

/// The table is what a waiter looks for when putting the card down: the loudest line, as on the
/// kitchen chit, and the zone beside it stays a quiet line.
#[test]
fn the_table_is_the_loudest_line_of_the_card() {
    let bytes = render_document(qr_card_type(), &card(TABLE_URL)).expect("printed");
    let paper = without_qr(&bytes);
    let lines = lines_with_modes(&paper);
    let line = |text: &str| {
        lines
            .iter()
            .find(|(t, _, _)| t.trim() == text)
            .unwrap_or_else(|| panic!("no line {text:?} in {lines:#?}"))
            .clone()
    };
    assert_eq!(
        line("Mesa 4"),
        ("Mesa 4".to_string(), true, true),
        "bold and double height"
    );
    assert!(
        double_width_of(&paper, "Mesa 4"),
        "and double width when it fits"
    );
    assert_eq!(line("Terraza"), ("Terraza".to_string(), false, false));
    assert_eq!(
        line("Escanea para pedir"),
        ("Escanea para pedir".to_string(), true, false),
        "what scanning does is bold, under the size of the table"
    );
}

/// A table whose name would not fit in double width keeps double height and is printed whole,
/// never split in two by the printer.
#[test]
fn a_table_too_wide_for_double_width_keeps_double_height() {
    let mut doc = card(TABLE_URL);
    doc["title"] = json!("Mesa 12 de la terraza");
    let bytes = render_document(qr_card_type(), &doc).expect("printed");
    assert!(!double_width_of(
        &without_qr(&bytes),
        "Mesa 12 de la terraza"
    ));
}

/// About 35 mm read from the seat, whatever the length of the address, and the code reads back as
/// the table's page on both rolls when the paper is drawn as an image.
#[test]
fn the_card_qr_drawn_into_the_image_reads_back_at_about_35_mm_on_both_rolls() {
    for url in [TABLE_URL, LONG_TABLE_URL] {
        for width in ROLLS {
            let image = bitmap(
                qr_card_type(),
                &card(url),
                &graphic(width, GraphicCommand::Raster),
            );
            let qrs = measured(&image);
            assert_eq!(qrs.len(), 1, "{width:?} {url}: one code");
            assert_eq!(qrs[0].0, url, "{width:?}: it opens the table's page");
            let side = mm(qrs[0].1);
            assert!(
                (32.0..=38.0).contains(&side),
                "{width:?} {url}: {side:.2} mm"
            );
        }
    }
}

/// The printer's own command draws it at the same size and, with its white margin, it fits across
/// the 58 mm roll: a code wider than the roll comes out cut or not at all.
#[test]
fn the_card_qr_the_printer_draws_measures_about_35_mm_and_fits_the_58_mm_roll() {
    for url in [TABLE_URL, LONG_TABLE_URL] {
        let mut papers = vec![render_document(qr_card_type(), &card(url)).expect("printed")];
        for width in ROLLS {
            let text = profile(PrintMode::Text, Encoding::Cp858, None, width);
            papers.push(
                render_document_with(qr_card_type(), &card(url), Some(&text))
                    .expect("printed")
                    .bytes,
            );
        }
        for bytes in papers {
            let module = printer_module_sizes(&bytes)[0];
            let side = mm(symbol_modules(url) * module);
            assert!((32.0..=38.0).contains(&side), "{url}: {side:.2} mm");
            assert!(
                (symbol_modules(url) + 8) * module <= PaperWidth::Mm58.dots(),
                "{url}: {module} dots a module does not fit the 58 mm roll"
            );
        }
    }
}

/// A card without the address its code opens is refused at the door of every renderer, not cut.
#[test]
fn a_card_without_its_address_is_refused_before_it_is_printed() {
    let mut doc = card(TABLE_URL);
    doc.as_object_mut().unwrap().remove("qr_data");
    let err = render_document(qr_card_type(), &doc).expect_err("a card without its code");
    assert_eq!(err.code(), "invalid_payload");
}

/// What scanning does and the zone are the Hub's words: a card without them prints the code and
/// the table, nothing in their place.
#[test]
fn a_card_without_its_words_prints_the_code_and_the_table() {
    let doc = json!({ "title": "Mesa 4", "qr_data": TABLE_URL });
    let bytes = render_document(qr_card_type(), &doc).expect("printed");
    assert_eq!(qr_symbols(&bytes), 1);
    let text: Vec<String> = roll_lines(&bytes)
        .into_iter()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(text, ["Mesa 4"]);
}

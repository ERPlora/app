//! The business's logo, which the Hub sends already as dots: drawn at the top of the paper printed
//! as an image, and never in the printer's own text.
use super::graphic::{bitmap, graphic, image_of};
use super::legacy_bytes::documents;
use super::text_mode::profile;
use super::*;
use crate::escpos::builder::Op;
use crate::escpos::graphic::Strip;
use base64::Engine;

const LOGO_WIDTH: usize = 24;
const LOGO_HEIGHT: usize = 10;
const ROLLS: [PaperWidth; 2] = [PaperWidth::Mm58, PaperWidth::Mm80];
const FISCAL_QR: &str = "https://www2.agenciatributaria.gob.es/wlpl/TIKE-CONT/ValidarQR?nif=B11111111&numserie=T-42&fecha=01-12-2026&importe=23.10";

/// Lopsided on purpose: a logo drawn mirrored, upside down or one dot off does not match it.
fn inked(x: usize, y: usize) -> bool {
    x == 0 || (x * 7 + y * 3).is_multiple_of(5)
}

fn logo_rows() -> Vec<u8> {
    let row_bytes = LOGO_WIDTH / 8;
    let mut rows = vec![0u8; row_bytes * LOGO_HEIGHT];
    for y in 0..LOGO_HEIGHT {
        for x in (0..LOGO_WIDTH).filter(|x| inked(*x, y)) {
            rows[y * row_bytes + x / 8] |= 0x80 >> (x % 8);
        }
    }
    rows
}

fn logo_field(width: usize, height: usize, rows: &[u8]) -> serde_json::Value {
    let data = base64::engine::general_purpose::STANDARD.encode(rows);
    json!({ "width": width, "height": height, "data": data })
}

fn sample() -> serde_json::Value {
    logo_field(LOGO_WIDTH, LOGO_HEIGHT, &logo_rows())
}

fn with_logo(mut data: serde_json::Value, logo: serde_json::Value) -> serde_json::Value {
    data["logo"] = logo;
    data
}

/// The ticket, the full invoice and the bill, without a fiscal QR.
fn customer_papers() -> Vec<(DocumentType, serde_json::Value)> {
    let items = json!([{ "name": "Caña", "quantity": 3, "total": 6.0 }]);
    vec![
        (
            DocumentType::Receipt,
            json!({ "business_name": "Bar Manolo", "receipt_id": "T-42", "date": PAPER_DATE, "items": items, "total": 6.0 }),
        ),
        (DocumentType::Invoice, full_invoice()),
        (
            DocumentType::Prebill,
            json!({ "business_name": "Bar Manolo", "date": PAPER_DATE, "items": items, "total": 6.0 }),
        ),
    ]
}

/// The image of a paper with the device's clock masked: the delivery note prints that clock
/// whatever it is sent.
fn bitmap_without_clock(
    doc: DocumentType,
    data: &serde_json::Value,
    profile: &PrintProfile,
) -> Strip {
    let ops: Vec<Op> = lay_out(doc, data, Some(*profile))
        .expect("a valid document")
        .into_ops()
        .into_iter()
        .map(|op| match op {
            Op::Text(text) => Op::Text(
                String::from_utf8(mask_delivery_note_clock(doc, text.as_bytes()))
                    .expect("the mask is ASCII"),
            ),
            other => other,
        })
        .collect();
    image_of(&ops, profile)
}

fn printed_without_clock(doc: DocumentType, printed: Printed) -> Printed {
    Printed {
        bytes: mask_delivery_note_clock(doc, &printed.bytes),
        ..printed
    }
}

fn top_rows(image: &Strip, height: usize) -> Strip {
    Strip {
        width: image.width,
        height,
        bits: image.bits[..height * image.row_bytes()].to_vec(),
    }
}

/// Where the band the logo adds starts and how tall it is, once checked that the rest of the
/// paper is the paper without it.
fn inserted_band(with: &Strip, without: &Strip) -> (usize, usize) {
    let row_bytes = with.row_bytes();
    let row = |image: &Strip, y: usize| image.bits[y * row_bytes..(y + 1) * row_bytes].to_vec();
    let top = (0..without.height)
        .find(|y| row(with, *y) != row(without, *y))
        .unwrap_or(without.height);
    let band = with.height - without.height;
    assert!(
        (top..without.height).all(|y| row(with, y + band) == row(without, y)),
        "everything below the logo is the paper without it"
    );
    (top, band)
}

fn assert_logo_at(image: &Strip, top: usize, band: usize, roll: PaperWidth) {
    let left = (roll.dots() - LOGO_WIDTH) / 2;
    assert!(
        band > LOGO_HEIGHT && band - LOGO_HEIGHT <= 24,
        "{roll:?}: a small gap under the logo, got {} dots",
        band - LOGO_HEIGHT
    );
    for y in 0..band {
        for x in 0..image.width {
            let expected =
                y < LOGO_HEIGHT && (left..left + LOGO_WIDTH).contains(&x) && inked(x - left, y);
            assert_eq!(
                image.get(x, top + y),
                expected,
                "{roll:?}: dot ({x}, {y}) of the logo's band"
            );
        }
    }
}

fn qr_contents(image: &Strip) -> Vec<String> {
    let mut prepared =
        rqrr::PreparedImage::prepare_from_greyscale(image.width, image.height, |x, y| {
            if image.get(x, y) {
                0
            } else {
                255
            }
        });
    prepared
        .detect_grids()
        .iter()
        .map(|grid| grid.decode().expect("the QR decodes").1)
        .collect()
}

#[test]
fn the_logo_opens_the_paper_centred_with_a_small_gap_under_it() {
    for roll in ROLLS {
        let profile = graphic(roll, GraphicCommand::Raster);
        for (doc, data) in customer_papers() {
            let without = bitmap(doc, &data, &profile);
            let with = bitmap(doc, &with_logo(data, sample()), &profile);
            let (top, band) = inserted_band(&with, &without);
            assert_eq!(top, 0, "{doc:?} {roll:?}: at the very top of the paper");
            assert_logo_at(&with, top, band, roll);
        }
    }
}

/// The AEAT wants the fiscal QR before anything the invoicing system prints, and the logo is
/// printed by it: the QR keeps the top and the logo goes right under it, above the business.
#[test]
fn on_a_fiscal_paper_the_qr_keeps_the_top_and_the_logo_follows_it() {
    for (doc, mut data) in customer_papers()
        .into_iter()
        .filter(|(doc, _)| *doc != DocumentType::Prebill)
    {
        data["qr_heading"] = json!("QR tributario:");
        data["qr_data"] = json!(FISCAL_QR);
        data["qr_legend"] = json!("VERI*FACTU");
        let profile = graphic(PaperWidth::Mm80, GraphicCommand::Raster);
        let ops = lay_out(doc, &with_logo(data.clone(), sample()), Some(profile))
            .expect("a valid document")
            .into_ops();
        let at = |wanted: &dyn Fn(&Op) -> bool| ops.iter().position(wanted).expect("on the paper");
        let logo = at(&|op| matches!(op, Op::Logo(_)));
        assert!(
            at(&|op| *op == Op::Text("VERI*FACTU\n".into())) < logo,
            "{doc:?}: the QR and its legend first"
        );
        assert!(
            logo < at(&|op| *op == Op::Text("Bar Manolo\n".into())),
            "{doc:?}: then the logo, then the business"
        );
        for roll in ROLLS {
            let profile = graphic(roll, GraphicCommand::Raster);
            let without = bitmap(doc, &data, &profile);
            let with = bitmap(doc, &with_logo(data.clone(), sample()), &profile);
            let (top, band) = inserted_band(&with, &without);
            assert_eq!(
                qr_contents(&top_rows(&with, top)),
                [FISCAL_QR],
                "{doc:?} {roll:?}: the whole QR above"
            );
            assert_logo_at(&with, top, band, roll);
        }
    }
}

#[test]
fn the_kitchen_order_and_the_other_papers_never_draw_it() {
    for (name, doc, data) in documents() {
        // The generic paper prints every field it is given as a line of text, this one too.
        if matches!(
            doc,
            DocumentType::Receipt
                | DocumentType::Invoice
                | DocumentType::Prebill
                | DocumentType::Generic
        ) {
            continue;
        }
        for roll in ROLLS {
            let profile = graphic(roll, GraphicCommand::Raster);
            assert_eq!(
                bitmap_without_clock(doc, &with_logo(data.clone(), sample()), &profile),
                bitmap_without_clock(doc, &data, &profile),
                "{name} {roll:?}"
            );
        }
    }
}

#[test]
fn a_malformed_logo_is_left_out_and_the_paper_still_prints() {
    let rows = logo_rows();
    let malformed = [
        ("no logo", json!(null)),
        (
            "one byte short",
            logo_field(LOGO_WIDTH, LOGO_HEIGHT, &rows[1..]),
        ),
        (
            "one byte over",
            logo_field(LOGO_WIDTH, LOGO_HEIGHT, &[&rows[..], &[0]].concat()),
        ),
        (
            "a width that is not whole bytes",
            logo_field(20, LOGO_HEIGHT, &rows[..20]),
        ),
        (
            "wider than the narrow roll",
            logo_field(392, 1, &[0xff; 49]),
        ),
        ("taller than 200 dots", logo_field(8, 201, &[0xff; 201])),
        ("empty", logo_field(0, 0, &[])),
        (
            "not base64",
            json!({ "width": 24, "height": 10, "data": "not base64!" }),
        ),
        (
            "a width in text",
            json!({ "width": "24", "height": 10, "data": sample()["data"] }),
        ),
        (
            "a negative width",
            json!({ "width": -24, "height": 10, "data": sample()["data"] }),
        ),
        ("no data", json!({ "width": 24, "height": 10 })),
        ("not an object", json!("logo.png")),
    ];
    for roll in ROLLS {
        let profile = graphic(roll, GraphicCommand::Raster);
        for (doc, data) in customer_papers() {
            let without = render_document_with(doc, &data, Some(&profile)).expect("printed");
            for (case, logo) in &malformed {
                let with = render_document_with(
                    doc,
                    &with_logo(data.clone(), logo.clone()),
                    Some(&profile),
                )
                .unwrap_or_else(|e| panic!("{case}: {doc:?} refused: {e}"));
                assert_eq!(
                    with, without,
                    "{case}: {doc:?} {roll:?} prints without the logo"
                );
            }
        }
    }
}

#[test]
fn the_printers_text_and_the_paper_without_a_profile_never_carry_it() {
    for (name, doc, data) in documents() {
        if doc == DocumentType::Generic {
            continue;
        }
        let logo = with_logo(data.clone(), sample());
        let printed = |data: &serde_json::Value, profile: Option<&PrintProfile>| {
            printed_without_clock(doc, render_document_with(doc, data, profile).expect("printed"))
        };
        assert_eq!(
            printed(&logo, None),
            printed(&data, None),
            "{name} without a profile"
        );
        for roll in ROLLS {
            let text = profile(PrintMode::Text, Encoding::Cp858, None, roll);
            let with = printed(&logo, Some(&text));
            assert_eq!(with.path, PaperPath::Text, "{name} {roll:?}");
            assert_eq!(with, printed(&data, Some(&text)), "{name} {roll:?}");
        }
    }
}

#[test]
fn a_text_paper_drawn_as_an_image_after_all_carries_the_logo() {
    let data = json!({ "business_name": "Bar ₹", "date": PAPER_DATE, "items": [{ "name": "Té", "quantity": 1, "total": 1.2 }], "total": 1.2 });
    for roll in ROLLS {
        let text = profile(PrintMode::Text, Encoding::Cp858, None, roll);
        let image = profile(PrintMode::Graphic, Encoding::Cp858, None, roll);
        let printed = render_document_with(
            DocumentType::Receipt,
            &with_logo(data.clone(), sample()),
            Some(&text),
        )
        .expect("printed");
        assert_eq!(printed.path, PaperPath::GraphicFallback, "{roll:?}");
        let drawn = |data: &serde_json::Value| {
            render_document_with(DocumentType::Receipt, data, Some(&image))
                .expect("printed")
                .bytes
        };
        assert_eq!(
            printed.bytes,
            drawn(&with_logo(data.clone(), sample())),
            "{roll:?}"
        );
        assert_ne!(printed.bytes, drawn(&data), "{roll:?}: with the logo");
    }
}

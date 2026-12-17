//! The fiscal QR measures what the VeriFactu order asks for: between 30x30 and 40x40 mm
//! (Orden HAC/1177/2024, art. 21.1), on both rolls and whichever way the paper is printed, while
//! «pide tu factura» and the promotional QR keep their size.
use super::graphic::{bitmap, graphic};
use super::text_mode::profile;
use super::*;
use crate::escpos::graphic::Strip;
use qrcode::{EcLevel, QrCode};

/// A thermal printer prints at 203 dpi: 8 dots a millimetre.
const DOTS_PER_MM: f64 = 8.0;

pub(super) const ROLLS: [PaperWidth; 2] = [PaperWidth::Mm58, PaperWidth::Mm80];

const CLAIM_URL: &str = "https://bar.erplora.com/p/ABCD1234ABCD1234";

/// `value` escaped as the Hub escapes each field of the link (Python's `quote(value, safe='')`).
fn quote(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The AEAT's verification link of a record, as the Hub writes it.
fn link(host: &str, number: &str, amount: &str) -> String {
    format!(
        "{host}/wlpl/TIKE-CONT/ValidarQR?nif=B12345678&numserie={}&fecha=01-12-2026&importe={amount}",
        quote(number)
    )
}

/// The AEAT's production site and its test site, each with the shortest number a series can give
/// (`{year}{seq}`), the default one (`{prefix}-{year}-{seq:06d}`) and the longest: 60 characters
/// of a format with its own words, some of them escaped in the link.
fn real_links() -> Vec<String> {
    let longest = "Tique/Restaurante Casa Manolo/Local Centro/2026/999999999 ab";
    assert_eq!(longest.len(), 60, "the widest number VeriFactu admits");
    let mut links = Vec::new();
    for host in [
        "https://www2.agenciatributaria.gob.es",
        "https://prewww2.aeat.es",
    ] {
        links.push(link(host, "20261", "0.50"));
        links.push(link(host, "T-2026-000001", "12.50"));
        links.push(link(host, longest, "-123456.78"));
    }
    links
}

fn fiscal_ticket(qr_data: &str) -> serde_json::Value {
    json!({
        "business_name": "Bar Manolo",
        "receipt_id": "T-2026-000001",
        "items": [{ "name": "Cafe", "quantity": 1, "total": 1.2 }],
        "total": 1.2,
        "qr_heading": "QR tributario:",
        "qr_data": qr_data,
        "qr_legend": "VERI*FACTU",
        "claim_note": "Pide tu factura",
        "claim_qr_data": CLAIM_URL,
        "claim_locator": "ABCD1234ABCD1234",
        "promo_qr": PROMO_URL,
        "promo_note": "Escanea y dejanos una resena",
    })
}

/// The modules on a side of the symbol the printer draws for `data` (version 1 = 21).
pub(super) fn symbol_modules(data: &str) -> usize {
    QrCode::with_error_correction_level(data.as_bytes(), EcLevel::M)
        .expect("fits in a QR")
        .width()
}

/// The side of the symbol found at `corners`, in dots, as a ruler measures it: from its first to
/// its last black dot, which its finder patterns put at three of its corners. The reader's corners
/// can land a module off, so the search looks a little past them, never as far as the white
/// margin's outer edge.
fn ink_side(image: &Strip, corners: [rqrr::Point; 4]) -> usize {
    const SLACK: i32 = 8;
    let clamp = |v: i32, len: usize| usize::try_from(v.max(0)).unwrap_or(0).min(len);
    let xs = corners.map(|p| p.x);
    let ys = corners.map(|p| p.y);
    let (x0, x1) = (
        xs.iter().min().unwrap() - SLACK,
        xs.iter().max().unwrap() + SLACK,
    );
    let (y0, y1) = (
        ys.iter().min().unwrap() - SLACK,
        ys.iter().max().unwrap() + SLACK,
    );
    let mut ink: Option<(usize, usize, usize, usize)> = None;
    for y in clamp(y0, image.height)..clamp(y1, image.height) {
        for x in clamp(x0, image.width)..clamp(x1, image.width) {
            if image.get(x, y) {
                let (l, r, t, b) = ink.unwrap_or((x, x, y, y));
                ink = Some((l.min(x), r.max(x), t.min(y), b.max(y)));
            }
        }
    }
    let (left, right, top, bottom) = ink.expect("the symbol has black dots");
    (right - left + 1).max(bottom - top + 1)
}

/// Every QR drawn into the image of the paper, read back like a phone reads it: its content and
/// the side of the symbol in dots (the white margin around it does not count).
pub(super) fn measured(image: &Strip) -> Vec<(String, usize)> {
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
        .map(|grid| {
            let (_, content) = grid.decode().expect("the QR decodes");
            (content, ink_side(image, grid.bounds))
        })
        .collect()
}

pub(super) fn mm(dots: usize) -> f64 {
    dots as f64 / DOTS_PER_MM
}

fn assert_within_the_order(side_mm: f64, what: &str) {
    assert!(
        (30.0..=40.0).contains(&side_mm),
        "{what}: the fiscal QR measures {side_mm:.2} mm, outside 30-40 mm"
    );
}

/// The module size (`GS ( k … 49 67 n`) of every QR the printer draws, in printing order.
pub(super) fn printer_module_sizes(bytes: &[u8]) -> Vec<usize> {
    bytes
        .windows(8)
        .filter(|w| w[..7] == [0x1d, 0x28, 0x6b, 3, 0, 49, 67])
        .map(|w| usize::from(w[7]))
        .collect()
}

#[test]
fn the_fiscal_qr_drawn_into_the_image_measures_between_30_and_40_mm_on_both_rolls() {
    for url in real_links() {
        for width in ROLLS {
            let image = bitmap(
                DocumentType::Receipt,
                &fiscal_ticket(&url),
                &graphic(width, GraphicCommand::Raster),
            );
            let qrs = measured(&image);
            let fiscal = qrs
                .iter()
                .find(|(content, _)| *content == url)
                .unwrap_or_else(|| panic!("{width:?} {url}: the fiscal QR reads back"));
            assert_within_the_order(mm(fiscal.1), &format!("{width:?} {url}"));
        }
    }
}

#[test]
fn the_fiscal_qr_the_printer_draws_measures_between_30_and_40_mm_on_both_rolls() {
    for url in real_links() {
        let mut papers = vec![(
            "no profile".to_string(),
            render_document(DocumentType::Receipt, &fiscal_ticket(&url)).expect("printed"),
        )];
        for width in ROLLS {
            let text = profile(PrintMode::Text, Encoding::Cp858, None, width);
            let printed =
                render_document_with(DocumentType::Receipt, &fiscal_ticket(&url), Some(&text))
                    .expect("printed");
            papers.push((format!("text {width:?}"), printed.bytes));
        }
        for (path, bytes) in papers {
            let module = printer_module_sizes(&bytes)[0];
            let side = mm(symbol_modules(&url) * module);
            assert_within_the_order(side, &format!("{path} {url}"));
        }
    }
}

/// The fiscal QR, with its white margin, still fits across the 58 mm roll: a symbol wider than
/// the roll would come out cut or not at all.
#[test]
fn the_fiscal_qr_with_its_margin_fits_across_the_58_mm_roll() {
    for url in real_links() {
        let text = profile(PrintMode::Text, Encoding::Cp858, None, PaperWidth::Mm58);
        let bytes = render_document_with(DocumentType::Receipt, &fiscal_ticket(&url), Some(&text))
            .expect("printed")
            .bytes;
        let module = printer_module_sizes(&bytes)[0];
        assert!(
            (symbol_modules(&url) + 8) * module <= PaperWidth::Mm58.dots(),
            "{url}: {module} dots a module does not fit the roll"
        );
    }
}

/// Drawn into the image, «pide tu factura» keeps its 4 dots a module and the promotional QR its
/// 3: only the fiscal one changes size. The printer's own command is `receipt.rs`'s contract.
#[test]
fn the_claim_and_the_promotional_qr_drawn_into_the_image_keep_their_size() {
    let url = &real_links()[1];
    for width in ROLLS {
        let image = bitmap(
            DocumentType::Receipt,
            &fiscal_ticket(url),
            &graphic(width, GraphicCommand::Raster),
        );
        let qrs = measured(&image);
        for (data, module) in [(CLAIM_URL, 4), (PROMO_URL, 3)] {
            let (_, side) = qrs
                .iter()
                .find(|(content, _)| content == data)
                .unwrap_or_else(|| panic!("{width:?}: {data} reads back"));
            assert_eq!(
                *side,
                symbol_modules(data) * module,
                "{width:?} {data}: {module} dots a module"
            );
        }
    }
}

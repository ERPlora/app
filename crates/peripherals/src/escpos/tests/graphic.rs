//! The paper with a profile in graphic mode: one image of the roll's width, in bands.
use super::*;
use crate::escpos::builder::{Op, Style};
use crate::escpos::graphic::{draw, Strip, BAND_DOTS};

pub(super) fn graphic(paper_width: PaperWidth, graphic_command: GraphicCommand) -> PrintProfile {
    PrintProfile {
        paper_width,
        print_mode: PrintMode::Graphic,
        graphic_command,
        encoding: Encoding::Cp437,
        code_table: None,
        auto_cut: true,
    }
}

/// The whole image of a document, drawn in one piece.
pub(super) fn bitmap(doc: DocumentType, data: &serde_json::Value, profile: &PrintProfile) -> Strip {
    let ops = lay_out(doc, data, Some(*profile))
        .expect("a valid document")
        .into_ops();
    image_of(&ops, profile)
}

pub(super) fn image_of(ops: &[Op], profile: &PrintProfile) -> Strip {
    let mut image = Strip::new(profile.paper_width.dots(), 0);
    draw(ops, profile, &mut image).expect("drawn");
    image
}

fn printed(doc: DocumentType, data: &serde_json::Value, profile: &PrintProfile) -> Vec<u8> {
    render_document_with(doc, data, Some(profile))
        .expect("printed")
        .bytes
}

/// The bands of a paper sent with `GS v 0`: `(bytes per row, rows, dots)` each.
fn raster_bands(bytes: &[u8]) -> Vec<(usize, usize, Vec<u8>)> {
    let mut rest = bytes.strip_prefix(&[0x1b, 0x40]).expect("ESC @ first");
    let mut bands = Vec::new();
    while let Some(header) = rest.strip_prefix(&[0x1d, 0x76, 0x30, 0]) {
        let row_bytes = usize::from(header[0]) | usize::from(header[1]) << 8;
        let rows = usize::from(header[2]) | usize::from(header[3]) << 8;
        bands.push((row_bytes, rows, header[4..4 + row_bytes * rows].to_vec()));
        rest = &header[4 + row_bytes * rows..];
    }
    bands
}

fn long_document() -> serde_json::Value {
    let lines: serde_json::Map<String, serde_json::Value> = (0..60)
        .map(|i| (format!("line {i:02}"), json!("€ ă ș ₹ ¿Sí?")))
        .collect();
    serde_json::Value::Object(lines)
}

#[test]
fn a_tall_paper_goes_in_bands_that_rebuild_the_same_image() {
    let profile = graphic(PaperWidth::Mm80, GraphicCommand::Raster);
    let bytes = printed(DocumentType::Generic, &long_document(), &profile);
    let bands = raster_bands(&bytes);
    assert!(
        bands.len() >= 5,
        "60 lines are several bands, got {}",
        bands.len()
    );
    assert!(bands
        .iter()
        .all(|(row_bytes, rows, _)| *row_bytes == 72 && *rows <= BAND_DOTS));
    let rebuilt: Vec<u8> = bands.into_iter().flat_map(|(_, _, dots)| dots).collect();
    assert_eq!(
        rebuilt,
        bitmap(DocumentType::Generic, &long_document(), &profile).bits
    );
    assert!(
        bytes.ends_with(&[b'\n', b'\n', b'\n', 0x1d, 0x56, 0x01]),
        "then fed and cut"
    );
}

#[test]
fn the_roll_decides_the_width_of_the_image() {
    for (width, row_bytes) in [(PaperWidth::Mm58, 48u8), (PaperWidth::Mm80, 72u8)] {
        let bytes = printed(
            DocumentType::Generic,
            &json!({ "a": 1 }),
            &graphic(width, GraphicCommand::Raster),
        );
        assert_eq!(
            &bytes[2..8],
            &[0x1d, 0x76, 0x30, 0, row_bytes, 0],
            "{width:?}"
        );
    }
}

#[test]
fn the_graphics_command_stores_each_band_and_prints_it() {
    let profile = graphic(PaperWidth::Mm58, GraphicCommand::Graphics);
    let bytes = printed(DocumentType::Generic, &json!({ "a": 1 }), &profile);
    let image = bitmap(DocumentType::Generic, &json!({ "a": 1 }), &profile);
    assert!(image.height <= BAND_DOTS, "one band");
    let size = 10 + 48 * image.height;
    let header = [
        &[
            0x1d,
            0x28,
            0x4c,
            (size & 0xff) as u8,
            (size >> 8) as u8,
            48,
            112,
            48,
            1,
            1,
            49,
        ][..],
        &[(384 & 0xff) as u8, (384 >> 8) as u8, image.height as u8, 0][..],
    ]
    .concat();
    assert_eq!(&bytes[2..17], &header[..]);
    let end = 17 + image.bits.len();
    assert_eq!(&bytes[17..end], &image.bits[..]);
    assert_eq!(
        &bytes[end..end + 7],
        &[0x1d, 0x28, 0x4c, 2, 0, 48, 50],
        "then printed"
    );
}

#[test]
fn the_column_command_sends_24_dot_stripes_of_the_same_image() {
    let profile = graphic(PaperWidth::Mm58, GraphicCommand::Column);
    let bytes = printed(DocumentType::Generic, &json!({ "a": 1 }), &profile);
    let image = bitmap(DocumentType::Generic, &json!({ "a": 1 }), &profile);
    assert_eq!(
        &bytes[2..5],
        &[0x1b, 0x33, 24],
        "line spacing of one stripe"
    );
    let stripe = 5 + 384 * 3 + 1;
    let first = &bytes[5..5 + stripe];
    assert_eq!(
        &first[..5],
        &[0x1b, 0x2a, 33, (384 & 0xff) as u8, (384 >> 8) as u8]
    );
    for x in 0..384 {
        for k in 0..3 {
            let expected = (0..8)
                .filter(|b| image.get(x, k * 8 + b))
                .fold(0u8, |a, b| a | 0x80 >> b);
            assert_eq!(first[5 + x * 3 + k], expected, "column {x}, byte {k}");
        }
    }
    assert_eq!(
        first[stripe - 1],
        b'\n',
        "each stripe printed by a line feed"
    );
    let end = 5 + image.height.div_ceil(24) * stripe;
    assert_eq!(&bytes[end..end + 2], &[0x1b, 0x32], "line spacing restored");
}

#[test]
fn the_qr_drawn_into_the_image_reads_back() {
    let url = "https://www2.agenciatributaria.gob.es/wlpl/TIKE-CONT/ValidarQR?nif=B11111111&numserie=T-42&fecha=01-12-2026&importe=23.10";
    for width in [PaperWidth::Mm58, PaperWidth::Mm80] {
        let image = bitmap(
            DocumentType::Receipt,
            &json!({ "qr_data": url, "items": [] }),
            &graphic(width, GraphicCommand::Raster),
        );
        let mut prepared =
            rqrr::PreparedImage::prepare_from_greyscale(image.width, image.height, |x, y| {
                if image.get(x, y) {
                    0
                } else {
                    255
                }
            });
        let grids = prepared.detect_grids();
        assert_eq!(grids.len(), 1, "{width:?}: one QR on the paper");
        let (_, content) = grids[0].decode().expect("the QR decodes");
        assert_eq!(content, url, "{width:?}");
    }
}

/// `text` drawn in `style`, alone, on the 80 mm roll.
fn drawn(text: &str, style: Style) -> Strip {
    let profile = graphic(PaperWidth::Mm80, GraphicCommand::Raster);
    let mut image = Strip::new(576, 0);
    draw(
        &[Op::Style(style), Op::Text(format!("{text}\n"))],
        &profile,
        &mut image,
    )
    .expect("drawn");
    image
}

fn ink(strip: &Strip) -> u32 {
    strip.bits.iter().map(|b| b.count_ones()).sum()
}

pub(super) fn right_edge(image: &Strip, rows: std::ops::Range<usize>) -> usize {
    (0..image.width)
        .rev()
        .find(|x| rows.clone().any(|y| image.get(*x, y)))
        .expect("something inked")
}

#[test]
fn bold_double_height_and_double_width_look_different() {
    let style = |bold, double_h, double_w| Style {
        align: Align::Left,
        bold,
        double_h,
        double_w,
    };
    let normal = drawn("TOTAL", style(false, false, false));
    let bold = drawn("TOTAL", style(true, false, false));
    let tall = drawn("TOTAL", style(false, true, false));
    let wide = drawn("TOTAL", style(false, false, true));
    let emphasised = |x: usize, y: usize| normal.get(x, y) || (x > 0 && normal.get(x - 1, y));
    assert!(
        (0..576).all(|x| (0..30).all(|y| bold.get(x, y) == emphasised(x, y))),
        "bold inks every dot once more to its right, as the printer's emphasised mode"
    );
    assert!(ink(&bold) > ink(&normal) * 5 / 4, "and is visibly darker");
    assert_eq!(
        (normal.height, tall.height),
        (30, 54),
        "double height doubles the line"
    );
    assert!(
        right_edge(&normal, 0..30) < 5 * 12 && right_edge(&wide, 0..30) >= 4 * 24,
        "double width"
    );
    assert_eq!(ink(&tall), 2 * ink(&normal));
    assert_eq!(ink(&wide), 2 * ink(&normal));
}

#[test]
fn amounts_line_up_to_the_dot() {
    let profile = graphic(PaperWidth::Mm80, GraphicCommand::Raster);
    let mut b = EscposBuilder::for_paper(Some(profile));
    b.set(Align::Left, false, false, false);
    b.total_line("Subtotal", 20.0)
        .total_line("Café con leche y bollería", 1234.5);
    b.set(Align::Right, false, false, false).text("0\n");
    let mut image = Strip::new(576, 0);
    draw(&b.into_ops(), &profile, &mut image).expect("drawn");
    let edges = [
        right_edge(&image, 0..30),
        right_edge(&image, 30..60),
        right_edge(&image, 60..90),
    ];
    assert_eq!(edges[0], edges[1], "every amount ends on the same dot");
    assert_eq!(edges[1], edges[2], "and so does right-aligned text");
    assert!(
        edges[0] > 576 - 12,
        "in the last column of the roll: {edges:?}"
    );
}

#[test]
fn a_barcode_is_the_printers_own_between_two_bands() {
    let data = json!({ "product_name": "Vino", "barcode": "841234567890", "price": 7.5 });
    let bytes = printed(
        DocumentType::BarcodeLabel,
        &data,
        &graphic(PaperWidth::Mm80, GraphicCommand::Raster),
    );
    let at = bytes
        .windows(4)
        .position(|w| w == [0x1d, 0x6b, 67, 12])
        .expect("native EAN13");
    let centred = bytes[..at]
        .windows(3)
        .rposition(|w| w == [0x1b, 0x61, 1])
        .expect("centred");
    assert!(
        bytes[..centred]
            .windows(4)
            .any(|w| w == [0x1d, 0x76, 0x30, 0]),
        "after a band"
    );
    assert!(
        bytes[at..].windows(4).any(|w| w == [0x1d, 0x76, 0x30, 0]),
        "and before the next"
    );
}

#[test]
fn the_image_is_cut_only_with_auto_cut() {
    let mut profile = graphic(PaperWidth::Mm58, GraphicCommand::Raster);
    profile.auto_cut = false;
    let bytes = printed(DocumentType::Generic, &json!({ "a": 1 }), &profile);
    assert!(bytes.ends_with(b"\n\n\n") && !bytes.ends_with(&[0x1d, 0x56, 0x01]));
}

/// Writes what the diagnostic ticket draws on an 80 mm roll to a PNG, to look at the paper without
/// a printer: `PAPER_PNG=/tmp/ticket.png cargo test -p erplora-peripherals -- --ignored paper_png`.
#[test]
#[ignore = "writes a file to look at; run by hand"]
fn paper_png() {
    let profile = graphic(PaperWidth::Mm80, GraphicCommand::Raster);
    let mut b = EscposBuilder::for_paper(Some(profile));
    let data = json!({ "business_name": "Bar Manolo", "locale": "es" });
    crate::escpos::diagnostic::render_diagnostic(
        &mut b,
        "network:192.168.1.50:9100",
        &data,
        &profile,
    );
    let mut image = Strip::new(576, 0);
    draw(&b.into_ops(), &profile, &mut image).expect("drawn");
    let path = std::env::var("PAPER_PNG").unwrap_or_else(|_| "paper.png".into());
    let file = std::io::BufWriter::new(std::fs::File::create(&path).expect("the PNG file"));
    let mut encoder = png::Encoder::new(file, image.width as u32, image.height as u32);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::One);
    let inverted: Vec<u8> = image.bits.iter().map(|b| !b).collect();
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(&inverted))
        .expect("written");
}

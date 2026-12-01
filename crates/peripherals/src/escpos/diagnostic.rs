//! The test page, and the diagnostic ticket a printer with a profile prints instead: what that
//! profile does with currency signs, accents, sizes, amounts, the width, a QR and a barcode.

use super::builder::{Align, EscposBuilder};
use super::charset;
use super::fields::{now_ymd_hms, str_field};
use super::locale::{Label, Locale};
use super::profile::{wire_name, PrintMode, PrintProfile};
use super::PRODUCT_NAME;

/// The samples, as the business's customers write them.
const CURRENCY_SYMBOLS: &str = "€ $ £ ¥ ₹";
const SPANISH: &str = "á é í ó ú ñ Ñ ü ¿ ¡";
const ROMANIAN: &str = "ă â î ș ț";

/// A QR and a barcode the printer can draw on any roll: the product's site and an EAN13 of 12
/// digits, whose check digit the printer adds.
const SAMPLE_QR: &str = "https://erplora.com";
const SAMPLE_EAN13: &str = "841234567890";

fn header(b: &mut EscposBuilder, printer_id: &str, data: &serde_json::Value, t: Locale) {
    b.set(Align::Center, false, false, false);
    b.rule('=');
    b.set(Align::Center, true, true, false);
    b.text(&format!(
        "{}\n",
        str_field(data, "business_name", PRODUCT_NAME)
    ));
    b.set(Align::Center, false, false, false);
    b.rule('-');
    b.text(&format!("{}\n", t.label(Label::TestPageOk)));
    b.text(&format!("{}\n", now_ymd_hms()));
    b.rule('-');
    b.text(&format!(
        "{}{printer_id}\n",
        t.label(Label::TestPagePrinter)
    ));
}

/// The sheet «Probar» prints on a printer without a profile.
pub(super) fn render_test_page(b: &mut EscposBuilder, printer_id: &str, data: &serde_json::Value) {
    header(b, printer_id, data, Locale::from_document(data));
    b.rule('=');
    b.cut();
}

/// The diagnostic ticket. It never opens the drawer: it is paper only.
///
/// In text mode a sample character the printer's table lacks prints as `?`, with a line saying
/// so: the ticket is there to show what the table does, so it does not turn itself into an image
/// the way a real ticket would.
pub(super) fn render_diagnostic(
    b: &mut EscposBuilder,
    printer_id: &str,
    data: &serde_json::Value,
    profile: &PrintProfile,
) {
    let t = Locale::from_document(data);
    header(b, printer_id, data, t);
    b.rule('=');
    let mut missing = false;
    for (label, sample) in [
        (Label::CurrencySymbols, CURRENCY_SYMBOLS),
        (Label::Spanish, SPANISH),
        (Label::Romanian, ROMANIAN),
    ] {
        b.set(Align::Left, true, false, false)
            .text(&format!("{}\n", t.label(label)));
        let (printable, lacks) = as_the_table_prints(b, sample, profile);
        missing |= lacks;
        b.set(Align::Left, false, false, false)
            .text(&format!("{printable}\n"));
    }
    if missing {
        b.text(&format!("{}\n", t.label(Label::MissingFromTable)));
    }
    b.rule('-');
    for (label, bold, double_h, double_w) in [
        (Label::Normal, false, false, false),
        (Label::Bold, true, false, false),
        (Label::DoubleHeight, false, true, false),
        (Label::DoubleWidth, false, false, true),
    ] {
        b.set(Align::Left, bold, double_h, double_w)
            .text(&format!("{}\n", t.label(label)));
    }
    amounts(b, t);
    ruler(b, profile, t);
    b.set(Align::Center, false, false, false).qr(SAMPLE_QR);
    b.barcode(SAMPLE_EAN13);
    profile_lines(b, profile, t);
    b.set(Align::Center, false, false, false).rule('=');
    b.cut();
}

/// The sample as the printer prints it: with `?` where its table lacks a character in text mode.
fn as_the_table_prints(b: &EscposBuilder, sample: &str, profile: &PrintProfile) -> (String, bool) {
    if profile.print_mode == PrintMode::Graphic {
        return (sample.to_string(), false);
    }
    let mut lacks = false;
    let printable = b
        .printable(sample)
        .chars()
        .map(|c| {
            if charset::encode(&c.to_string(), profile.encoding).is_ok() {
                c
            } else {
                lacks = true;
                '?'
            }
        })
        .collect();
    (printable, lacks)
}

fn amounts(b: &mut EscposBuilder, t: Locale) {
    b.set(Align::Left, false, false, false).rule('-');
    b.total_line(t.label(Label::Subtotal), 1234.5);
    b.total_line(t.label(Label::Tax), 259.25);
    b.set(Align::Left, true, true, false)
        .total_line(t.label(Label::Total), 1493.75);
    b.set(Align::Left, false, false, false);
}

/// A digit per column, so a roll that is narrower than the profile says shows where it ends.
fn ruler(b: &mut EscposBuilder, profile: &PrintProfile, t: Locale) {
    b.rule('-');
    let columns = b.columns();
    let digits: String = (1..=columns)
        .map(|i| char::from(b'0' + (i % 10) as u8))
        .collect();
    b.text(&format!("{digits}\n"));
    let width = profile.paper_width;
    b.text(&format!(
        "{}{} mm, {columns} {}, {} {}\n",
        t.label(Label::Width),
        wire_name(&width),
        t.label(Label::Columns),
        width.dots(),
        t.label(Label::Dots),
    ));
}

fn profile_lines(b: &mut EscposBuilder, profile: &PrintProfile, t: Locale) {
    let table = profile
        .code_table
        .map_or_else(|| t.label(Label::NoTable).to_string(), |n| n.to_string());
    let cut = t.label(if profile.auto_cut {
        Label::Yes
    } else {
        Label::No
    });
    b.set(Align::Left, false, false, false);
    for (label, value) in [
        (Label::Mode, wire_name(&profile.print_mode)),
        (Label::Command, wire_name(&profile.graphic_command)),
        (Label::Encoding, wire_name(&profile.encoding)),
        (Label::CodeTable, table),
        (Label::AutoCut, cut.to_string()),
    ] {
        b.text(&format!("{}{value}\n", t.label(label)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::escpos::builder::{Op, Style};
    use crate::escpos::profile::{Encoding, GraphicCommand, PaperWidth};
    use crate::escpos::{render_test_page_with, PaperPath};
    use serde_json::json;

    fn profile(print_mode: PrintMode, encoding: Encoding) -> PrintProfile {
        PrintProfile {
            paper_width: PaperWidth::Mm80,
            print_mode,
            graphic_command: GraphicCommand::Column,
            encoding,
            code_table: Some(19),
            auto_cut: true,
        }
    }

    fn ticket(profile: &PrintProfile, locale: &str) -> Vec<Op> {
        let mut b = EscposBuilder::for_paper(Some(*profile));
        let data = json!({ "business_name": "Bar Manolo", "locale": locale });
        render_diagnostic(&mut b, "network:10.0.0.9:9100", &data, profile);
        b.into_ops()
    }

    fn text_of(ops: &[Op]) -> String {
        ops.iter()
            .filter_map(|op| {
                if let Op::Text(t) = op {
                    Some(t.as_str())
                } else {
                    None
                }
            })
            .collect()
    }

    #[test]
    fn the_image_ticket_shows_every_sample_and_the_profile_it_was_printed_with() {
        let ops = ticket(&profile(PrintMode::Graphic, Encoding::Cp858), "es");
        let text = text_of(&ops);
        for line in [
            CURRENCY_SYMBOLS,
            SPANISH,
            ROMANIAN,
            "Negrita",
            "Doble alto",
            "Doble ancho",
            "Modo: graphic",
            "Comando: column",
            "Codificación: cp858",
            "Tabla: 19",
            "Corte automático: sí",
            "Ancho: 80 mm, 48 columnas, 576 puntos",
            "123456789012345678901234567890123456789012345678\n",
            "Impresora: network:10.0.0.9:9100",
        ] {
            assert!(text.contains(line), "{line:?} in\n{text}");
        }
        assert!(
            text.contains(&format!("TOTAL{}1493,75", " ".repeat(48 - 5 - 7))),
            "{text}"
        );
        assert!(!text.contains('?'), "an image prints every sample");
        assert!(ops.iter().any(|op| matches!(op, Op::Qr { .. })));
        assert!(ops.iter().any(|op| matches!(op, Op::Barcode(_))));
        assert_eq!(ops.last(), Some(&Op::Cut));
    }

    /// A rule in double width is twice the roll: it folds onto a second line.
    #[test]
    fn every_rule_spans_the_roll_once() {
        let ops = ticket(&profile(PrintMode::Graphic, Encoding::Cp858), "es");
        let mut style = Style::default();
        for op in &ops {
            match op {
                Op::Style(next) => style = *next,
                Op::Text(t) if t.starts_with("---") || t.starts_with("===") => {
                    assert!(!style.double_w, "{t:?} printed in double width");
                }
                _ => {}
            }
        }
    }

    #[test]
    fn in_text_mode_what_the_table_lacks_prints_as_a_question_mark_and_says_so() {
        let text = text_of(&ticket(&profile(PrintMode::Text, Encoding::Cp858), "en"));
        assert!(text.contains("€ $ £ ¥ ?\n"), "{text}");
        assert!(text.contains("á é í ó ú ñ Ñ ü ¿ ¡\n"), "{text}");
        assert!(text.contains("? â î ? ?\n"), "{text}");
        assert!(text.contains("? = not in the printer's table"), "{text}");
        let all_there = text_of(&ticket(&profile(PrintMode::Text, Encoding::Utf8), "en"));
        assert!(!all_there.contains("? = not in"), "{all_there}");
    }

    #[test]
    fn the_text_ticket_is_text_and_never_opens_the_drawer() {
        let printed = render_test_page_with(
            "network:10.0.0.9:9100",
            &json!({}),
            Some(&profile(PrintMode::Text, Encoding::Cp858)),
        )
        .expect("printed");
        assert_eq!(
            printed.path,
            PaperPath::Text,
            "the samples do not turn it into an image"
        );
        assert_eq!(
            &printed.bytes[..7],
            &[0x1b, 0x40, 0x1c, 0x2e, 0x1b, 0x74, 19]
        );
        assert!(
            !printed.bytes.windows(2).any(|w| w == [0x1b, 0x70]),
            "no ESC p, no drawer kick"
        );
        assert!(printed.bytes.ends_with(&[0x1d, 0x56, 0x01]));
    }

    #[test]
    fn without_auto_cut_the_ticket_is_not_cut() {
        let mut no_cut = profile(PrintMode::Graphic, Encoding::Cp858);
        no_cut.auto_cut = false;
        let printed = render_test_page_with("usb:TM", &json!({}), Some(&no_cut)).expect("printed");
        assert_eq!(printed.path, PaperPath::Graphic);
        assert!(printed.bytes.ends_with(b"\n\n\n"));
        assert!(text_of(&ticket(&no_cut, "en")).contains("Auto cut: no"));
    }
}

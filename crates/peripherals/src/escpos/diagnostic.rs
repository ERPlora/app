//! The test page, and the diagnostic ticket a printer with a profile prints instead: what that
//! profile does with currency signs, accents, sizes, amounts, the width, a QR and a barcode.

use super::builder::{print_wrapped, Align, EscposBuilder};
use super::charset;
use super::fields::{now_dmy_hm, str_field};
use super::locale::{Label, Locale};
use super::profile::{Encoding, GraphicCommand, PrintMode, PrintProfile};
use super::PRODUCT_NAME;
use crate::print_target::{parse_print_target, PrintTarget};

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
    b.text(&format!("{}\n", now_dmy_hm()));
    b.rule('-');
    let (connection, address) = connection_and_address(printer_id);
    if let Some(connection) = connection {
        let connection = t.label(connection);
        print_wrapped(
            b,
            &format!("{}{connection}", t.label(Label::PrinterConnection)),
        );
    }
    print_wrapped(b, &format!("{}{address}", t.label(Label::PrinterAddress)));
}

/// The printer as the Hub's list of printers shows it: its connection and its address. An id the
/// app cannot read is printed as it came, as its address.
fn connection_and_address(printer_id: &str) -> (Option<Label>, String) {
    match parse_print_target(printer_id) {
        Ok(PrintTarget::Network(n)) => (Some(Label::ConnectionNetwork), n.socket_addr()),
        Ok(PrintTarget::Usb(u)) => (Some(Label::ConnectionUsb), u.queue),
        Ok(PrintTarget::Bluetooth(b)) => (Some(Label::ConnectionBluetooth), b.mac),
        Err(_) => (None, printer_id.to_string()),
    }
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
        let (heading, _) = as_the_table_prints(b, t.label(label), profile);
        b.set(Align::Left, true, false, false)
            .text(&format!("{heading}\n"));
        let (printable, lacks) = as_the_table_prints(b, sample, profile);
        missing |= lacks;
        b.set(Align::Left, false, false, false)
            .text(&format!("{printable}\n"));
    }
    if missing {
        print_wrapped(b, t.label(Label::MissingFromTable));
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
    let line = format!(
        "{}{} mm, {columns} {}, {} {}",
        t.label(Label::Width),
        u16::from(width),
        t.label(Label::Columns),
        width.dots(),
        t.label(Label::Dots),
    );
    print_wrapped(b, &line);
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
    let mode = t.label(match profile.print_mode {
        PrintMode::Graphic => Label::ModeGraphic,
        PrintMode::Text => Label::ModeText,
    });
    let command = t.label(match profile.graphic_command {
        GraphicCommand::Raster => Label::CommandRaster,
        GraphicCommand::Graphics => Label::CommandGraphics,
        GraphicCommand::Column => Label::CommandColumn,
    });
    b.set(Align::Left, false, false, false);
    for (label, value) in [
        (Label::Mode, mode.to_string()),
        (Label::Command, command.to_string()),
        (Label::Encoding, encoding_name(profile.encoding).to_string()),
        (Label::CodeTable, table),
        (Label::AutoCut, cut.to_string()),
    ] {
        print_wrapped(b, &format!("{}{value}", t.label(label)));
    }
}

/// A character set as the Hub's printer form names it, the same in every language.
fn encoding_name(encoding: Encoding) -> &'static str {
    match encoding {
        Encoding::Cp437 => "CP437",
        Encoding::Cp850 => "CP850",
        Encoding::Cp852 => "CP852",
        Encoding::Cp858 => "CP858",
        Encoding::Cp1252 => "CP1252",
        Encoding::Utf8 => "UTF-8",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::escpos::builder::{Op, Style};
    use crate::escpos::profile::PaperWidth;
    use crate::escpos::tests::is_paper_date;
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
        ticket_of("network:10.0.0.9:9100", profile, locale)
    }

    fn ticket_of(printer_id: &str, profile: &PrintProfile, locale: &str) -> Vec<Op> {
        let mut b = EscposBuilder::for_paper(Some(*profile));
        let data = json!({ "business_name": "Bar Manolo", "locale": locale });
        render_diagnostic(&mut b, printer_id, &data, profile);
        b.into_ops()
    }

    /// What the Hub's printer screen calls each value of the profile, `(value, en, es)`: the
    /// paper repeats the form's words, never the value's name on the wire.
    const SCREEN_WORDS: [(&str, &str, &str); 11] = [
        ("graphic", "Graphic", "Gráfico"),
        ("text", "Text", "Texto"),
        ("raster", "Raster (GS v 0)", "Raster (GS v 0)"),
        ("graphics", "Graphics (GS ( L)", "Gráficos (GS ( L)"),
        ("column", "Column (ESC *)", "Columnas (ESC *)"),
        ("cp437", "CP437", "CP437"),
        ("cp850", "CP850", "CP850"),
        ("cp852", "CP852", "CP852"),
        ("cp858", "CP858", "CP858"),
        ("cp1252", "CP1252", "CP1252"),
        ("utf8", "UTF-8", "UTF-8"),
    ];

    fn screen_word<T: serde::Serialize>(value: &T, locale: &str) -> &'static str {
        let wire = serde_json::to_value(value).expect("a value of the profile");
        let (_, en, es) = SCREEN_WORDS
            .iter()
            .find(|(name, _, _)| wire == *name)
            .unwrap_or_else(|| panic!("{wire} has no word on the Hub's screen"));
        if locale == "en" {
            en
        } else {
            es
        }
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
            "Modo de impresión: Gráfico\n",
            "Orden gráfica: Columnas (ESC *)\n",
            "Juego de caracteres: CP858\n",
            "Tabla de caracteres: 19\n",
            "Corte automático: sí\n",
            "Ancho: 80 mm, 48 columnas, 576 puntos",
            "123456789012345678901234567890123456789012345678\n",
            "Conexión: Red\n",
            "Dirección: 10.0.0.9:9100\n",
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

    #[test]
    fn the_english_ticket_uses_the_english_words_of_the_hub_screen() {
        let text = text_of(&ticket(&profile(PrintMode::Text, Encoding::Utf8), "en"));
        for line in [
            "Print mode: Text\n",
            "Graphic command: Column (ESC *)\n",
            "Character set: UTF-8\n",
            "Code table: 19\n",
            "Automatic cut: yes\n",
            "Connection: Network\n",
            "Address: 10.0.0.9:9100\n",
        ] {
            assert!(text.contains(line), "{line:?} in\n{text}");
        }
    }

    /// Every value of every field, in both languages: the paper says the word of the Hub's printer
    /// screen and never the value's name on the wire («graphic», «cp858»), and it dates itself as
    /// every other paper does, never «2026-12-20 13:19:42».
    #[test]
    fn no_profile_value_reaches_the_paper_by_its_internal_name() {
        use strum::IntoEnumIterator;
        for locale in ["es", "en"] {
            let t = Locale::from_document(&json!({ "locale": locale }));
            for (print_mode, graphic_command, encoding) in PrintMode::iter().flat_map(|m| {
                GraphicCommand::iter().flat_map(move |c| Encoding::iter().map(move |e| (m, c, e)))
            }) {
                let mut p = profile(print_mode, encoding);
                p.graphic_command = graphic_command;
                let text = text_of(&ticket(&p, locale));
                for (label, word) in [
                    (Label::Mode, screen_word(&print_mode, locale)),
                    (Label::Command, screen_word(&graphic_command, locale)),
                    (Label::Encoding, screen_word(&encoding, locale)),
                ] {
                    let line = format!("{}{word}\n", t.label(label));
                    assert!(text.contains(&line), "{line:?} in\n{text}");
                }
                let internal: Vec<&str> = text
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|w| SCREEN_WORDS.iter().any(|(name, _, _)| name == w))
                    .collect();
                assert!(internal.is_empty(), "{internal:?} in\n{text}");
                let ok = text.lines().position(|l| l == t.label(Label::TestPageOk));
                let date = ok.and_then(|i| text.lines().nth(i + 1)).unwrap_or_default();
                assert!(is_paper_date(date), "{date:?} in\n{text}");
            }
        }
    }

    /// Named as the Hub's list of printers names it: its connection and its address, never the id
    /// the app sends it by («network:192.168.100.154:9100»).
    #[test]
    fn the_printer_is_named_by_its_connection_and_address() {
        let p = profile(PrintMode::Graphic, Encoding::Cp858);
        for (printer_id, locale, lines) in [
            (
                "network:192.168.100.154:9100",
                "es",
                ["Conexión: Red\n", "Dirección: 192.168.100.154:9100\n"],
            ),
            (
                "network:192.168.100.154:9100",
                "en",
                ["Connection: Network\n", "Address: 192.168.100.154:9100\n"],
            ),
            (
                "usb:TM-T20",
                "es",
                ["Conexión: USB\n", "Dirección: TM-T20\n"],
            ),
            (
                "bluetooth:AA:BB:CC:DD:EE:FF",
                "es",
                ["Conexión: Bluetooth\n", "Dirección: AA:BB:CC:DD:EE:FF\n"],
            ),
        ] {
            let text = text_of(&ticket_of(printer_id, &p, locale));
            for line in lines {
                assert!(text.contains(line), "{line:?} in\n{text}");
            }
            assert!(!text.contains(printer_id), "{printer_id} in\n{text}");
        }
        let unknown = text_of(&ticket_of("lpt1", &p, "es"));
        assert!(unknown.contains("Dirección: lpt1\n"), "{unknown}");
        assert!(!unknown.contains("Conexión"), "{unknown}");
    }

    /// A line longer than the roll is folded by the printer wherever its columns end, cutting a
    /// word in two («384 p / untos» on 58 mm): every line of the ticket fits, on both rolls.
    #[test]
    fn every_line_fits_the_roll() {
        for paper_width in [PaperWidth::Mm58, PaperWidth::Mm80] {
            for locale in ["es", "en"] {
                let mut p = profile(PrintMode::Text, Encoding::Cp437);
                p.paper_width = paper_width;
                p.graphic_command = GraphicCommand::Graphics;
                let mut style = Style::default();
                for op in ticket(&p, locale) {
                    match op {
                        Op::Style(next) => style = next,
                        Op::Text(t) => {
                            for line in t.lines() {
                                let columns =
                                    line.chars().count() * (1 + usize::from(style.double_w));
                                assert!(
                                    columns <= paper_width.columns(),
                                    "{locale}, {paper_width:?}: {line:?}"
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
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

    /// On every table and in both languages, a word of the ticket the table lacks («Español» on
    /// CP852) prints as `?` like the samples do: as an image the ticket no longer shows what the
    /// printer's table does.
    #[test]
    fn in_text_mode_no_table_turns_the_ticket_into_an_image() {
        use strum::IntoEnumIterator;
        for locale in ["es", "en"] {
            for encoding in Encoding::iter() {
                let data = json!({ "business_name": "Bar Manolo", "locale": locale });
                let printed = render_test_page_with(
                    "network:10.0.0.9:9100",
                    &data,
                    Some(&profile(PrintMode::Text, encoding)),
                )
                .expect("printed");
                assert_eq!(printed.path, PaperPath::Text, "{locale}, {encoding:?}");
            }
        }
        let cp852 = text_of(&ticket(&profile(PrintMode::Text, Encoding::Cp852), "es"));
        assert!(cp852.contains("Espa?ol\n"), "{cp852}");
    }

    #[test]
    fn without_auto_cut_the_ticket_is_not_cut() {
        let mut no_cut = profile(PrintMode::Graphic, Encoding::Cp858);
        no_cut.auto_cut = false;
        let printed = render_test_page_with("usb:TM", &json!({}), Some(&no_cut)).expect("printed");
        assert_eq!(printed.path, PaperPath::Graphic);
        assert!(printed.bytes.ends_with(b"\n\n\n"));
        assert!(text_of(&ticket(&no_cut, "en")).contains("Automatic cut: no"));
    }
}

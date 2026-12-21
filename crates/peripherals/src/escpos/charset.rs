//! Text as the printer's character table carries it, for the paper printed with a profile.

use super::profile::Encoding;
use icu_normalizer::ComposingNormalizerBorrowed;
use oem_cp::code_table::{
    ENCODING_TABLE_CP437, ENCODING_TABLE_CP850, ENCODING_TABLE_CP852, ENCODING_TABLE_CP858,
};
use oem_cp::{encode_char_checked, OEMCPHashMap};

/// The plain form of the typography a translator types (dashes, curly quotes, the ellipsis and
/// the spaces that are not the plain one): a printer column does not care which one it was.
pub(super) fn plain_typography(c: char) -> Option<&'static str> {
    Some(match c {
        // Hyphen..horizontal bar (en/em dash included) and the minus sign.
        '\u{2010}'..='\u{2015}' | '\u{2212}' => "-",
        '\u{2018}'..='\u{201B}' | '\u{2032}' => "'",
        '\u{201C}'..='\u{201F}' | '\u{2033}' => "\"",
        '\u{2026}' => "...",
        '\u{00A0}' | '\u{2007}' | '\u{2009}' | '\u{202F}' => " ",
        _ => return None,
    })
}

/// The text with no control character but the line feed, and an accent typed apart joined to its
/// letter. The printer reads `ESC`, `GS`, `FS` and the rest as the start of a command, so a control
/// character in text a customer types — a dish note ordered from a table's QR with no session —
/// would open the cash drawer, cut the paper or reset the printer. The printer's own commands are
/// emitted apart from this text path, so cleaning here never touches them.
pub(super) fn clean(txt: &str) -> String {
    let one_line_break = txt.replace("\r\n", "\n");
    let printable = one_line_break.chars().filter_map(without_control);
    ComposingNormalizerBorrowed::new_nfc().normalize_iter(printable).collect()
}

/// What prints in the place of `c`: the line feed as it is, a space for the control characters that
/// are white space, so the words around them stay apart, and nothing for the other C0
/// (`0x00`–`0x1F`) and C1 (`0x80`–`0x9F`).
fn without_control(c: char) -> Option<char> {
    match c {
        '\n' => Some(c),
        '\t' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' => Some(' '),
        '\0'..='\u{1F}' | '\u{80}'..='\u{9F}' => None,
        _ => Some(c),
    }
}

/// The text a profiled paper prints: [`clean`], typography made plain, and the euro written `EUR`
/// only where the paper cannot print `€`.
pub(super) fn normalize(txt: &str, euro_prints: bool) -> String {
    let mut out = String::with_capacity(txt.len());
    for c in clean(txt).chars() {
        match plain_typography(c) {
            Some(plain) => out.push_str(plain),
            None if c == '€' && !euro_prints => out.push_str("EUR"),
            None => out.push(c),
        }
    }
    out
}

/// The bytes of `txt` in `encoding`, or the first character the table does not have.
pub(super) fn encode(txt: &str, encoding: Encoding) -> Result<Vec<u8>, char> {
    let table: &OEMCPHashMap<char, u8> = match encoding {
        Encoding::Utf8 => return Ok(txt.as_bytes().to_vec()),
        Encoding::Cp1252 => return encode_windows_1252(txt),
        Encoding::Cp437 => &ENCODING_TABLE_CP437,
        Encoding::Cp850 => &ENCODING_TABLE_CP850,
        Encoding::Cp852 => &ENCODING_TABLE_CP852,
        Encoding::Cp858 => &ENCODING_TABLE_CP858,
    };
    txt.chars()
        .map(|c| encode_char_checked(c, table).ok_or(c))
        .collect()
}

fn encode_windows_1252(txt: &str) -> Result<Vec<u8>, char> {
    use encoding_rs::EncoderResult;
    let mut encoder = encoding_rs::WINDOWS_1252.new_encoder();
    let (mut out, mut chunk, mut rest) = (Vec::with_capacity(txt.len()), [0u8; 256], txt);
    loop {
        let (result, read, written) =
            encoder.encode_from_utf8_without_replacement(rest, &mut chunk, true);
        out.extend_from_slice(&chunk[..written]);
        rest = &rest[read..];
        match result {
            EncoderResult::InputEmpty => return Ok(out),
            EncoderResult::Unmappable(c) => return Err(c),
            EncoderResult::OutputFull => {}
        }
    }
}

/// Whether `€` reaches this table as the euro.
pub(super) fn has_euro(encoding: Encoding) -> bool {
    encode("€", encoding).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_euro_is_the_byte_of_each_table() {
        assert_eq!(encode("€", Encoding::Cp858), Ok(vec![0xD5]));
        assert_eq!(encode("€", Encoding::Cp1252), Ok(vec![0x80]));
        assert_eq!(encode("€", Encoding::Utf8), Ok("€".as_bytes().to_vec()));
        for without in [Encoding::Cp437, Encoding::Cp850, Encoding::Cp852] {
            assert_eq!(encode("12 €", without), Err('€'), "{without:?}");
            assert!(!has_euro(without), "{without:?}");
        }
    }

    #[test]
    fn a_long_text_comes_out_whole_in_windows_1252() {
        assert_eq!(
            encode(&"é".repeat(300), Encoding::Cp1252),
            Ok(vec![0xE9; 300])
        );
    }

    #[test]
    fn spanish_letters_are_the_bytes_of_each_table() {
        assert_eq!(encode("ñÁ", Encoding::Cp858), Ok(vec![0xA4, 0xB5]));
        assert_eq!(encode("ñÁ", Encoding::Cp1252), Ok(vec![0xF1, 0xC1]));
        assert_eq!(encode("ñ", Encoding::Cp437), Ok(vec![0xA4]));
        assert_eq!(
            encode("Á", Encoding::Cp437),
            Err('Á'),
            "cp437 has no capital Á"
        );
    }

    #[test]
    fn romanian_letters_reach_the_table_that_has_them_and_name_the_one_missing() {
        assert_eq!(encode("ăâî", Encoding::Cp852), Ok(vec![0xC7, 0x83, 0x8C]));
        assert_eq!(encode("ăș", Encoding::Cp1252), Err('ă'));
        assert_eq!(encode("₹", Encoding::Cp858), Err('₹'));
    }

    #[test]
    fn the_euro_stays_a_euro_only_where_it_prints() {
        assert_eq!(normalize("12 € — “ok”…", true), "12 € - \"ok\"...");
        assert_eq!(normalize("12 €", false), "12 EUR");
        assert_eq!(
            normalize("cafe\u{301}", true),
            "café",
            "one column per letter"
        );
    }

    /// A customer types ESC/POS commands into a dish note from the table's QR — ESC p (open the
    /// drawer), GS V 1 (cut), ESC @ (reset), and a C1 control. Every C0/C1 control character but
    /// the line feed is dropped before the text becomes printer bytes, so the note prints as the
    /// letters typed and nothing is executed.
    #[test]
    fn control_characters_a_customer_types_never_reach_the_paper() {
        let note = "Sin\u{1b}pcebolla\u{1d}V1\u{90}\nmesa\u{1b}@4";
        let printed = normalize(note, true);
        assert_eq!(printed, "SinpcebollaV1\nmesa@4");
        assert!(!printed.contains('\u{1b}') && !printed.contains('\u{1d}'), "no ESC/GS: {printed:?}");
        assert!(printed.contains('\n'), "the line break stays: {printed:?}");
    }

    /// The control characters that are white space keep the words around them apart: each one
    /// prints as a space. The line feed stays, and the carriage return of a Windows line break
    /// goes with it instead of leaving a space at the end of the line.
    #[test]
    fn a_control_character_that_is_white_space_prints_as_a_space() {
        for blank in ['\t', '\r', '\u{0B}', '\u{0C}', '\u{85}'] {
            assert_eq!(normalize(&format!("sin{blank}cebolla"), true), "sin cebolla", "{blank:?}");
        }
        assert_eq!(normalize("a\tb\nc", true), "a b\nc");
        assert_eq!(normalize("Calle Mayor 1\r\nMadrid", true), "Calle Mayor 1\nMadrid");
        assert_eq!(normalize("a\n\rb\r\r\nc", true), "a\n b \nc");
    }

    /// Cleaning the text leaves its letters alone, also an accent typed apart, and a control
    /// character that is not white space still disappears without leaving a gap.
    #[test]
    fn accents_survive_the_cleaning_and_other_controls_leave_no_gap() {
        assert_eq!(
            normalize("pin\u{303}a\tjalapeño\u{90}s\r\nÁrbol\u{1b}", true),
            "piña jalapeños\nÁrbol"
        );
    }
}

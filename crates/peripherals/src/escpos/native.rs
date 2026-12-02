//! The paper as text in the printer's own font: the ESC/POS commands of each step.

use super::builder::{Align, Op, Style};
use super::charset;
use super::profile::{Encoding, PrintProfile};
use oem_cp::{Cp437, StrExt};

/// `ESC @`: back to the printer's defaults, whatever the last job left set.
pub(super) const RESET: [u8; 2] = [0x1b, 0x40];

/// `FS .`: leaves the double-byte (Kanji or Chinese) character mode. Many cheap thermal printers
/// power on in it, and `ESC @` brings it back: every byte from 0x80 up is then read as half of a
/// two-byte character, and `ESC t n` has no visible effect until it is cancelled.
pub(super) const CANCEL_DOUBLE_BYTE: [u8; 2] = [0x1c, 0x2e];

/// The feed that takes the last line past the cutter, and the partial cut (`GS V 1`).
pub(super) const FEED: &[u8] = b"\n\n\n";
pub(super) const CUT: [u8; 3] = [0x1d, 0x56, 0x01];

/// The paper without a profile: cp437, whatever it lacks as `?`, and always cut.
pub(super) fn legacy_bytes(ops: &[Op]) -> Vec<u8> {
    let encode = |txt: &str| {
        Ok(txt
            .to_cp_lossy::<Cp437>()
            .into_iter()
            .map(|cp| cp.0)
            .collect())
    };
    let mut buf = Vec::new();
    match write_ops(&mut buf, ops, encode, true) {
        Ok(()) | Err(_) => buf,
    }
}

/// The paper with a profile in text mode: reset, the single-byte mode for a single-byte table, the
/// table if one is asked for, the text in the profile's encoding. A character the encoding lacks
/// comes back as the error, before any byte is sent, so the job can be drawn as an image instead
/// of printing a `?`.
pub(super) fn text_bytes(ops: &[Op], profile: &PrintProfile) -> Result<Vec<u8>, char> {
    let mut buf = RESET.to_vec();
    if profile.encoding != Encoding::Utf8 {
        buf.extend_from_slice(&CANCEL_DOUBLE_BYTE);
    }
    if let Some(table) = profile.code_table {
        buf.extend_from_slice(&[0x1b, 0x74, table]);
    }
    write_ops(
        &mut buf,
        ops,
        |txt| charset::encode(txt, profile.encoding),
        profile.auto_cut,
    )?;
    Ok(buf)
}

fn write_ops(
    buf: &mut Vec<u8>,
    ops: &[Op],
    encode: impl Fn(&str) -> Result<Vec<u8>, char>,
    auto_cut: bool,
) -> Result<(), char> {
    for op in ops {
        match op {
            Op::Style(style) => buf.extend_from_slice(&style_bytes(*style)),
            Op::Text(txt) => buf.extend(encode(txt)?),
            Op::Barcode(code) => buf.extend(barcode_bytes(code)),
            Op::Qr { data, module_dots } => buf.extend(qr_bytes(data.as_bytes(), *module_dots)),
            Op::Logo(_) => {}
            Op::Cut => buf.extend(cut_bytes(auto_cut)),
        }
    }
    Ok(())
}

pub(super) fn cut_bytes(auto_cut: bool) -> Vec<u8> {
    let mut bytes = FEED.to_vec();
    if auto_cut {
        bytes.extend_from_slice(&CUT);
    }
    bytes
}

/// `ESC a n` (alignment), `ESC E n` (bold) and `GS ! n` (0x10 double height, 0x20 double width).
pub(super) fn style_bytes(style: Style) -> [u8; 9] {
    let mut size = 0u8;
    if style.double_h {
        size |= 0x10;
    }
    if style.double_w {
        size |= 0x20;
    }
    [
        0x1b,
        0x61,
        align_byte(style.align),
        0x1b,
        0x45,
        u8::from(style.bold),
        0x1d,
        0x21,
        size,
    ]
}

pub(super) fn align_byte(align: Align) -> u8 {
    match align {
        Align::Left => 0,
        Align::Center => 1,
        Align::Right => 2,
    }
}

/// `GS k`, function B, with its height (`GS h`), module width (`GS w`) and the human-readable
/// line below in font A (`GS H 2`, `GS f 0`): 12-13 digits are an EAN13 (the printer adds the
/// checksum to 12), anything else a CODE128 in code set B with what is not printable ASCII as `?`.
pub(super) fn barcode_bytes(code: &str) -> Vec<u8> {
    let mut buf = vec![0x1d, 0x68, 80, 0x1d, 0x77, 2, 0x1d, 0x48, 2, 0x1d, 0x66, 0];
    let all_digits = code.chars().all(|c| c.is_ascii_digit());
    if all_digits && (code.len() == 12 || code.len() == 13) {
        buf.extend_from_slice(&[0x1d, 0x6b, 67, code.len() as u8]);
        buf.extend_from_slice(code.as_bytes());
    } else {
        let mut payload: Vec<u8> = Vec::with_capacity(code.len() + 2);
        payload.extend_from_slice(b"{B");
        payload.extend(
            code.bytes()
                .map(|b| if (0x20..0x7f).contains(&b) { b } else { b'?' }),
        );
        buf.extend_from_slice(&[0x1d, 0x6b, 73, payload.len() as u8]);
        buf.extend_from_slice(&payload);
    }
    buf.push(b'\n');
    buf
}

/// The QR in Epson's sequence of `GS ( k` functions: 165 model 2, 167 module size, 169 error
/// correction M, 180 store the data, 181 print it.
fn qr_bytes(data: &[u8], module_dots: u8) -> Vec<u8> {
    let mut buf = vec![0x1d, 0x28, 0x6b, 4, 0, 49, 65, 50, 0];
    buf.extend_from_slice(&[0x1d, 0x28, 0x6b, 3, 0, 49, 67, module_dots]);
    buf.extend_from_slice(&[0x1d, 0x28, 0x6b, 3, 0, 49, 69, 49]);
    let len = data.len() + 3;
    buf.extend_from_slice(&[
        0x1d,
        0x28,
        0x6b,
        (len & 0xff) as u8,
        (len >> 8) as u8,
        49,
        80,
        48,
    ]);
    buf.extend_from_slice(data);
    buf.extend_from_slice(&[0x1d, 0x28, 0x6b, 3, 0, 49, 81, 48]);
    buf.push(b'\n');
    buf
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::escpos::{Encoding, GraphicCommand, PaperWidth, PrintMode};

    fn profile(code_table: Option<u8>) -> PrintProfile {
        PrintProfile {
            paper_width: PaperWidth::Mm58,
            print_mode: PrintMode::Text,
            graphic_command: GraphicCommand::Raster,
            encoding: Encoding::Cp1252,
            code_table,
            auto_cut: true,
        }
    }

    #[test]
    fn text_mode_puts_the_reset_then_the_single_byte_mode_then_the_table_before_the_text() {
        let ops = [Op::Text("€\n".into()), Op::Cut];
        assert_eq!(
            text_bytes(&ops, &profile(Some(16))),
            Ok([
                &[0x1b, 0x40, 0x1c, 0x2e, 0x1b, 0x74, 16, 0x80, b'\n'][..],
                b"\n\n\n",
                &CUT
            ]
            .concat())
        );
    }

    #[test]
    fn text_mode_names_the_character_its_table_lacks() {
        assert_eq!(
            text_bytes(&[Op::Text("₹".into())], &profile(None)),
            Err('₹')
        );
    }

    #[test]
    fn the_legacy_paper_never_fails_and_marks_what_cp437_lacks() {
        assert_eq!(legacy_bytes(&[Op::Text("₹ é".into())]), b"? \x82");
    }
}

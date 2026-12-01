//! The encoding probe ticket. A printer cannot say which code page it carries, so the business
//! picks it on paper: one lettered line per candidate the hub proposes, each printed in its own
//! table, and the screen shows the same letters.

use super::builder::{Align, Style};
use super::charset;
use super::locale::{Label, Locale};
use super::native::{self, CANCEL_DOUBLE_BYTE, RESET};
use super::profile::Encoding;
use crate::PeripheralError;
use serde::Deserialize;

/// As many lines as a short ticket holds.
const MAX_CANDIDATES: usize = 12;

/// What each line prints: characters every candidate is meant to carry.
const SAMPLE: [char; 3] = ['€', 'á', 'ñ'];

#[derive(Debug, Deserialize)]
pub(super) struct Candidate {
    label: String,
    encoding: Encoding,
    #[serde(default)]
    code_table: Option<u8>,
}

/// The candidates of a test-print document, or `None` when it carries no probe (absent or `null`).
pub(super) fn candidates(data: &serde_json::Value) -> crate::Result<Option<Vec<Candidate>>> {
    let value = match data.get("encoding_probe") {
        None | Some(serde_json::Value::Null) => return Ok(None),
        Some(value) => value,
    };
    let list: Vec<Candidate> = serde_json::from_value(value.clone())
        .map_err(|e| invalid(format!("encoding probe: {e}")))?;
    if list.is_empty() {
        return Err(invalid(
            "encoding probe: empty, it needs one candidate at least".into(),
        ));
    }
    if list.len() > MAX_CANDIDATES {
        return Err(invalid(format!(
            "encoding probe: {} candidates, at most {MAX_CANDIDATES} fit on the ticket",
            list.len()
        )));
    }
    Ok(Some(list))
}

fn invalid(message: String) -> PeripheralError {
    PeripheralError::InvalidPayload(message)
}

/// The ticket, always in the printer's own font whatever the profile's mode: it is there to show
/// what the printer's tables do. It never opens the drawer.
pub(super) fn render(candidates: &[Candidate], locale: Locale, auto_cut: bool) -> Vec<u8> {
    let mut buf = [&RESET[..], &CANCEL_DOUBLE_BYTE].concat();
    buf.extend_from_slice(&native::style_bytes(Style {
        bold: true,
        ..Style::default()
    }));
    // No table is chosen yet, so the title is plain ASCII in every language.
    buf.extend_from_slice(locale.label(Label::EncodingProbeTitle).as_bytes());
    buf.push(b'\n');
    let mut single_byte_mode = true;
    for candidate in candidates {
        single_byte_mode = candidate_line(&mut buf, candidate, single_byte_mode);
    }
    buf.extend_from_slice(&[0x1b, 0x74, 0]);
    buf.extend(native::cut_bytes(auto_cut));
    buf
}

/// One line, started as a real job in its encoding starts, so the line the business picks is what
/// its tickets will look like: a UTF-8 job does not cancel the double-byte mode, so its line goes
/// back to the printer's defaults with `ESC @`, and the next single-byte line cancels it again.
/// Returns whether the double-byte mode is cancelled after the line.
fn candidate_line(buf: &mut Vec<u8>, candidate: &Candidate, single_byte_mode: bool) -> bool {
    let utf8 = candidate.encoding == Encoding::Utf8;
    if utf8 {
        buf.extend_from_slice(&RESET);
    } else if !single_byte_mode {
        buf.extend_from_slice(&CANCEL_DOUBLE_BYTE);
    }
    if let Some(table) = candidate.code_table {
        buf.extend_from_slice(&[0x1b, 0x74, table]);
    }
    let large = Style {
        align: Align::Left,
        bold: false,
        double_h: true,
        double_w: true,
    };
    buf.extend_from_slice(&native::style_bytes(large));
    buf.extend(encodable(&candidate.label, candidate.encoding));
    buf.extend_from_slice(&native::style_bytes(Style::default()));
    buf.extend_from_slice(b"  ");
    buf.extend(sample(candidate.encoding));
    buf.push(b'\n');
    !utf8
}

/// The sample in `encoding`: the euro as `EUR` where the table has none, as every ticket on that
/// table writes it, and a letter the table lacks left out rather than printed as a `?`.
fn sample(encoding: Encoding) -> Vec<u8> {
    let mut out = Vec::new();
    for c in SAMPLE {
        let bytes = match charset::encode(&c.to_string(), encoding) {
            Ok(bytes) => bytes,
            Err(_) if c == '€' => b"EUR".to_vec(),
            Err(_) => continue,
        };
        if !out.is_empty() {
            out.push(b' ');
        }
        out.extend(bytes);
    }
    out
}

/// What `encoding` can print of `txt`, the rest left out.
fn encodable(txt: &str, encoding: Encoding) -> Vec<u8> {
    txt.chars()
        .filter_map(|c| charset::encode(&c.to_string(), encoding).ok())
        .flatten()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_is_what_each_table_carries_of_the_euro_and_the_two_letters() {
        for (encoding, expected) in [
            (Encoding::Cp437, &b"EUR \xA0 \xA4"[..]),
            (Encoding::Cp850, b"EUR \xA0 \xA4"),
            (Encoding::Cp852, b"EUR \xA0"),
            (Encoding::Cp858, b"\xD5 \xA0 \xA4"),
            (Encoding::Cp1252, b"\x80 \xE1 \xF1"),
            (Encoding::Utf8, "€ á ñ".as_bytes()),
        ] {
            assert_eq!(sample(encoding), expected, "{encoding:?}");
        }
    }

    #[test]
    fn a_label_keeps_only_what_its_table_prints() {
        assert_eq!(encodable("Añ₹", Encoding::Cp437), b"A\xA4");
    }
}

//! The bundled monospace font, drawn into the printer's 12 × 24 cell.

use super::{Strip, CELL_HEIGHT_DOTS, CELL_WIDTH_DOTS, LINE_GAP_DOTS};
use crate::escpos::builder::Style;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Noto Sans Mono (SIL Open Font License 1.1, `fonts/OFL.txt`): Latin with its extensions A and
/// B, Greek, Cyrillic and the currency signs, so a name or a price never prints as a box.
const FONT_BYTES: &[u8] = include_bytes!("../../../fonts/NotoSansMono-Regular.ttf");

/// The size at which the font's advance (600 units of its 1000) is one cell wide.
const PIXELS_PER_EM: f32 = 20.0;

/// Dots of the cell above the baseline, leaving five below it for a descender or the comma of «ș».
const BASELINE_IN_CELL: i32 = 19;

/// A capital with a ring or a stacked accent (Å, Ǻ) rises above the cell: it may take the line gap
/// over it, so a glyph is drawn in a box that taller and nothing is cut.
const ROWS_ABOVE_CELL: usize = LINE_GAP_DOTS;
const GLYPH_ROWS: usize = ROWS_ABOVE_CELL + CELL_HEIGHT_DOTS;

/// A few letters (ď, ŉ) reach a dot past their cell, as in any monospace font: the box gives them
/// two dots on each side.
const COLUMNS_BESIDE_CELL: usize = 2;
const GLYPH_COLUMNS: usize = COLUMNS_BESIDE_CELL + CELL_WIDTH_DOTS + COLUMNS_BESIDE_CELL;
const BASELINE: i32 = ROWS_ABOVE_CELL as i32 + BASELINE_IN_CELL;

/// Coverage from which a dot is inked: half, so strokes keep their width.
const INK: u8 = 128;

/// A glyph in its box: one row per entry, the leftmost dot in the high bit.
type Glyph = [u16; GLYPH_ROWS];

fn font() -> crate::Result<&'static fontdue::Font> {
    static FONT: OnceLock<Result<fontdue::Font, String>> = OnceLock::new();
    FONT.get_or_init(|| {
        fontdue::Font::from_bytes(FONT_BYTES, fontdue::FontSettings::default())
            .map_err(str::to_string)
    })
    .as_ref()
    .map_err(|e| {
        crate::PeripheralError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("the bundled font cannot be read: {e}"),
        ))
    })
}

/// Whether the font has a glyph of its own for `c`.
#[cfg(test)]
pub(in crate::escpos) fn covers(c: char) -> bool {
    font().is_ok_and(|f| f.lookup_glyph_index(c) != 0)
}

/// Draws characters, each rasterised once per job.
pub(super) struct Painter {
    font: &'static fontdue::Font,
    glyphs: HashMap<char, Glyph>,
}

impl Painter {
    pub(super) fn load() -> crate::Result<Self> {
        Ok(Self {
            font: font()?,
            glyphs: HashMap::new(),
        })
    }

    /// `c` in the cell whose top left corner is `(x, top)`, scaled by the style's double width and
    /// height. Bold inks each dot once more to its right, as the printer's emphasised mode does.
    pub(super) fn draw(&mut self, strip: &mut Strip, c: char, style: Style, x: usize, top: usize) {
        let sx = if style.double_w { 2 } else { 1 };
        let sy = if style.double_h { 2 } else { 1 };
        let ink = if style.bold { 2 * sx } else { sx };
        let font = self.font;
        let glyph = *self.glyphs.entry(c).or_insert_with(|| rasterize(font, c));
        for (row, bits) in glyph.iter().enumerate() {
            // What rises above the line's gap is clipped.
            let Some(y) = (top + row * sy).checked_sub(ROWS_ABOVE_CELL * sy) else {
                continue;
            };
            for col in 0..GLYPH_COLUMNS {
                if bits & (1 << (GLYPH_COLUMNS - 1 - col)) != 0 {
                    if let Some(dot) = (x + col * sx).checked_sub(COLUMNS_BESIDE_CELL * sx) {
                        strip.fill(dot, y, ink, sy);
                    }
                }
            }
        }
    }
}

fn rasterize(font: &fontdue::Font, c: char) -> Glyph {
    let mut glyph = [0u16; GLYPH_ROWS];
    if c.is_whitespace() || c.is_control() {
        return glyph;
    }
    let (metrics, coverage) = font.rasterize(c, PIXELS_PER_EM);
    let top = BASELINE - (metrics.ymin + metrics.height as i32);
    for (i, ink) in coverage.iter().enumerate() {
        let x = COLUMNS_BESIDE_CELL as i32 + metrics.xmin + (i % metrics.width.max(1)) as i32;
        let y = top + (i / metrics.width.max(1)) as i32;
        let inside = (0..GLYPH_COLUMNS as i32).contains(&x) && (0..GLYPH_ROWS as i32).contains(&y);
        if *ink >= INK && inside {
            glyph[y as usize] |= 1 << (GLYPH_COLUMNS as i32 - 1 - x);
        }
    }
    glyph
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the paper of a Spanish or Romanian business, and the diagnostic ticket, must print.
    const REQUIRED: &str = "€$£¥₹áéíóúñÑüÜ¿¡ÁÉÍÓÚăâîșțĂÂÎȘȚ";

    /// Basic Latin, Latin-1 (without its soft hyphen) and Latin Extended-A and B.
    fn latin() -> impl Iterator<Item = char> {
        (0x20u32..0x7f)
            .chain(0xa1..=0xff)
            .filter(|&c| c != 0xad)
            .chain(0x100..0x250)
            .filter_map(char::from_u32)
    }

    #[test]
    fn the_font_draws_every_character_the_paper_needs() {
        let missing: Vec<char> = latin()
            .chain(REQUIRED.chars())
            .filter(|c| !covers(*c))
            .collect();
        assert!(missing.is_empty(), "the bundled font lacks {missing:?}");
    }

    #[test]
    fn no_letter_loses_ink_to_its_box() {
        let font = font().expect("the bundled font reads");
        // Two letters in one code point (ǅ, ǈ, ǋ, ǲ and Ƣ): the font draws them two cells wide, and
        // a monospace line has one cell for each. Nobody types them; «dz» is typed as two letters.
        let two_letters =
            |c: &char| matches!(*c as u32, 0x1c4..=0x1cc | 0x1f1..=0x1f3 | 0x1a2 | 0x1a3);
        for c in latin().filter(|c| !two_letters(c)).chain(REQUIRED.chars()) {
            let (m, coverage) = font.rasterize(c, PIXELS_PER_EM);
            let top = BASELINE - (m.ymin + m.height as i32);
            for (i, _) in coverage.iter().enumerate().filter(|(_, ink)| **ink >= INK) {
                let x = COLUMNS_BESIDE_CELL as i32 + m.xmin + (i % m.width) as i32;
                let y = top + (i / m.width) as i32;
                assert!(
                    (0..GLYPH_COLUMNS as i32).contains(&x) && (0..GLYPH_ROWS as i32).contains(&y),
                    "{c} loses the dot at ({x}, {y}): {m:?}"
                );
            }
        }
    }

    #[test]
    fn every_printable_character_inks_something_and_a_space_nothing() {
        let font = font().expect("the bundled font reads");
        for c in REQUIRED.chars() {
            assert!(
                rasterize(font, c).iter().any(|row| *row != 0),
                "{c} prints blank"
            );
        }
        assert!(rasterize(font, ' ').iter().all(|row| *row == 0));
    }
}

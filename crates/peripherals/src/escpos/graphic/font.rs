//! The bundled monospace font, drawn into the printer's 12 × 24 cell.

use super::{Strip, CELL_HEIGHT_DOTS, CELL_WIDTH_DOTS, LINE_GAP_DOTS};
use crate::escpos::builder::Style;
use std::collections::HashMap;
use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::Format;
use swash::FontRef;

/// Noto Sans Mono Medium (SIL Open Font License 1.1, `fonts/OFL.txt`): Latin with its extensions A
/// and B, Greek, Cyrillic and the currency signs, so a name or a price never prints as a box.
const FONT_BYTES: &[u8] = include_bytes!("../../../fonts/NotoSansMono-Medium.ttf");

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

fn font() -> crate::Result<FontRef<'static>> {
    FontRef::from_index(FONT_BYTES, 0).ok_or_else(|| {
        crate::PeripheralError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "the bundled font cannot be read",
        ))
    })
}

/// Whether the font has a glyph of its own for `c`.
#[cfg(test)]
pub(in crate::escpos) fn covers(c: char) -> bool {
    font().is_ok_and(|f| f.charmap().map(c) != 0)
}

/// Draws characters, each rasterised once per job.
pub(super) struct Painter {
    font: FontRef<'static>,
    context: ScaleContext,
    glyphs: HashMap<char, Glyph>,
}

impl Painter {
    pub(super) fn load() -> crate::Result<Self> {
        Ok(Self {
            font: font()?,
            context: ScaleContext::new(),
            glyphs: HashMap::new(),
        })
    }

    /// `c` in the cell whose top left corner is `(x, top)`, scaled by the style's double width and
    /// height. Bold inks each dot once more to its right, as the printer's emphasised mode does.
    pub(super) fn draw(&mut self, strip: &mut Strip, c: char, style: Style, x: usize, top: usize) {
        let sx = if style.double_w { 2 } else { 1 };
        let sy = if style.double_h { 2 } else { 1 };
        let ink = if style.bold { 2 * sx } else { sx };
        let (font, context) = (self.font, &mut self.context);
        let glyph = *self
            .glyphs
            .entry(c)
            .or_insert_with(|| rasterize(font, context, c));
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

fn rasterize(font: FontRef, context: &mut ScaleContext, c: char) -> Glyph {
    let mut glyph = [0u16; GLYPH_ROWS];
    for (x, y) in inked_dots(font, context, c) {
        if (0..GLYPH_COLUMNS as i32).contains(&x) && (0..GLYPH_ROWS as i32).contains(&y) {
            glyph[y as usize] |= 1 << (GLYPH_COLUMNS as i32 - 1 - x);
        }
    }
    glyph
}

/// The dots `c` inks, in its box's coordinates. The outline is hinted first: drawn unhinted at this
/// size, a stroke falls between dots and prints one dot thick in one letter and two in the next.
fn inked_dots(font: FontRef, context: &mut ScaleContext, c: char) -> Vec<(i32, i32)> {
    if c.is_whitespace() || c.is_control() {
        return Vec::new();
    }
    let mut scaler = context.builder(font).size(PIXELS_PER_EM).hint(true).build();
    let Some(image) = Render::new(&[Source::Outline])
        .format(Format::Alpha)
        .render(&mut scaler, font.charmap().map(c))
    else {
        return Vec::new();
    };
    let p = image.placement;
    let width = (p.width as usize).max(1);
    image
        .data
        .iter()
        .enumerate()
        .filter(|(_, ink)| **ink >= INK)
        .map(|(i, _)| {
            let x = COLUMNS_BESIDE_CELL as i32 + p.left + (i % width) as i32;
            (x, BASELINE - p.top + (i / width) as i32)
        })
        .collect()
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
        let mut context = ScaleContext::new();
        // Two letters in one code point (ǅ, ǈ, ǋ, ǲ and Ƣ): the font draws them two cells wide, and
        // a monospace line has one cell for each. Nobody types them; «dz» is typed as two letters.
        let two_letters =
            |c: &char| matches!(*c as u32, 0x1c4..=0x1cc | 0x1f1..=0x1f3 | 0x1a2 | 0x1a3);
        for c in latin().filter(|c| !two_letters(c)).chain(REQUIRED.chars()) {
            for (x, y) in inked_dots(font, &mut context, c) {
                assert!(
                    (0..GLYPH_COLUMNS as i32).contains(&x) && (0..GLYPH_ROWS as i32).contains(&y),
                    "{c} loses the dot at ({x}, {y})"
                );
            }
        }
    }

    #[test]
    fn every_printable_character_inks_something_and_a_space_nothing() {
        for c in REQUIRED.chars() {
            assert!(glyph(c).iter().any(|row| *row != 0), "{c} prints blank");
        }
        assert!(glyph(' ').iter().all(|row| *row == 0));
    }

    fn glyph(c: char) -> Glyph {
        let font = font().expect("the bundled font reads");
        rasterize(font, &mut ScaleContext::new(), c)
    }

    fn inked(glyph: &Glyph, x: usize, y: usize) -> bool {
        glyph[y] & (1 << (GLYPH_COLUMNS - 1 - x)) != 0
    }

    /// The widths of the runs of ink met going through `dots` in order.
    fn runs(dots: impl Iterator<Item = bool>) -> Vec<usize> {
        let (mut widths, mut run) = (Vec::new(), 0);
        for on in dots.chain([false]) {
            if on {
                run += 1;
            } else if run > 0 {
                widths.push(run);
                run = 0;
            }
        }
        widths
    }

    #[test]
    fn every_stroke_is_two_or_three_dots_thick() {
        // A one-dot stroke prints faint and broken on a thermal head; two or three dots print solid,
        // and a fourth starts to fill the letter in.
        let cap_stems = ROWS_ABOVE_CELL + 8;
        let lowercase_stems = ROWS_ABOVE_CELL + 14;
        let middle = COLUMNS_BESIDE_CELL + CELL_WIDTH_DOTS / 2;
        let mut strokes: Vec<(char, &str, Vec<usize>)> = Vec::new();
        for (letters, row) in [("EFHILTU", cap_stems), ("hilmnu", lowercase_stems)] {
            for c in letters.chars() {
                let g = glyph(c);
                let across = runs((0..GLYPH_COLUMNS).map(|x| inked(&g, x, row)));
                strokes.push((c, "stem", across));
            }
        }
        for c in "EFH-=".chars() {
            let g = glyph(c);
            strokes.push((
                c,
                "bar",
                runs((0..GLYPH_ROWS).map(|y| inked(&g, middle, y))),
            ));
        }
        let thin_or_thick: Vec<_> = strokes
            .iter()
            .filter(|(_, _, widths)| {
                widths.is_empty() || widths.iter().any(|w| !(2..=3).contains(w))
            })
            .collect();
        assert!(
            thin_or_thick.is_empty(),
            "strokes off two or three dots: {thin_or_thick:?}"
        );
    }
}

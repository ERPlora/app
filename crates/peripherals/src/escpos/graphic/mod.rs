//! The paper drawn as a 1-bit image of the roll's width and sent in bands the printer can hold:
//! every character prints, whatever character table the printer has.

mod bands;
mod font;
mod qr;

use super::builder::{Align, Op, Style};
use super::native;
use super::profile::PrintProfile;

#[cfg(test)]
pub(super) use bands::BAND_DOTS;

/// The cell of the printer's font A, which the image keeps so the layout is the same in both
/// modes: 12 dots wide and 24 high.
pub(super) const CELL_WIDTH_DOTS: usize = 12;
pub(super) const CELL_HEIGHT_DOTS: usize = 24;

/// The space between two lines, as the printer's own line spacing leaves it. It goes over each
/// line, where a capital with a ring or a stacked accent can rise into it.
const LINE_GAP_DOTS: usize = 6;

/// Half a line under a picture, so the line after it does not stick to it.
const PICTURE_GAP_DOTS: usize = 12;

/// Rows of `width` dots, one bit per dot, the leftmost dot in the high bit of each row's first byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Strip {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) bits: Vec<u8>,
}

impl Strip {
    pub(super) fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            bits: vec![0; width.div_ceil(8) * height],
        }
    }

    pub(super) fn row_bytes(&self) -> usize {
        self.width.div_ceil(8)
    }

    pub(super) fn get(&self, x: usize, y: usize) -> bool {
        x < self.width
            && y < self.height
            && self.bits[y * self.row_bytes() + x / 8] & (0x80 >> (x % 8)) != 0
    }

    /// Inks a rectangle; what falls outside the strip is clipped.
    pub(super) fn fill(&mut self, x: usize, y: usize, w: usize, h: usize) {
        let row_bytes = self.row_bytes();
        for yy in y..(y + h).min(self.height) {
            for xx in x..(x + w).min(self.width) {
                self.bits[yy * row_bytes + xx / 8] |= 0x80 >> (xx % 8);
            }
        }
    }
}

/// Where the image goes: rows drawn here, one strip after another, and commands the printer runs
/// itself between them.
pub(super) trait Dots {
    fn rows(&mut self, strip: &Strip);
    fn native(&mut self, bytes: &[u8]);
}

/// The whole image in one strip, to look at it: a job goes through [`bands::BandWriter`].
impl Dots for Strip {
    fn rows(&mut self, strip: &Strip) {
        self.bits.extend_from_slice(&strip.bits);
        self.height += strip.height;
    }

    fn native(&mut self, _bytes: &[u8]) {}
}

/// The bytes of the paper as an image, with the profile's command.
pub(super) fn print(ops: &[Op], profile: &PrintProfile) -> crate::Result<Vec<u8>> {
    let mut out = bands::BandWriter::new(profile.graphic_command, profile.paper_width.dots());
    draw(ops, profile, &mut out)?;
    Ok(out.finish())
}

/// Lays the paper out line by line, the way the printer would lay its own text: each line takes
/// the alignment it starts with, and a line wider than the roll folds onto the next.
pub(super) fn draw(ops: &[Op], profile: &PrintProfile, out: &mut impl Dots) -> crate::Result<()> {
    let width = profile.paper_width.dots();
    let mut painter = font::Painter::load()?;
    let (mut style, mut line) = (Style::default(), Vec::new());
    for op in ops {
        match op {
            Op::Style(next) => style = *next,
            Op::Text(txt) => {
                for c in txt.chars() {
                    if c == '\n' {
                        print_line(&mut painter, &std::mem::take(&mut line), width, out);
                    } else {
                        line.push((c, style));
                    }
                }
            }
            Op::Barcode(code) => {
                flush(&mut painter, &mut line, width, out);
                // The printer draws a barcode crisper than a copy of it would be, and every
                // ESC/POS printer has `GS k`: it goes between two bands, at its alignment.
                let mut bytes = vec![0x1b, 0x61, native::align_byte(style.align)];
                bytes.extend(native::barcode_bytes(code));
                bytes.extend_from_slice(&[0x1b, 0x61, 0]);
                out.native(&bytes);
            }
            Op::Qr { data, module_dots } => {
                flush(&mut painter, &mut line, width, out);
                out.rows(&qr::strip(data, *module_dots, style.align, width)?);
            }
            Op::Logo(logo) => {
                flush(&mut painter, &mut line, width, out);
                out.rows(&centred(logo, width));
            }
            Op::Cut => {
                flush(&mut painter, &mut line, width, out);
                out.native(&native::cut_bytes(profile.auto_cut));
            }
        }
    }
    flush(&mut painter, &mut line, width, out);
    Ok(())
}

/// A line not ended by a line feed still prints before what follows it.
fn flush(
    painter: &mut font::Painter,
    line: &mut Vec<(char, Style)>,
    width: usize,
    out: &mut impl Dots,
) {
    if !line.is_empty() {
        print_line(painter, &std::mem::take(line), width, out);
    }
}

fn print_line(
    painter: &mut font::Painter,
    line: &[(char, Style)],
    width: usize,
    out: &mut impl Dots,
) {
    if line.is_empty() {
        out.rows(&Strip::new(width, CELL_HEIGHT_DOTS + LINE_GAP_DOTS));
        return;
    }
    let mut start = 0;
    while start < line.len() {
        let mut end = start;
        let mut used = 0;
        while end < line.len() && (end == start || used + cell_size(line[end].1).0 <= width) {
            used += cell_size(line[end].1).0;
            end += 1;
        }
        out.rows(&draw_row(painter, &line[start..end], used, width));
        start = end;
    }
}

fn draw_row(
    painter: &mut font::Painter,
    cells: &[(char, Style)],
    used: usize,
    width: usize,
) -> Strip {
    let height = cells
        .iter()
        .map(|(_, s)| cell_size(*s).1)
        .max()
        .unwrap_or(CELL_HEIGHT_DOTS);
    let mut strip = Strip::new(width, height + LINE_GAP_DOTS);
    let mut x = offset(cells[0].1.align, width, used);
    for (c, style) in cells {
        let (w, h) = cell_size(*style);
        // Mixed sizes sit on one baseline, as the printer sets them.
        painter.draw(&mut strip, *c, *style, x, LINE_GAP_DOTS + height - h);
        x += w;
    }
    strip
}

fn cell_size(style: Style) -> (usize, usize) {
    let scale = |on: bool| if on { 2 } else { 1 };
    (
        CELL_WIDTH_DOTS * scale(style.double_w),
        CELL_HEIGHT_DOTS * scale(style.double_h),
    )
}

/// A picture across the roll, centred, with a gap under it before what follows.
fn centred(picture: &Strip, width: usize) -> Strip {
    let left = offset(Align::Center, width, picture.width);
    let mut strip = Strip::new(width, picture.height + PICTURE_GAP_DOTS);
    for y in 0..picture.height {
        for x in (0..picture.width).filter(|x| picture.get(*x, y)) {
            strip.fill(left + x, y, 1, 1);
        }
    }
    strip
}

/// Where something `used` dots wide starts on a roll `width` dots wide.
fn offset(align: Align, width: usize, used: usize) -> usize {
    let free = width.saturating_sub(used);
    match align {
        Align::Left => 0,
        Align::Center => free / 2,
        Align::Right => free,
    }
}

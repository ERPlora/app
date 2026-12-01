//! Which sink draws a paper: the one without a profile, the printer's text, or an image.

use super::builder::EscposBuilder;
use super::profile::PrintMode;
use super::{graphic, native};

/// How a paper was drawn, so a test (or a log) can tell which path a job took.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaperPath {
    /// No profile: the paper every printer already prints.
    Legacy,
    /// The printer's font and character table.
    Text,
    /// An image, because the profile asks for one.
    Graphic,
    /// An image, because the profile asks for text and its table lacks a character of this job.
    GraphicFallback,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printed {
    pub bytes: Vec<u8>,
    pub path: PaperPath,
}

pub(super) fn print(b: EscposBuilder) -> crate::Result<Printed> {
    let Some(profile) = b.profile().copied() else {
        return Ok(Printed {
            bytes: b.finish(),
            path: PaperPath::Legacy,
        });
    };
    let ops = b.into_ops();
    if profile.print_mode == PrintMode::Graphic {
        let bytes = graphic::print(&ops, &profile)?;
        return Ok(Printed {
            bytes,
            path: PaperPath::Graphic,
        });
    }
    match native::text_bytes(&ops, &profile) {
        Ok(bytes) => Ok(Printed {
            bytes,
            path: PaperPath::Text,
        }),
        Err(missing) => {
            tracing::info!(
                character = %missing,
                encoding = ?profile.encoding,
                "the printer's table lacks a character of this job; printing it as an image"
            );
            let bytes = graphic::print(&ops, &profile)?;
            Ok(Printed {
                bytes,
                path: PaperPath::GraphicFallback,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::escpos::{Align, Encoding, GraphicCommand, PaperWidth, PrintProfile};

    fn paper(print_mode: PrintMode, text: &str) -> EscposBuilder {
        let mut b = EscposBuilder::for_paper(Some(PrintProfile {
            paper_width: PaperWidth::Mm58,
            print_mode,
            graphic_command: GraphicCommand::Raster,
            encoding: Encoding::Cp858,
            code_table: None,
            auto_cut: true,
        }));
        b.set(Align::Left, false, false, false).text(text).cut();
        b
    }

    #[test]
    fn each_paper_says_how_it_was_drawn() {
        let mut legacy = EscposBuilder::new();
        legacy.text("Hola\n");
        assert_eq!(print(legacy).unwrap().path, PaperPath::Legacy);
        assert_eq!(
            print(paper(PrintMode::Text, "Hola\n")).unwrap().path,
            PaperPath::Text
        );
        assert_eq!(
            print(paper(PrintMode::Graphic, "Hola\n")).unwrap().path,
            PaperPath::Graphic
        );
        assert_eq!(
            print(paper(PrintMode::Text, "120 ₹\n")).unwrap().path,
            PaperPath::GraphicFallback
        );
    }

    #[test]
    fn a_text_job_that_falls_back_is_the_same_image_as_the_graphic_one() {
        let fallback = print(paper(PrintMode::Text, "120 ₹\n")).unwrap();
        assert_eq!(fallback.path, PaperPath::GraphicFallback);
        assert_eq!(
            fallback.bytes,
            print(paper(PrintMode::Graphic, "120 ₹\n")).unwrap().bytes,
            "none of the text mode's start reaches the image"
        );
    }
}

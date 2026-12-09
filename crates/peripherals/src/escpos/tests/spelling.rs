//! **The Spanish paper keeps its accents.**
//!
//! A printer whose table lacks a letter is the paper's problem, not the catalogue's: the paper
//! without a profile drops the accent of a capital cp437 lacks («ALBARÁN» prints «ALBARAN»), and a
//! profile in text mode prints the job as an image. So every Spanish label is written as Spanish is
//! spelled, and the paper decides what its printer can do with it.
use super::*;
use crate::escpos::locale::Label;
use strum::IntoEnumIterator;

fn is_vowel(c: char) -> bool {
    "aeiouáéíóúü".contains(c)
}

/// Whether `word` is a Spanish word ending in «-ión» written without its accent.
///
/// Every word of more than one syllable that ends so carries it («impresión», «sesión»,
/// «codificación»). A vowel next to the «io» is the same syllable, which keeps «ion» and «guion»,
/// the one-syllable words the spelling rules leave unaccented, out.
fn drops_the_accent_of_ion(word: &str) -> bool {
    let word = word.to_lowercase();
    word.strip_suffix("ion")
        .is_some_and(|stem| stem.trim_end_matches(is_vowel).chars().any(is_vowel))
}

#[test]
fn the_rule_catches_an_unaccented_ion_and_leaves_alone_what_is_spelled_right() {
    for wrong in ["impresion", "Sesion", "CODIFICACION", "reunion"] {
        assert!(drops_the_accent_of_ion(wrong), "{wrong}");
    }
    for right in ["impresión", "SESIÓN", "sesiones", "ion", "guion", "Normal"] {
        assert!(!drops_the_accent_of_ion(right), "{right}");
    }
}

#[test]
fn no_spanish_label_writes_a_word_ending_in_ion_without_its_accent() {
    let unaccented: Vec<(Label, &str)> = Label::iter()
        .flat_map(|label| {
            Locale::Es
                .label(label)
                .split(|c: char| !c.is_alphabetic())
                .filter(|word| drops_the_accent_of_ion(word))
                .map(move |word| (label, word))
        })
        .collect();
    assert!(
        unaccented.is_empty(),
        "Spanish labels without their accent: {unaccented:?}"
    );
}

/// The encoding probe's title prints before any table is chosen, so it stays plain ASCII: its
/// Spanish is worded to need no accent and no opening «¿», rather than missing them.
#[test]
fn the_encoding_probe_title_is_plain_ascii_and_correct_spanish() {
    let title = Locale::Es.label(Label::EncodingProbeTitle);
    assert!(title.is_ascii(), "{title}");
    assert!(
        !title.contains('?'),
        "a Spanish question opens with «¿», which is not ASCII: {title}"
    );
}

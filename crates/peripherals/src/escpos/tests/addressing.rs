//! **The Spanish paper says «tú», never «usted».**
//!
//! The Hub's screens, notices and papers address the person as «tú» («Pide tu factura»), and the
//! paper's own words must not be the one place that switches to «usted» («Gracias por su
//! compra»). «su» alone is no sign: it is also «its», «her» and «their». What is only ever
//! «usted» is «usted» itself, the thanks of a shop counter («gracias por su…»), a command with
//! its pronoun at the end («Asegúrese») and a command opening a sentence, where its capital tells
//! it from the same verb in the third person («Pulse» against «cuando el cliente pulse»), or
//! after «por favor».
use super::*;
use crate::escpos::locale::Label;
use strum::IntoEnumIterator;

/// The commands a paper could give, in the form that addresses the person as «usted».
const FORMAL_COMMANDS: &[&str] = &[
    "introduzca",
    "pulse",
    "haga",
    "seleccione",
    "escriba",
    "compruebe",
    "revise",
    "vuelva",
    "contacte",
    "espere",
    "consulte",
    "indique",
    "elija",
    "acepte",
    "confirme",
    "añada",
    "rellene",
    "cambie",
    "elimine",
    "abra",
    "guarde",
    "descargue",
    "suba",
    "inicie",
    "cancele",
    "verifique",
    "recuerde",
    "tenga",
    "utilice",
    "siga",
    "copie",
    "pegue",
    "conecte",
    "desconecte",
    "proporcione",
    "ingrese",
    "especifique",
    "corrija",
];

/// Words that are «usted» wherever they stand.
const ALWAYS_FORMAL: &[&str] = &[
    "usted",
    "ustedes",
    "asegúrese",
    "inténtelo",
    "introdúzcalo",
    "introdúzcala",
    "póngase",
    "diríjase",
    "regístrese",
    "contáctenos",
    "escríbanos",
    "llámenos",
    "disculpe",
    "disculpen",
    "perdone",
];

fn opens_with_a_capital(word: &str) -> bool {
    word.chars().next().is_some_and(char::is_uppercase)
}

/// Whether `text` addresses the person as «usted».
fn addresses_as_usted(text: &str) -> bool {
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .collect();
    let lower: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let is =
        |i: usize, options: &[&str]| lower.get(i).is_some_and(|w| options.contains(&w.as_str()));
    (0..words.len()).any(|i| {
        is(i, ALWAYS_FORMAL)
            || (is(i, FORMAL_COMMANDS) && opens_with_a_capital(words[i]))
            || (is(i, &["gracias"]) && is(i + 1, &["por"]) && is(i + 2, &["su", "sus"]))
            || (is(i, &["por"]) && is(i + 1, &["favor"]) && is(i + 2, FORMAL_COMMANDS))
    })
}

#[test]
fn the_rule_catches_usted() {
    for formal in [
        "Gracias por su compra",
        "GRACIAS POR SU VISITA",
        "¿Está usted seguro?",
        "Asegúrese de que hay papel",
        "Pulse el botón para cortar",
        "INTRODUZCA EL PIN",
        "Papel agotado. Cambie el rollo.",
        "Por favor, introduzca el código",
    ] {
        assert!(addresses_as_usted(formal), "{formal}");
    }
}

#[test]
fn the_rule_leaves_tu_the_third_person_and_its_su_alone() {
    for informal in [
        "Gracias por tu compra",
        "Pide tu factura en este enlace",
        "Cuenta - no es una factura. El tique fiscal se entrega al cobrar.",
        "La comanda sale cuando el cliente pulse «Pedir»",
        "Cada mesa tiene su QR",
        "CIERRE DE CAJA (Z)",
        "Pulsera de evento",
    ] {
        assert!(!addresses_as_usted(informal), "{informal}");
    }
}

#[test]
fn no_spanish_label_addresses_the_reader_as_usted() {
    let formal: Vec<(Label, &str)> = Label::iter()
        .map(|label| (label, Locale::Es.label(label)))
        .filter(|(_, text)| addresses_as_usted(text))
        .collect();
    assert!(
        formal.is_empty(),
        "Spanish labels that say «usted»: {formal:?}"
    );
}

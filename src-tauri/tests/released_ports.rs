//! A test that stands in for a printer or a server that is not there must not do it with a
//! loopback port it bound and let go of. The system hands a released port to the next socket that
//! asks, and with hundreds of tests running at once that is often another test, which then answers
//! in its place: the printer that "never appears" appears, and the one that "starts listening"
//! finds its port taken.
//!
//! What cannot be stepped on: the port nobody listens on (`NOBODY_LISTENS`, below the range of
//! ports the system hands out) for a device that is never there, and the switched-off printer
//! (`SwitchedOffPrinter`), which keeps its socket bound until it starts listening on it.

use std::path::{Path, PathBuf};

/// The ways a test asks the system for a loopback port of its own, once spaces are taken out.
const EPHEMERAL_BINDS: [&str; 3] =
    ["bind(\"127.0.0.1:0\")", "bind((\"127.0.0.1\",0))", "bind(\"localhost:0\")"];

/// This file names those binds in its own examples.
const THIS_FILE: &str = "released_ports.rs";

fn repo_root() -> PathBuf {
    // `src-tauri` → up one.
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .expect("cannot resolve the repository root")
}

fn rust_sources(dir: &Path, into: &mut Vec<(PathBuf, String)>) {
    let entries =
        std::fs::read_dir(dir).unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
    for entry in entries {
        let path = entry.expect("cannot read source entry").path();
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        if path.is_dir() && !matches!(name, "target" | "gen" | "node_modules") {
            rust_sources(&path, into);
        } else if path.extension().is_some_and(|ext| ext == "rs") && name != THIS_FILE {
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            into.push((path, source));
        }
    }
}

/// The code with its spaces taken out, except one between two words, and the line each byte is on.
struct Compact {
    text: String,
    line_at: Vec<usize>,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `source` without its comment lines (doc comments included), compacted. A comment that
/// describes the trick is not the trick.
fn compact(source: &str) -> Compact {
    let mut compact = Compact { text: String::new(), line_at: Vec::new() };
    for (line, code) in source.lines().enumerate() {
        if code.trim_start().starts_with("//") {
            continue;
        }
        let mut spaced = true;
        for c in code.chars() {
            if c.is_whitespace() {
                spaced = true;
                continue;
            }
            if spaced && is_word(c) && compact.text.chars().last().is_some_and(is_word) {
                compact.text.push(' ');
                compact.line_at.push(line + 1);
            }
            spaced = false;
            compact.text.push(c);
            compact.line_at.extend(std::iter::repeat_n(line + 1, c.len_utf8()));
        }
        // The end of a line separates two words as a space does.
        if compact.text.chars().last().is_some_and(is_word) {
            compact.text.push(' ');
            compact.line_at.push(line + 1);
        }
    }
    compact
}

/// The lines of `source` where a test keeps the address of a loopback socket it already let go of.
fn released_ports(source: &str) -> Vec<usize> {
    let compact = compact(source);
    let mut lines: Vec<usize> = EPHEMERAL_BINDS
        .iter()
        .flat_map(|bind| compact.text.match_indices(bind))
        .filter(|(at, bind)| lets_go_of_it(&compact.text, *at, bind.len()))
        .map(|(at, _)| compact.line_at[at])
        .collect();
    lines.sort_unstable();
    lines
}

fn lets_go_of_it(text: &str, at: usize, bind_len: usize) -> bool {
    let after = &text[at + bind_len..];
    if only_its_address_is_kept(after) {
        return true;
    }
    let (Some(name), Some(end)) = (bound_name(&text[..at]), after.find(';')) else {
        return false;
    };
    let rest = &after[end + 1..];
    the_block_hands_out_only_its_address(rest, name) || dropped_further_down(rest, name)
}

/// `bind(…).unwrap().local_addr()`: the socket is a temporary, gone at the end of the statement.
fn only_its_address_is_kept(after: &str) -> bool {
    let after = after.strip_prefix(".await").unwrap_or(after);
    unwrapped(after).is_some_and(|rest| rest.starts_with(".local_addr()"))
}

fn unwrapped(after: &str) -> Option<&str> {
    if let Some(rest) = after.strip_prefix(".unwrap()").or_else(|| after.strip_prefix('?')) {
        return Some(rest);
    }
    after.strip_prefix(".expect(\"")?.split_once("\")").map(|(_, rest)| rest)
}

/// The name of the `let` the bind's statement opens, if it opens one.
fn bound_name(before: &str) -> Option<&str> {
    let start = before.rfind([';', '{', '}']).map_or(0, |at| at + 1);
    let statement = before[start..].strip_prefix("let ")?;
    let statement = statement.strip_prefix("mut ").unwrap_or(statement);
    let end = statement.find(|c: char| !is_word(c))?;
    Some(&statement[..end])
}

/// `{ let s = bind(…)…; s.local_addr()… }`: the block's value is the address, and the socket goes
/// when the block ends.
fn the_block_hands_out_only_its_address(rest: &str, name: &str) -> bool {
    let tail = rest.strip_prefix(name).is_some_and(|rest| rest.starts_with(".local_addr()"));
    match (rest.find('}'), rest.find(';')) {
        (Some(block_end), Some(statement_end)) => tail && block_end < statement_end,
        (Some(_), None) => tail,
        _ => false,
    }
}

/// `let s = bind(…)…;` and, further down the same function, `drop(s)`.
fn dropped_further_down(rest: &str, name: &str) -> bool {
    let function = rest.find("fn ").map_or(rest, |next| &rest[..next]);
    function.contains(&format!("drop({name})"))
}

#[test]
fn no_test_stands_in_for_a_device_that_is_not_there_with_a_port_it_let_go_of() {
    let root = repo_root();
    let mut sources = Vec::new();
    for dir in ["crates", "src-tauri/src", "src-tauri/tests"] {
        rust_sources(&root.join(dir), &mut sources);
    }
    let read = sources.len();
    assert!(read > 50, "read only {read} Rust files: the check would pass vacuously");

    let offenders: Vec<String> = sources
        .iter()
        .flat_map(|(path, source)| {
            let path = path.strip_prefix(&root).unwrap_or(path).display().to_string();
            released_ports(source).into_iter().map(move |line| format!("{path}:{line}"))
        })
        .collect();

    assert!(
        offenders.is_empty(),
        "these tests keep the port of a loopback socket they already let go of; while they use \
         it, a test running alongside can be handed that port and answer in its place. A device \
         that is never there goes at NOBODY_LISTENS; one that comes on later keeps its socket \
         bound until then (SwitchedOffPrinter):\n{}",
        offenders.join("\n")
    );
}

#[test]
fn every_way_of_letting_go_of_the_socket_is_caught() {
    let temporary = r#"async fn closed_port() -> SocketAddr {
        TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap()
    }"#;
    let over_lines = r#"fn free_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0")
            .expect("bind")
            .local_addr()
            .expect("addr")
            .port()
    }"#;
    let block = r#"let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        l.local_addr().expect("addr").port()
    }; // dropped: nothing listens there any more"#;
    let dropped = r#"let open = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (open_at, closed_at) = (open.local_addr().unwrap(), closed.local_addr().unwrap());
        drop(closed);"#;
    let tuple = r#"let port = TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();"#;

    assert_eq!(released_ports(temporary), [2], "a temporary socket");
    assert_eq!(released_ports(over_lines), [2], "a chain over several lines");
    assert_eq!(released_ports(block), [2], "a block that hands out the port");
    assert_eq!(released_ports(dropped), [2], "a socket dropped by hand");
    assert_eq!(released_ports(tuple), [1], "an address given as a tuple");
}

#[test]
fn a_socket_the_test_keeps_is_not_taken_for_one_it_let_go_of() {
    let kept = r#"let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        serve(listener);"#;
    let read_while_in_use = r#"let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().expect("bound");
        serve(listener);
    }"#;
    let shadowed = r#"let silent = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let silent = vec![silent.local_addr().unwrap()];"#;
    let reserved = r#"let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = socket.local_addr().unwrap();"#;
    let described = r#"/// Never `TcpListener::bind("127.0.0.1:0").unwrap().local_addr()`.
    fn helper() {}"#;
    let dropped_elsewhere = r#"fn a() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        serve(l);
    }
    fn b() {
        let l = other();
        drop(l);
    }"#;

    for (case, source) in [
        ("a listener kept for the whole test", kept),
        ("its address read while the socket stays in use", read_while_in_use),
        ("a socket shadowed by its own address, still alive", shadowed),
        ("a reserved socket that keeps its port", reserved),
        ("a comment describing the trick", described),
        ("a drop in another function", dropped_elsewhere),
    ] {
        assert_eq!(released_ports(source), Vec::<usize>::new(), "{case}");
    }
}

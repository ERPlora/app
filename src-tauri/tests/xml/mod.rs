//! Reading an Android manifest the way the platform does: what is inside a comment is not there.

/// Everything outside XML comments.
///
/// Load-bearing, not tidiness: commenting a tag out is the easiest way to "temporarily" drop a
/// permission, and it is exactly the edit nobody remembers to undo.
pub fn without_comments(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find("-->") else { return out };
        rest = &rest[start + end + "-->".len()..];
    }
    out.push_str(rest);
    out
}

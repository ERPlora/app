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

/// The body of the `tag` element named `name`, its opening tag included, up to its closing tag.
pub fn element<'a>(manifest: &'a str, tag: &str, name: &str) -> Option<&'a str> {
    let named = format!("android:name=\"{name}\"");
    let close = format!("</{tag}>");
    manifest
        .split(&format!("<{tag}"))
        .skip(1)
        .filter(|body| body.starts_with(char::is_whitespace))
        .map(|body| body.split(close.as_str()).next().unwrap_or(body))
        .find(|body| opening_tag(body).contains(&named))
}

pub fn opening_tag(body: &str) -> &str {
    body.split('>').next().unwrap_or(body)
}

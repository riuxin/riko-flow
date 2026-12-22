pub fn rewrite(text: &str, command: &str) -> Option<String> {
    let c = command.to_lowercase();
    if text.trim().is_empty() {
        return None;
    }
    Some(if c.contains("uppercase") || c.contains("upper case") {
        text.to_uppercase()
    } else if c.contains("lowercase") || c.contains("lower case") {
        text.to_lowercase()
    } else if c.contains("bullet") {
        text.split(['.', '\n', ';'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("- {s}"))
            .collect::<Vec<_>>()
            .join("\n")
    } else if c.contains("code comment") {
        text.lines()
            .map(|l| format!("// {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    } else if c.contains("shorter") || c.contains("concise") {
        super::edit::clean(text, &[])
            .replace("in order to", "to")
            .replace("due to the fact that", "because")
            .replace("at this point in time", "now")
            .replace("very ", "")
            .replace("really ", "")
    } else {
        return None;
    })
}
#[test]
fn commands() {
    assert_eq!(
        rewrite("one. two.", "Bullet points.").unwrap(),
        "- one\n- two"
    );
    assert_eq!(rewrite("really good", "Make this shorter").unwrap(), "good");
}

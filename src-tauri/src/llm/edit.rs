use regex::{NoExpand, Regex, RegexBuilder};
pub fn clean(raw: &str, aliases: &[(String, String)]) -> String {
    let mut text = raw.to_owned();
    for (from, to) in aliases {
        if from.trim().is_empty() {
            continue;
        }
        let left = if from.starts_with(char::is_alphanumeric) {
            r"\b"
        } else {
            ""
        };
        let right = if from.ends_with(char::is_alphanumeric) {
            r"\b"
        } else {
            ""
        };
        if let Ok(re) = RegexBuilder::new(&format!(r"{left}{}{right}", regex::escape(from)))
            .case_insensitive(true)
            .build()
        {
            text = re.replace_all(&text, NoExpand(to)).into_owned()
        }
    }
    let fillers = Regex::new(r"(?i)\b(?:um+|uh+|erm+)\b[, ]*").unwrap();
    let fixes=Regex::new(r"(?i)\b\d{1,2}(?::\d\d)?(?:\s?[ap]\.?m\.?)?[,.… ]+actually[, ]+(?:make it )?(\d{1,2}(?::\d\d)?(?:\s?[ap]\.?m)?)").unwrap();
    let t = fillers.replace_all(&text, "");
    fixes.replace_all(&t, "$1").trim().to_string()
}
#[test]
fn correction() {
    assert_eq!(
        clean(
            "Um, wipe code at 5... actually 6pm.",
            &[("wipe code".into(), "vibe code".into())]
        ),
        "vibe code at 6pm."
    );
}
#[test]
fn question() {
    assert_eq!(
        clean("Can you explain recursion?", &[]),
        "Can you explain recursion?"
    );
}

// Keep word choice intact. Leave code, raw text and non-English styles alone.
pub fn polish(text: &str) -> String {
    use std::sync::LazyLock;
    static SPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]+([,!?;])").unwrap());
    static FIRST: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)(^|[.!?]\s+)([a-z])([a-z]*)(\s|$)").unwrap());
    static PRONOUN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\bi(?:['’]?(?:m|ve|ll)|['’]d)?\b").unwrap());
    let text = SPACE.replace_all(text, "$1");
    let text = PRONOUN.replace_all(&text, |c: &regex::Captures| match &c[0] {
        "i" => "I",
        "im" | "i'm" | "i’m" => "I'm",
        "ive" | "i've" | "i’ve" => "I've",
        "ill" => "ill",
        "i'll" | "i’ll" => "I'll",
        _ => "I'd",
    });
    FIRST
        .replace_all(&text, |c: &regex::Captures| {
            format!("{}{}{}{}", &c[1], c[2].to_uppercase(), &c[3], &c[4])
        })
        .into_owned()
}
#[test]
fn preserve_meaning() {
    assert_eq!(
        polish(&clean("do you know if i'm ill ? i think so.", &[])),
        "Do you know if I'm ill? I think so."
    );
    assert_eq!(
        clean("Use sea sharp.", &[("sea sharp.".into(), "C#.".into())]),
        "Use C#."
    );
    assert_eq!(polish("iPhone and iPad"), "iPhone and iPad");
}

use regex::{NoExpand, Regex, RegexBuilder};
pub fn clean(raw: &str, aliases: &[(String, String)]) -> String {
    let mut text = raw.to_owned();
    for (from, to) in aliases {
        if from.trim().is_empty() {
            continue;
        }
        if let Ok(re) = RegexBuilder::new(&format!(r"\b{}\b", regex::escape(from)))
            .case_insensitive(true)
            .build()
        {
            text = re.replace_all(&text, NoExpand(to)).into_owned()
        }
    }
    let fillers = Regex::new(r"(?i)\b(?:um+|uh+|erm+|you know)\b[, ]*").unwrap();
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

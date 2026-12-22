use std::{os::windows::process::CommandExt, path::Path, process::Command};
pub fn symbols(root: &Path) -> Vec<String> {
    let Ok(out) = Command::new("git")
        .current_dir(root)
        .creation_flags(0x08000000)
        .args(["ls-files", "-m", "-o", "--exclude-standard", "-z"])
        .output()
    else {
        return vec![];
    };
    let mut terms = Vec::new();
    let re=regex::Regex::new(r"(?m)^(?:pub |export |async |default )*(?:fn|def|function|const|struct|class|type|interface)\s+([a-zA-Z_][\w]*)").unwrap();
    for name in String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|s| !s.is_empty())
        .take(64)
    {
        let p = root.join(name);
        if !matches!(
            p.extension().and_then(|x| x.to_str()),
            Some("rs" | "ts" | "tsx" | "js" | "py" | "go" | "jsx")
        ) || p.is_symlink()
            || p.metadata().map_or(true, |m| m.len() > 256000)
        {
            continue;
        }
        terms.push(name.to_owned());
        if let Ok(src) = std::fs::read_to_string(p) {
            for cap in re.captures_iter(&src).take(12) {
                terms.push(cap[1].to_string())
            }
        }
    }
    terms.truncate(100);
    terms
}
pub fn resolve(text: &str, terms: &[String]) -> String {
    let mut result = text.to_owned();
    for term in terms {
        if term.len() < 5 {
            continue;
        }
        let mut spoken = String::new();
        for ch in term.chars() {
            if ch.is_uppercase() && !spoken.is_empty() {
                spoken.push(' ')
            }
            spoken.push(if ch == '_' { ' ' } else { ch });
        }
        let pat = format!(r"(?i)\b{}\b", regex::escape(&spoken));
        if let Ok(re) = regex::Regex::new(&pat) {
            result = re.replace_all(&result, regex::NoExpand(term)).into_owned()
        }
    }
    result
}
#[test]
fn casing() {
    assert_eq!(
        resolve("fix verify session", &["verifySession".into()]),
        "fix verifySession"
    );
}

use std::{
    io::{BufRead, BufReader, Read, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
};
pub struct Worker(Child, BufReader<ChildStdout>, pub bool, String);
impl Worker {
    pub fn open(root: &Path) -> std::io::Result<Self> {
        Self::configured(root, None, "en", false)
    }
    pub fn configured(
        root: &Path,
        model: Option<&Path>,
        lang: &str,
        translate: bool,
    ) -> std::io::Result<Self> {
        if std::env::var_os("RIKO_CPU").is_none() {
            if let Ok(mut gpu) = Self::spawn(&root.join("vulkan"), model, lang, translate) {
                if gpu.decode(&[0; 20000]).is_ok() {
                    return Ok(gpu);
                }
            }
        }
        Self::spawn(root, model, lang, translate)
    }
    fn spawn(
        root: &Path,
        model: Option<&Path>,
        lang: &str,
        translate: bool,
    ) -> std::io::Result<Self> {
        let mut child = Command::new(root.join("riko-worker.exe"))
            .current_dir(root)
            .env("RIKO_MODEL", model.unwrap_or(Path::new("")))
            .env("RIKO_LANG", lang)
            .env("RIKO_TRANSLATE", if translate { "1" } else { "0" })
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let out = BufReader::new(child.stdout.take().unwrap());
        let mut this = Self(child, out, root.ends_with("vulkan"), String::new());
        if this.line()? != "ready" {
            return Err(std::io::Error::other("Whisper failed to start"));
        }
        Ok(this)
    }
    fn line(&mut self) -> std::io::Result<String> {
        let mut s = String::new();
        if (&mut self.1).take(1 << 20).read_line(&mut s)? == 0 {
            return Err(std::io::Error::other("Whisper worker stopped"));
        }
        Ok(s.trim().to_string())
    }

    pub fn set_vocabulary(&mut self, terms: impl Iterator<Item = String>) {
        self.3 = hint(terms);
    }
    pub fn decode(&mut self, pcm: &[i16]) -> std::io::Result<String> {
        let mut b = Vec::with_capacity(pcm.len() * 4 + 4);
        if !self.3.is_empty() {
            b.extend((-(self.3.len() as i32)).to_le_bytes());
            b.extend_from_slice(self.3.as_bytes());
        }
        b.extend((pcm.len() as u32).to_le_bytes());
        for v in pcm {
            b.extend((*v as f32 / 32768.).to_le_bytes());
        }
        self.0.stdin.as_mut().unwrap().write_all(&b)?;
        let text = self.line()?;
        if text.len() > 20
            && text
                .split_whitespace()
                .collect::<Vec<_>>()
                .windows(6)
                .any(|w| w[..2] == w[2..4] && w[..2] == w[4..])
        {
            return Err(std::io::Error::other("Repeated speech detected"));
        }
        Ok(text)
    }
}

fn hint(terms: impl Iterator<Item = String>) -> String {
    let mut seen = std::collections::HashSet::new();
    let mut result = String::new();
    for term in terms {
        let word = term.trim();
        if word.is_empty()
            || word.len() > 80
            || word.chars().any(char::is_control)
            || result.len() + word.len() + 2 > 320
            || !seen.insert(word.to_lowercase())
        {
            continue;
        }
        if !result.is_empty() {
            result.push_str(", ");
        }
        result.push_str(word);
    }
    if !result.is_empty() {
        result.push('.');
    }
    result
}
#[test]
fn personal_hints() {
    assert_eq!(
        hint(
            ["  Mars ", "mars", "bad\0term", ""]
                .into_iter()
                .map(String::from)
        ),
        "Mars."
    );
    assert!(hint((0..100).map(|i| format!("\u{e9}toile {i}"))).len() <= 320);
    assert!(hint(std::iter::empty()).is_empty());
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[test]
fn warm_decode() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
    let pcm: Vec<_> = include_bytes!("../../voice.wav")[46..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    let mut w = Worker::open(&root).unwrap();
    for n in [20000, pcm.len()] {
        let t = std::time::Instant::now();
        let text = w.decode(&pcm[..n]).unwrap();
        println!("{text} {:?}", t.elapsed());
        assert_eq!(text.matches("meet").count(), 1);
    }
}

#[test]
fn hundred_words() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
    let mut w = Worker::open(&root).unwrap();
    let mut vad = crate::audio::vad::Vad::open(&root).unwrap();
    let pcm: Vec<_> = include_bytes!("../../hundred.wav")[46..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    fn tokens(s: &str) -> Vec<String> {
        s.split_whitespace()
            .map(|s| {
                s.trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase()
            })
            .collect()
    }
    let reference = tokens(include_str!("../../hundred.txt"));
    assert_eq!(reference.len(), 100);

    for pass in 0..6 {
        let pcm = if pass < 3 {
            &pcm[..]
        } else {
            &pcm[..=pcm.iter().rposition(|s| s.unsigned_abs() > 120).unwrap()]
        };
        let mut offset = 0;
        let mut prefix = String::new();
        for end in (320..pcm.len()).step_by(320) {
            if crate::live::boundary(&pcm[offset..end]) {
                prefix.push_str(&crate::live::phrase(&mut vad, &mut w, &pcm[offset..end]).unwrap());
                prefix.push(' ');
                offset = end;
            }
        }
        let start = std::time::Instant::now();
        let trim = pcm.len() - offset;
        prefix.push_str(&crate::live::phrase(&mut vad, &mut w, &pcm[offset..]).unwrap());
        let text = crate::llm::edit::clean(&prefix, &[]);
        let elapsed = start.elapsed();
        let hypothesis = tokens(&text);
        let mut row: Vec<_> = (0..=hypothesis.len()).collect();
        for (i, x) in reference.iter().enumerate() {
            let mut prev = row[0];
            row[0] = i + 1;
            for (j, y) in hypothesis.iter().enumerate() {
                let cost = (prev + usize::from(x != y))
                    .min(row[j] + 1)
                    .min(row[j + 1] + 1);
                prev = row[j + 1];
                row[j + 1] = cost;
            }
        }
        println!(
            "100 words: {} samples, final samples {:?}, final time {:?}, {} output words, WER {}%: {}",
            pcm.len(),
            trim,
            elapsed,
            hypothesis.len(),
            row.last().unwrap(),
            text
        );
        assert!(*row.last().unwrap() <= 5);
    }
}

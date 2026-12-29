use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
};
pub struct Worker {
    child: Child,
    out: BufReader<ChildStdout>,
    pub gpu: bool,
    prompt: String,
    pub careful: bool,
    command: Command,
}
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
                if gpu.request(&[0; 20000], false).is_ok() {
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
        let mut command = Command::new(root.join("riko-worker.exe"));
        command
            .current_dir(root)
            .env("RIKO_MODEL", model.unwrap_or(Path::new("")))
            .env("RIKO_LANG", lang)
            .env("RIKO_TRANSLATE", if translate { "1" } else { "0" })
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        Self::start(command, root.ends_with("vulkan"))
    }
    fn start(mut command: Command, gpu: bool) -> std::io::Result<Self> {
        let mut child = command.spawn()?;
        let out = BufReader::new(child.stdout.take().unwrap());
        let mut this = Self {
            child,
            out,
            gpu,
            prompt: String::new(),
            careful: false,
            command,
        };
        if this.line()? != "ready" {
            return Err(std::io::Error::other("Whisper failed to start"));
        }
        Ok(this)
    }
    fn line(&mut self) -> std::io::Result<String> {
        let mut s = String::new();
        if self.out.read_line(&mut s)? == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "Whisper worker stopped",
            ));
        }
        Ok(s.trim().to_string())
    }

    pub fn set_vocabulary(&mut self, terms: impl Iterator<Item = String>) {
        self.prompt = hint(terms);
    }
    pub fn decode(&mut self, pcm: &[i16]) -> std::io::Result<String> {
        if pcm.is_empty() || pcm.len() > 28_800_000 {
            return Err(std::io::Error::other("Invalid audio length"));
        }
        let text = match self.request(pcm, true) {
            Ok(text) => text,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::UnexpectedEof
                ) || self.child.try_wait()?.is_some() =>
            {
                // Retry only transport failures, before any text has been dispatched.
                let mut child = self.command.spawn()?;
                self.out = BufReader::new(child.stdout.take().unwrap());
                let _ = self.child.kill();
                let _ = self.child.wait();
                self.child = child;
                if self.line()? != "ready" {
                    return Err(std::io::Error::other("Speech worker restart failed"));
                }
                self.request(pcm, true)?
            }
            Err(e) => return Err(e),
        };
        let text = check_transcript(text, pcm.len())?;
        if pcm.len() < 32000 {
            return verify_pair(text, pcm, |audio| self.request(audio, false));
        }
        Ok(text)
    }
    fn request(&mut self, pcm: &[i16], use_hint: bool) -> std::io::Result<String> {
        let mut b = Vec::with_capacity(pcm.len() * 4 + 4);
        if self.careful && use_hint && pcm.len() >= 17600 {
            b.extend(0_i32.to_le_bytes());
        }
        if use_hint && !self.prompt.is_empty() {
            b.extend((-(self.prompt.len() as i32)).to_le_bytes());
            b.extend_from_slice(self.prompt.as_bytes());
        }
        b.extend((pcm.len() as u32).to_le_bytes());
        for v in pcm {
            b.extend((*v as f32 / 32768.).to_le_bytes());
        }
        self.child
            .stdin
            .as_mut()
            .ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::BrokenPipe, "Speech worker input closed")
            })?
            .write_all(&b)?;
        self.line()
    }
}

// A two-word echo can also be deliberate. Verify only ambiguous pairs
// with a different audio alignment, no prompt, and no new mic input.
fn verify_pair(
    text: String,
    pcm: &[i16],
    retry: impl FnOnce(&[i16]) -> std::io::Result<String>,
) -> std::io::Result<String> {
    let mut tokens = text.split_whitespace();
    let (Some(first), Some(second), None) = (tokens.next(), tokens.next(), tokens.next()) else {
        return Ok(text);
    };
    let normalize = |token: &str| {
        token
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let word = normalize(first);
    if word.is_empty() || word != normalize(second) {
        return Ok(text);
    }
    let mut shifted = Vec::with_capacity(pcm.len() + 4800);
    shifted.resize(4800, 0);
    shifted.extend_from_slice(pcm);
    let again = retry(&shifted)?;
    let mut confirm = again.split_whitespace().map(normalize);
    if confirm.next().as_deref() == Some(word.as_str()) {
        match confirm.next() {
            None => return Ok(again),
            Some(next)
                if next == word
                    && confirm.next().is_none()
                    && (pcm.len() >= 5600 || word.chars().count() < 4) =>
            {
                return Ok(text)
            }
            _ => {}
        }
    }
    // If the retry loops or disagrees, prefer one copy for a short clip.
    if pcm.len() < 16000 {
        return Ok(first.trim_end_matches([',', ';', ':']).to_string());
    }
    Ok(text)
}
#[test]
fn check_two_word_echo() {
    let short = [0; 5400];
    for input in ["Hello hello,", "Hello, hello.", "Hello! HELLO!"] {
        let result = verify_pair(input.into(), &short, |audio| {
            assert_eq!(audio.len(), 10200);
            Ok("Hello.".into())
        })
        .unwrap();
        assert_eq!(result, "Hello.");
    }
    assert_eq!(
        verify_pair("Hello, hello.".into(), &[0; 8200], |_| Ok(
            "hello hello".into()
        ))
        .unwrap(),
        "Hello, hello."
    );
    assert_eq!(
        verify_pair("Hello hello".into(), &short, |_| Ok("Hello. ".repeat(8))).unwrap(),
        "Hello"
    );
    assert_eq!(
        verify_pair("Hello hello".into(), &short, |_| Ok("Hello hello".into())).unwrap(),
        "Hello"
    );
    for input in ["Hello.", "Good morning.", "That that works."] {
        assert_eq!(
            verify_pair(input.into(), &short, |_| panic!("unexpected retry")).unwrap(),
            input
        );
    }
}

// Compare words independent of punctuation and case. Keep deliberate emphasis
// when the audio is long enough to contain it. Never guess a repeated sentence.
fn check_transcript(text: String, samples: usize) -> std::io::Result<String> {
    let words: Vec<_> = text
        .split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .collect();
    let unclear = || std::io::Error::other("Unclear or looping speech. Please repeat.");
    if words.is_empty() {
        return Err(unclear());
    }
    if samples < 16_000 && words.len() >= 3 && words.iter().all(|w| w == &words[0]) {
        return Ok(text
            .split_whitespace()
            .find(|w| w.chars().any(char::is_alphanumeric))
            .ok_or_else(unclear)?
            .to_owned());
    }
    if samples < 16_000 && words.len() > 2 + samples / 2000 {
        return Err(unclear());
    }
    for width in 1..=16 {
        let copies = if width == 1 { 5 } else { 3 };
        if words
            .windows(width * copies)
            .any(|part| part[width..] == part[..part.len() - width])
        {
            return Err(unclear());
        }
    }
    Ok(text)
}

#[test]
fn suppress_decoder_loops() {
    for n in 3..=10 {
        assert_eq!(
            check_transcript("Hello. ".repeat(n), 5400).unwrap(),
            "Hello."
        );
    }
    assert!(check_transcript("All tasks are finished. ".repeat(8), 11000).is_err());
    assert!(check_transcript("Go home! go home, GO HOME.".into(), 22000).is_err());
    assert!(check_transcript("...".into(), 4000).is_err());
    assert_eq!(
        check_transcript("No, no!".into(), 11000).unwrap(),
        "No, no!"
    );
    assert_eq!(
        check_transcript("Go go go".into(), 20000).unwrap(),
        "Go go go"
    );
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
        let _ = self.child.kill();
        let _ = self.child.wait();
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

#[test]
fn single_words_and_worker_recovery() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
    let mut vad = crate::audio::vad::Vad::open(&root).unwrap();
    let mut w = Worker::open(&root).unwrap();
    w.set_vocabulary(["Unrelated term".to_string()].into_iter());
    for expected in ["hello", "go", "stop"] {
        let bytes = std::fs::read(
            root.parent()
                .unwrap()
                .join(format!("tests/word-{expected}.wav")),
        )
        .unwrap();
        let raw: Vec<_> = bytes[46..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b))
            .collect();
        let a = raw
            .iter()
            .position(|s| s.unsigned_abs() > 130)
            .unwrap()
            .saturating_sub(300);
        let b = raw.iter().rposition(|s| s.unsigned_abs() > 130).unwrap() + 160;
        let pcm = vad.trim(&raw[a..b]).unwrap();
        assert!(!pcm.is_empty());
        if expected == "go" {
            w.child.kill().unwrap();
            w.child.wait().unwrap();
        }
        let text = w.decode(&pcm).unwrap();
        assert_eq!(
            text.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase(),
            expected
        );
    }
}

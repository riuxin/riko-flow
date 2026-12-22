use super::{Options, SttProvider};
use crate::{
    audio::Speech,
    models::{Engine, Location},
    Failure, Result,
};
use std::{
    io::Write,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
};
pub struct Whisper {
    pub root: PathBuf,
    engine: Engine,
}
impl Whisper {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            engine: Engine {
                name: "whisper.cpp".into(),
                model: "tiny.en".into(),
                location: Location::OnDevice,
            },
        }
    }
}
pub fn wav(s: &Speech) -> Vec<u8> {
    let len = (s.0.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + len as usize);
    b.extend(b"RIFF");
    b.extend((len + 36).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend([1, 0, 1, 0]);
    b.extend(16000u32.to_le_bytes());
    b.extend(32000u32.to_le_bytes());
    b.extend([2, 0, 16, 0]);
    b.extend(b"data");
    b.extend(len.to_le_bytes());
    for sample in &s.0 {
        b.extend(sample.to_le_bytes())
    }
    b
}
#[async_trait::async_trait]
impl SttProvider for Whisper {
    fn engine(&self) -> &Engine {
        &self.engine
    }
    async fn transcribe(&self, s: &Speech, options: Options<'_>) -> Result<String> {
        let mut cmd = Command::new(self.root.join("whisper-cli.exe"));
        cmd.current_dir(&self.root)
            .creation_flags(0x08000000)
            .arg("-m")
            .arg(self.root.join("tiny.bin"))
            .args([
                "-np",
                "-otxt",
                "-of",
                "-",
                "-nt",
                "-l",
                options.language.unwrap_or("en"),
                "-f",
                "-",
            ]);
        if options.translate {
            cmd.arg("-tr");
        }
        if !options.vocabulary.is_empty() {
            cmd.arg("--prompt").arg(options.vocabulary.join(", "));
        }
        let bytes = wav(s);
        tauri::async_runtime::spawn_blocking(move || {
            let mut child = cmd
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| Failure::Engine(e.to_string()))?;
            let write = child.stdin.take().unwrap().write_all(&bytes);
            let output = child
                .wait_with_output()
                .map_err(|e| Failure::Engine(e.to_string()))?;
            if !output.status.success() || write.is_err() {
                return Err(Failure::Engine(format!(
                    "Whisper failed ({})",
                    output.status
                )));
            }
            let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if text.is_empty() {
                return Err(Failure::Engine("No words recognized".into()));
            }
            Ok(text)
        })
        .await
        .map_err(|e| Failure::Engine(e.to_string()))?
    }
}
#[test]
fn fixture_pipeline() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
    let mut vad = crate::audio::vad::Vad::open(&root).unwrap();
    let pcm: Vec<_> = include_bytes!("../../voice.wav")[46..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    let speech = Speech(vad.trim(&pcm).unwrap().into_boxed_slice());
    let raw = tauri::async_runtime::block_on(Whisper::new(root).transcribe(
        &speech,
        Options {
            language: None,
            translate: false,
            vocabulary: &[],
        },
    ))
    .unwrap();
    let clean = crate::llm::edit::clean(&raw, &[]);
    assert!(
        clean.contains("6")
            && clean.contains("recursion?")
            && !clean.to_lowercase().contains("actually"),
        "{raw} => {clean}"
    );
}

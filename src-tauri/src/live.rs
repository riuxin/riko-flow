use crate::english::{self, Region};
use crate::{
    audio::vad::Vad,
    context::windows_reader::{inspect, target},
    injector::unicode::insert,
    llm::{commands::rewrite, edit::clean},
    os_hooks::Mode,
    stt::resident::Worker,
};
use crate::{
    db::store::*,
    llm::{Intent, LlmProvider, Request},
    stt::{Options, SttProvider},
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{sync_channel, SyncSender},
    },
    time::Instant,
};
use tauri::{AppHandle, Emitter};
pub enum Job {
    Start(Mode, crate::context::Target),
    Preview(Vec<i16>),
    Segment(Vec<i16>),
    End(Box<[i16]>, Instant),
}
pub struct Live {
    pub tx: SyncSender<Job>,
    pub pending: std::sync::Arc<AtomicUsize>,
    preview_pending: std::sync::Arc<AtomicBool>,
}
impl Live {
    // A stale preview must never displace the final audio on a slow machine.
    pub fn preview(&self, pcm: &[i16]) -> bool {
        if self.pending.load(Ordering::Acquire) != 0
            || self.preview_pending.swap(true, Ordering::AcqRel)
        {
            return false;
        }
        if self.tx.try_send(Job::Preview(pcm.to_vec())).is_err() {
            self.preview_pending.store(false, Ordering::Release);
            return false;
        }
        true
    }
    pub fn finish(&self, pcm: Box<[i16]>, at: Instant) -> Result<(), String> {
        self.pending.fetch_add(1, Ordering::AcqRel);
        self.tx.try_send(Job::End(pcm, at)).map_err(|_| {
            self.pending.fetch_sub(1, Ordering::AcqRel);
            "Engine busy. Please repeat.".to_string()
        })
    }
}
pub fn launch(
    app: AppHandle,
    root: PathBuf,
    flag: std::sync::Arc<AtomicBool>,
) -> Result<Live, String> {
    let db = open(&app)?;
    let mut vad = Vad::open(&root).map_err(|e| e.to_string())?;
    let model = crate::models::manage::path(&app)?;
    let lang = get(&db, "language");
    let mut engine = Worker::configured(
        &root,
        model.exists().then_some(model.as_path()),
        if !model.exists() {
            "en"
        } else if lang.is_empty() {
            "auto"
        } else {
            english::language(&lang)
        },
        model.exists() && get(&db, "translate") == "on",
    )
    .map_err(|e| e.to_string())?;
    let _ = app.emit("backend", if engine.gpu { "Vulkan" } else { "CPU" });
    let (tx, rx) = sync_channel(8);
    let pending = std::sync::Arc::new(AtomicUsize::new(0));
    let processing = pending.clone();
    let preview_pending = std::sync::Arc::new(AtomicBool::new(false));
    let previewing = preview_pending.clone();

    std::thread::spawn(move || {
        let mut snapshot = None;
        let mut region = Region::Off;
        let mut is_english = false;
        let mut prefix = String::new();
        let mut symbols = Vec::new();
        for job in rx {
            if !flag.load(Ordering::Acquire) {
                break;
            }
            match job {
                Job::Start(mode, t) => {
                    prefix.clear();
                    let lang_setting = get(&db, "language");
                    let spoken = if !model.exists() && get(&db, "stt") == "local" {
                        "en"
                    } else {
                        lang_setting.as_str()
                    };
                    is_english = english::language(spoken) == "en";
                    region = Region::select(&get(&db, "english_region"), spoken);
                    engine.careful = get(&db, "speech_search") == "Careful";
                    let dictionary = rows(&db, "dictionary").unwrap_or_default();
                    let corrections = rows(&db, "aliases").unwrap_or_default();
                    engine.set_vocabulary(
                        dictionary
                            .into_iter()
                            .map(|(k, _)| k)
                            .chain(
                                corrections
                                    .into_iter()
                                    .map(|(_, v)| v)
                                    .filter(|v| v.split_whitespace().count() <= 4),
                            )
                            .chain(region.terms()),
                    );
                    symbols.clear();
                    if matches!(
                        t.executable.to_lowercase().as_str(),
                        "code.exe" | "cursor.exe" | "windowsterminal.exe"
                    ) {
                        if let Some(path) = std::env::var_os("RIKO_PROJECT") {
                            symbols = crate::context::project::symbols(std::path::Path::new(&path));
                        }
                    }
                    snapshot = policy(&db, &format!("{} {}", t.executable, t.title))
                        .ok()
                        .filter(|p| !p.deny)
                        .and_then(|_| inspect(&t).ok())
                        .map(|s| (mode, t, s));
                }
                Job::Segment(pcm) => {
                    if snapshot.is_some() {
                        match phrase(&mut vad, &mut engine, &pcm) {
                            Ok(text) => {
                                prefix.push_str(&text);
                                prefix.push(' ');
                                let _ = app.emit("preview", &prefix);
                            }
                            Err(_) => snapshot = None,
                        }
                    }
                }
                Job::Preview(pcm) => {
                    previewing.store(false, Ordering::Release);
                    if snapshot.is_none() || processing.load(Ordering::Acquire) != 0 {
                        continue;
                    }
                    if let Ok(s) = engine.decode(&pcm) {
                        if processing.load(Ordering::Acquire) == 0 {
                            let _ = app.emit("preview", format!("{prefix}{s}"));
                        }
                    }
                }
                Job::End(pcm, at) => {
                    let outcome = (|| -> Result<String, String> {
                        let (mode,t,ctx)=snapshot.take().ok_or("Cannot access this field. Click inside an editable, non-password field first.")?;
                        if target().ok().as_ref() != Some(&t) {
                            return Err("Focus changed".into());
                        }
                        let policy = policy(&db, &format!("{} {}", t.executable, t.title))?;
                        let language = get(&db, "language");
                        let stt = route(&db, &policy, "stt")?;
                        let llm = route(&db, &policy, "cleanup")?;
                        let mut vocab: Vec<_> =
                            rows(&db, "dictionary")?.into_iter().map(|x| x.0).collect();
                        vocab.extend(symbols.clone());
                        let aliases = rows(&db, "aliases")?;
                        vocab.extend(aliases.iter().map(|(a, b)| format!("{a} means {b}")));
                        let mut recognition_vocab = vocab.clone();
                        recognition_vocab.extend(region.terms());
                        let speech = vad.trim(&pcm).map_err(|e| e.to_string())?;
                        if speech.is_empty() && prefix.trim().is_empty() {
                            return Err(if pcm.iter().all(|v| v.unsigned_abs() < 30) {
                                "No mic signal. Check the Windows input device."
                            } else {
                                "No speech detected. Start speaking when the blue waveform appears."
                            }
                            .into());
                        }
                        if !flag.load(Ordering::Acquire) || target().ok().as_ref() != Some(&t) {
                            return Err("Target changed".into());
                        }
                        let words = if let Some(ref api) = stt {
                            if speech.is_empty() {
                                String::new()
                            } else {
                                tauri::async_runtime::block_on(api.transcribe(
                                    &crate::audio::Speech(speech.into()),
                                    Options {
                                        language: if api.engine.name == "deepgram" {
                                            region.locale().or_else(|| {
                                                (!language.is_empty()).then_some(language.as_str())
                                            })
                                        } else {
                                            (!language.is_empty())
                                                .then_some(english::language(&language))
                                        },
                                        translate: get(&db, "translate") == "on",
                                        vocabulary: &recognition_vocab,
                                    },
                                ))
                                .map_err(|e| format!("{e:?}"))?
                            }
                        } else if speech.is_empty() {
                            String::new()
                        } else {
                            engine.decode(&speech).map_err(|e| e.to_string())?
                        };
                        let original = format!("{prefix}{words}");
                        let words = if policy.style == "raw" {
                            original
                        } else {
                            let cleaned = clean(&original, &aliases);
                            let formatted = if llm.is_some() || mode == Mode::Command {
                                cleaned
                            } else if policy.style == "casual" {
                                cleaned.to_lowercase()
                            } else if (policy.style.is_empty() || policy.style == "professional")
                                && (language.starts_with("en") || !model.exists())
                            {
                                crate::llm::edit::polish(&cleaned)
                            } else {
                                cleaned
                            };
                            crate::context::project::resolve(&formatted, &vocab)
                        };
                        if !flag.load(Ordering::Acquire) || target().ok().as_ref() != Some(&t) {
                            return Err("Target changed".into());
                        }
                        let result = if let Some(api) = llm {
                            let edit = mode == Mode::Command;
                            if edit && ctx.selection.is_empty() {
                                return Err("Select text first".into());
                            }
                            tauri::async_runtime::block_on(api.clean(Request {
                                intent: if edit {
                                    Intent::Edit {
                                        instruction: &words,
                                    }
                                } else {
                                    Intent::Dictate
                                },
                                text: if edit { &ctx.selection } else { &words },
                                style: &policy.style,
                                context: Some(&ctx),
                                vocabulary: &vocab,
                            }))
                            .map_err(|e| format!("{e:?}"))?
                        } else if mode == Mode::Command {
                            rewrite(&ctx.selection, &words)
                                .ok_or("Unsupported command or no selection")?
                        } else {
                            words
                        };
                        let result = if is_english && mode == Mode::Hold {
                            let mut protected = vocab;
                            protected.extend(aliases.into_iter().map(|(_, v)| v));
                            english::finish(
                                &result,
                                &policy.style,
                                &get(&db, "english_spelling"),
                                &get(&db, "punctuation"),
                                &protected,
                            )
                        } else {
                            result
                        };
                        let result = expand(&db, &result)?;
                        if result.is_empty() || result.starts_with('[') {
                            return Err("No clear speech".into());
                        }
                        if !flag.load(Ordering::Acquire) {
                            return Err("Cancelled".into());
                        }
                        if target().ok().as_ref() != Some(&t) {
                            return Err("Focus changed. Insertion cancelled.".into());
                        }
                        let _ = app.emit("preview", &result);
                        if t.pid != std::process::id() {
                            if matches!(
                                t.executable.to_lowercase().as_str(),
                                "cmd.exe" | "powershell.exe" | "windowsterminal.exe" | "pwsh.exe"
                            ) && result.contains(['\r', '\n'])
                            {
                                return Err("Multiline terminal input blocked".into());
                            }
                            insert(&t, &ctx.selection, &result).map_err(|_| {
                                "Input blocked or field changed. Copy the text from Riko Flow."
                            })?;
                        }
                        let ms = at.elapsed().as_millis() as i64;
                        if policy.retain {
                            db.execute("INSERT INTO history VALUES(?1,?2,datetime('now','localtime'),?3,?4)",rusqlite::params![result,t.executable,ms,stt.as_ref().map_or("local",|a|a.engine.name.as_str())]).map_err(|e|e.to_string())?;
                        }

                        Ok(format!("{} ms from release", at.elapsed().as_millis()))
                    })();
                    let _ = app.emit("complete", outcome.unwrap_or_else(|e| e));
                    processing.fetch_sub(1, Ordering::AcqRel);
                }
            }
        }
    });
    Ok(Live {
        tx,
        pending,
        preview_pending,
    })
}

pub fn boundary(pcm: &[i16]) -> bool {
    pcm.len() >= 8 * 16000
        && pcm[pcm.len() - 8000..]
            .iter()
            .all(|s| s.unsigned_abs() < 120)
}
pub fn phrase(vad: &mut Vad, w: &mut Worker, pcm: &[i16]) -> Result<String, String> {
    let s = vad.trim(pcm).map_err(|e| e.to_string())?;
    if s.is_empty() {
        return Ok(String::new());
    }
    w.decode(&s).map_err(|e| e.to_string())
}

#[test]
fn queue_reserves_final_audio() {
    let (tx, rx) = sync_channel(3);
    let live = Live {
        tx,
        pending: Default::default(),
        preview_pending: Default::default(),
    };
    assert!(live.preview(&[1]));
    assert!(!live.preview(&[2]));
    for n in [3, 4] {
        live.finish(vec![n].into(), Instant::now()).unwrap();
    }
    assert!(live.finish(vec![5].into(), Instant::now()).is_err());
    assert_eq!(live.pending.load(Ordering::Acquire), 2);
    assert!(matches!(rx.recv().unwrap(), Job::Preview(_)));
    for n in [3, 4] {
        assert!(matches!(rx.recv().unwrap(),Job::End(audio,_) if audio[0]==n));
    }
}

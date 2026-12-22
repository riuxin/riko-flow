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
        atomic::{AtomicBool, Ordering},
        mpsc::{sync_channel, RecvTimeoutError, SyncSender},
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
pub enum Job {
    Start(Mode, crate::context::Target),
    Preview(Vec<i16>),
    Segment(Vec<i16>),
    End(Box<[i16]>, Instant),
}
/// The speech model is by far the largest user of memory, so it is dropped when unused.
const IDLE: Duration = Duration::from_secs(120);
struct OnDemand<T> {
    value: Option<T>,
    load: Box<dyn FnMut() -> Result<T, String> + Send>,
    ready: std::sync::Arc<AtomicBool>,
}
impl<T> OnDemand<T> {
    fn get(&mut self) -> Result<&mut T, String> {
        let value = match self.value.take() {
            Some(value) => value,
            None => (self.load)()?,
        };
        self.ready.store(true, Ordering::Release);
        Ok(self.value.insert(value))
    }
    fn unload(&mut self) {
        self.ready.store(false, Ordering::Release);
        self.value = None;
    }
}
#[test]
fn unused_engine_is_released_and_reloaded() {
    let loads = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = loads.clone();
    let mut engine = OnDemand {
        value: None,
        load: Box::new(move || Ok(count.fetch_add(1, Ordering::SeqCst))),
        ready: Default::default(),
    };
    engine.get().unwrap();
    engine.get().unwrap();
    assert_eq!(loads.load(Ordering::SeqCst), 1);
    assert!(engine.ready.load(Ordering::SeqCst));
    engine.unload();
    assert!(engine.value.is_none() && !engine.ready.load(Ordering::SeqCst));
    engine.get().unwrap();
    assert_eq!(loads.load(Ordering::SeqCst), 2);
}
pub struct Live {
    pub tx: SyncSender<Job>,
    pub busy: std::sync::Arc<AtomicBool>,
    /// True while the local model is in memory.
    pub ready: std::sync::Arc<AtomicBool>,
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
    let custom = model.exists().then(|| model.clone());
    let speak = if custom.is_none() {
        "en".to_string()
    } else if lang.is_empty() {
        "auto".to_string()
    } else {
        lang
    };
    let translate = custom.is_some() && get(&db, "translate") == "on";
    let ready = std::sync::Arc::new(AtomicBool::new(false));
    let mut engine = OnDemand {
        value: None,
        load: Box::new(move || {
            Worker::configured(&root, custom.as_deref(), &speak, translate)
                .map_err(|e| e.to_string())
        }),
        ready: ready.clone(),
    };
    // Load once at startup so a broken installation is reported straight away.
    let gpu = engine.get()?.2;
    let _ = app.emit("backend", if gpu { "Vulkan" } else { "CPU" });
    let (tx, rx) = sync_channel(4);
    let busy = std::sync::Arc::new(AtomicBool::new(false));
    let processing = busy.clone();

    std::thread::spawn(move || {
        let mut snapshot = None;
        let mut prefix = String::new();
        let mut symbols = Vec::new();
        loop {
            let job = match rx.recv_timeout(IDLE) {
                Ok(job) => job,
                Err(RecvTimeoutError::Timeout) => {
                    engine.unload();
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            };
            if !flag.load(Ordering::Acquire) {
                break;
            }
            match job {
                Job::Start(mode, t) => {
                    prefix.clear();
                    let dictionary = rows(&db, "dictionary").unwrap_or_default();
                    let corrections = rows(&db, "aliases").unwrap_or_default();
                    let terms = dictionary.into_iter().map(|(k, _)| k).chain(
                        corrections
                            .into_iter()
                            .map(|(_, v)| v)
                            .filter(|v| v.split_whitespace().count() <= 4),
                    );
                    // Reload while the user is still speaking. Cloud recognition needs no model.
                    let private = policy(&db, &format!("{} {}", t.executable, t.title))
                        .is_ok_and(|p| p.local);
                    if private || get(&db, "stt") == "local" {
                        match engine.get() {
                            Ok(worker) => worker.set_vocabulary(terms),
                            Err(e) => {
                                let _ = app.emit("phase", e);
                            }
                        }
                    }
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
                        match engine.get().and_then(|w| phrase(&mut vad, w, &pcm)) {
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
                    if snapshot.is_none() || processing.load(Ordering::Acquire) {
                        continue;
                    }
                    let Some(worker) = engine.value.as_mut() else {
                        continue;
                    };
                    if let Ok(s) = worker.decode(&pcm) {
                        if !processing.load(Ordering::Acquire) {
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
                                        language:
                                            (!language.is_empty()).then_some(language.as_str()),
                                        translate: get(&db, "translate") == "on",
                                        vocabulary: &vocab,
                                    },
                                ))
                                .map_err(|e| format!("{e:?}"))?
                            }
                        } else if speech.is_empty() {
                            String::new()
                        } else {
                            engine.get()?.decode(&speech).map_err(|e| e.to_string())?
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
                            if crate::injector::is_terminal(&t.executable)
                                && result.contains(['\r', '\n'])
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
                    processing.store(false, Ordering::Release);
                }
            }
        }
    });
    Ok(Live { tx, busy, ready })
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

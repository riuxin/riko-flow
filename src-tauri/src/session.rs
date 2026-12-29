use crate::{
    audio::capture::Capture,
    live::Job,
    os_hooks::{
        gesture::{Action, Gesture},
        native::{self, Hook},
        Mode,
    },
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::sync_channel,
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
#[derive(Default)]
pub struct Control(Mutex<Option<Arc<AtomicBool>>>);
#[tauri::command]
pub fn arm(app: AppHandle, control: tauri::State<Control>, enabled: bool) -> Result<(), String> {
    let mut guard = control.0.lock().map_err(|e| e.to_string())?;
    if let Some(flag) = guard.as_ref() {
        if !enabled {
            flag.store(false, Ordering::Release);
        }
        return Ok(());
    }
    if !enabled {
        return Ok(());
    }
    let flag = Arc::new(AtomicBool::new(true));
    *guard = Some(flag.clone());
    std::thread::spawn(move || {
        let mut retries = 0;
        let result = loop {
            let current = run(&app, &flag);
            if !flag.load(Ordering::Acquire)
                || retries >= 3
                || !matches!(&current,Err(message) if message.contains("disconnected")||message.contains("wake")||message.contains("No microphone"))
            {
                break current;
            }
            if let Some(hud) = app.get_webview_window("hud") {
                let _ = native::hide(&hud);
            }
            let _ = app.emit("phase", "Reconnecting microphone…");
            retries += 1;
            std::thread::sleep(Duration::from_secs(2));
            if !flag.load(Ordering::Acquire) {
                break Ok(());
            }
        };
        flag.store(false, Ordering::Release);
        if let Some(w) = app.get_webview_window("hud") {
            let _ = native::hide(&w);
        }
        *app.state::<Control>().0.lock().unwrap() = None;
        let _ = app.emit("stopped", result.err().unwrap_or_default());
    });
    Ok(())
}
fn run(app: &AppHandle, flag: &Arc<AtomicBool>) -> Result<(), String> {
    // The main WebView can request arming before Tauri registers the overlay.
    let deadline = Instant::now() + Duration::from_secs(10);
    let hud = loop {
        if !flag.load(Ordering::Acquire) {
            return Ok(());
        }
        if let Some(window) = app.get_webview_window("hud") {
            break window;
        }
        if Instant::now() >= deadline {
            return Err("Overlay unavailable. Enable the shortcut again.".into());
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    let root = app
        .path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("resources");
    let live = crate::live::launch(app.clone(), root, flag.clone())?;
    let db = crate::db::store::open(app)?;
    let previews = !crate::models::manage::path(app)?.exists();
    let mut local = true;
    let mut origin = None;
    let mut offset = 0;
    let mut last = 0;

    let mut device: Option<Capture> = None;
    let mut level = 0.0_f32;
    let (tx, rx) = sync_channel(128);
    let hook = Hook::attach(tx).map_err(|e| e.to_string())?;
    let mut gesture = Gesture::default();
    let zero = Instant::now();
    let mut active = false;
    let mut tick = zero;
    let mut clock = std::time::SystemTime::now();

    let _ = app.emit("ready", ());
    while flag.load(Ordering::Acquire) {
        if clock.elapsed().unwrap_or_default() > Duration::from_secs(4) {
            return Err("Recovering after wake".into());
        }
        clock = std::time::SystemTime::now();
        hook.pump();
        if active {
            hook.reconcile();
        }

        for event in rx.try_iter().map(Some).chain(std::iter::once(None)) {
            let (action, at) = if let Some((key, down, at)) = event {
                (
                    gesture.edge(
                        key,
                        down,
                        at.saturating_duration_since(zero).as_millis() as u64,
                    ),
                    at,
                )
            } else {
                (
                    gesture.poll(zero.elapsed().as_millis() as u64),
                    Instant::now(),
                )
            };
            match action {
                Some(Action::Start(mode)) => {
                    if live.pending.load(Ordering::Acquire) >= 2 {
                        let _ = app.emit("phase", "Finishing previous dictations. Please wait.");
                        gesture = Gesture::default();
                        continue;
                    }
                    let Ok(t) = crate::context::windows_reader::target() else {
                        continue;
                    };
                    let policy =
                        crate::db::store::policy(&db, &format!("{} {}", t.executable, t.title))?;
                    if policy.deny {
                        gesture = Gesture::default();

                        let _ = app.emit("phase", "Blocked by privacy rule");
                        continue;
                    }
                    local = policy.local || crate::db::store::get(&db, "stt") == "local";
                    origin = Some(t.clone());
                    if live.tx.try_send(Job::Start(mode, t)).is_err() {
                        gesture = Gesture::default();
                        let _ = app.emit("phase", "Speech queue full. Please repeat.");
                        continue;
                    }
                    level = 0.;
                    offset = 0;
                    last = 8000;
                    let _ = app.emit("preview", "");
                    if device.is_none() {
                        match Capture::open() {
                            Ok(mic) => device = Some(mic),
                            Err(e) => {
                                gesture = Gesture::default();
                                let _ = app.emit("phase", e);

                                continue;
                            }
                        }
                    }
                    device.as_mut().unwrap().buffer.start();
                    active = true;

                    native::show(&hud)?;
                    let _ = app.emit(
                        "phase",
                        if mode == Mode::Command {
                            "Command"
                        } else {
                            "Listening"
                        },
                    );
                }
                Some(Action::Cancel) => {
                    if !active {
                        continue;
                    }
                    let capture = device.take();
                    native::hide(&hud)?;
                    drop(capture);
                    active = false;
                    let _ = app.emit("phase", "Ready");
                }
                Some(Action::Finish) => {
                    if !active {
                        continue;
                    }
                    let capture = device.take().map(|mic| (mic.queued(), mic));
                    native::hide(&hud)?;
                    active = false;
                    if let Some(take) = capture
                        .map(|(queued, mic)| mic.finish(queued))
                        .transpose()?
                        .flatten()
                    {
                        let _ = app.emit("phase", "Processing");
                        if let Err(message) = live.finish(take.0[offset..].into(), at) {
                            let _ = app.emit("phase", message);
                        }
                    }
                }
                None => (),
            }
        }
        if let Some(mic) = device.as_mut() {
            level = level.max(mic.drain()?);
        }
        if active && tick.elapsed() >= Duration::from_millis(16) {
            tick = Instant::now();
            if crate::context::windows_reader::target().ok() != origin {
                native::hide(&hud)?;
                gesture = Gesture::default();
                active = false;
                device.take();

                let _ = app.emit("phase", "Focus changed");
                continue;
            }
            let pcm = &device.as_ref().unwrap().buffer.samples()[offset..];
            if local
                && crate::live::boundary(pcm)
                && live.tx.try_send(Job::Segment(pcm.to_vec())).is_ok()
            {
                offset += pcm.len();
                last = 8000;
                continue;
            }
            if local
                && previews
                && pcm.len() >= last + 6400
                && pcm.len() < 160000
                && pcm[pcm.len() - 3200..]
                    .iter()
                    .any(|s| s.unsigned_abs() > 200)
                && live.preview(pcm)
            {
                last = pcm.len();
            }
            let _ = hud.emit("level", level);
            level = 0.;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}
pub fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let hud = app.get_webview_window("hud").ok_or("HUD missing")?;
    native::configure(&hud)?;
    let quit = tauri::menu::MenuItem::with_id(app, "quit", "Quit Riko Flow", true, None::<&str>)?;
    let menu = tauri::menu::Menu::with_items(app, &[&quit])?;
    tauri::tray::TrayIconBuilder::new()
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            if event.id().as_ref() == "quit" {
                app.exit(0)
            }
        })
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("Riko Flow")
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                tauri::tray::TrayIconEvent::Click {
                    button: tauri::tray::MouseButton::Left,
                    button_state: tauri::tray::MouseButtonState::Up,
                    ..
                }
            ) {
                if let Some(main) = tray.app_handle().get_webview_window("main") {
                    let _ = main.show();
                    let _ = main.unminimize();
                    let _ = main.set_focus();
                }
            }
        })
        .build(app)?;
    #[cfg(debug_assertions)]
    if std::env::args().any(|a| a == "--verify-input") {
        let handle = app.handle().clone();
        let hud = hud.clone();
        let main = app.get_webview_window("main").unwrap();
        std::thread::spawn(move || {
            use crate::context::windows_reader::{inspect, target};
            use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
            std::thread::sleep(Duration::from_secs(3));
            let outcome = (|| -> Result<(), String> {
                let root = handle
                    .path()
                    .resource_dir()
                    .map_err(|e| e.to_string())?
                    .join("resources");
                let mut engine =
                    crate::stt::resident::Worker::open(&root).map_err(|e| e.to_string())?;
                let mut vad = crate::audio::vad::Vad::open(&root).map_err(|e| e.to_string())?;
                let mut pcm: Vec<_> = include_bytes!("../hundred.wav")[46..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| i16::from_le_bytes(*b))
                    .collect();
                pcm.truncate(pcm.iter().rposition(|s| s.unsigned_abs() > 120).unwrap() + 1);
                let mut offset = 0;
                let mut body = String::new();
                for end in (320..pcm.len()).step_by(320) {
                    if crate::live::boundary(&pcm[offset..end]) {
                        body.push_str(&crate::live::phrase(
                            &mut vad,
                            &mut engine,
                            &pcm[offset..end],
                        )?);
                        body.push(' ');
                        offset = end;
                    }
                }
                main.set_focus().map_err(|e| e.to_string())?;
                main.eval("document.querySelector('#transcript').focus()")
                    .map_err(|e| e.to_string())?;
                std::thread::sleep(Duration::from_millis(600));
                let t = target().map_err(|e| format!("{e:?}"))?;
                if t.pid != std::process::id() {
                    return Err("Test window not active".into());
                }
                let seq = unsafe { GetClipboardSequenceNumber() };
                native::show(&hud)?;
                let started = Instant::now();
                body.push_str(&crate::live::phrase(&mut vad, &mut engine, &pcm[offset..])?);
                let cleaned = crate::llm::edit::clean(&body, &[]);
                let phrase = cleaned.as_str();
                let recognition = started.elapsed();
                if phrase.split_whitespace().count() != 100 {
                    return Err("Unexpected transcript length".into());
                }
                crate::injector::unicode::insert(&t, "", phrase)
                    .map_err(|e| format!("initial insertion {e:?}"))?;
                let queued = started.elapsed();
                main.eval(format!("{{const el=document.querySelector('#transcript');const end=performance.now()+5000;function check(){{if(el.value.length==={})el.select();else if(performance.now()<end)requestAnimationFrame(check)}}check()}}",phrase.encode_utf16().count()))
                    .map_err(|e| e.to_string())?;
                while started.elapsed() < Duration::from_secs(6) {
                    if target().ok().as_ref() != Some(&t) {
                        return Err(format!("Focus changed before readback after {:?}. Initial queue time {queued:?}",started.elapsed()));
                    }
                    if inspect(&t).is_ok_and(|s| s.selection == phrase) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                let observed = started.elapsed();
                let s = inspect(&t).map_err(|e| format!("readback {e:?}"))?;
                if s.selection != phrase {
                    return Err("Selection mismatch".into());
                }
                eprintln!("Recognition {recognition:?}, queued {queued:?}, observed {observed:?}");
                let edited = crate::llm::commands::rewrite(&s.selection, "uppercase").unwrap();
                crate::injector::unicode::insert(&t, phrase, &edited)
                    .map_err(|e| format!("{e:?}"))?;

                eprintln!(
                    "Recognition {recognition:?}, dispatched {queued:?}, observed {observed:?}"
                );
                main.eval(format!("{{const field=document.querySelector('#transcript');const deadline=performance.now()+5000;function watch(){{if(field.value==={})field.select();else if(performance.now()<deadline)requestAnimationFrame(watch)}}watch()}}",serde_json::to_string(&edited).unwrap())).map_err(|e|e.to_string())?;
                let check = Instant::now();
                loop {
                    let state = inspect(&t).map_err(|e| format!("uppercase readback {e:?}"))?;
                    if state.selection == edited {
                        break;
                    }
                    if check.elapsed() > Duration::from_secs(6) {
                        return Err(format!(
                            "Edit mismatch. Selected {} expected {}. Tail {:?}",
                            state.selection.len(),
                            edited.len(),
                            state.before.chars().rev().take(24).collect::<String>()
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(15));
                }
                if seq != unsafe { GetClipboardSequenceNumber() } {
                    return Err("Clipboard changed".into());
                }
                let report=format!("100 words | Vulkan {} | recognition {recognition:?} | injection returned {queued:?} | entire text observed {observed:?} | uppercase edit and clipboard verified",engine.gpu);
                eprintln!("{report}");
                if let Some(path) = std::env::var_os("RIKO_TEST_REPORT") {
                    std::fs::write(path, report).map_err(|e| e.to_string())?;
                }
                Ok(())
            })();
            eprintln!("Injection and clipboard test {outcome:?}");
            handle.exit(if outcome.is_ok() { 0 } else { 1 });
        });
    }
    #[cfg(debug_assertions)]
    if std::env::args().any(|a| a == "--verify-hud") {
        let handle = app.handle().clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            let result = (|| -> Result<(), String> {
                for _ in 0..3 {
                    let mut gesture = Gesture::default();
                    gesture.edge(native::Key::Chord, true, 0);
                    if gesture.poll(120) != Some(Action::Start(Mode::Hold)) {
                        return Err("No hold".into());
                    }
                    native::show(&hud)?;
                    std::thread::sleep(Duration::from_millis(250));
                    if gesture.edge(native::Key::Chord, false, 370) != Some(Action::Finish) {
                        return Err("No release".into());
                    }
                    let release = Instant::now();
                    native::hide(&hud)?;
                    eprintln!("Release to hidden {:?}", release.elapsed());
                }
                Ok(())
            })();
            eprintln!("HUD check {result:?}");
            handle.exit(if result.is_ok() { 0 } else { 1 });
        });
    }
    Ok(())
}

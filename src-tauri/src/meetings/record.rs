use crate::{
    audio::{capture::Capture, vad::Vad},
    db::store::*,
    stt::resident::Worker,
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
pub struct Meeting(Mutex<Option<Arc<AtomicBool>>>);
#[tauri::command]
pub fn meeting(app: AppHandle, state: tauri::State<Meeting>, start: bool) -> Res<()> {
    let mut lock = state.0.lock().unwrap();
    if !start {
        if let Some(flag) = lock.as_ref() {
            flag.store(false, Ordering::Release)
        }
        return Ok(());
    }
    if lock.is_some() {
        return Err("Recording already in progress".into());
    }
    let flag = Arc::new(AtomicBool::new(true));
    *lock = Some(flag.clone());
    std::thread::spawn(move || {
        let result = record(&app, flag);
        *app.state::<Meeting>().0.lock().unwrap() = None;
        let _ = app.emit(
            "notes",
            result.unwrap_or_else(|e| format!("Recording error — {e}")),
        );
    });
    Ok(())
}
fn record(app: &AppHandle, flag: Arc<AtomicBool>) -> Res<String> {
    let root = app
        .path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("resources");
    let db = open(app)?;
    let save = get(&db, "retention") == "on";
    let mut vad = Vad::open(&root).map_err(|e| e.to_string())?;
    let mut w = Worker::open(&root).map_err(|e| e.to_string())?;
    let mut mic = Capture::open()?;
    let mut system = Capture::loopback()?;
    let (tx, rx) = sync_channel::<(u64, Box<[i16]>, Box<[i16]>)>(6);
    let worker = std::thread::spawn(move || -> Res<Vec<String>> {
        let mut lines = vec![];
        for (time, a, b) in rx {
            for (label, samples) in [("Mic", a), ("System", b)] {
                let words = crate::live::phrase(&mut vad, &mut w, &samples)?;
                if !words.is_empty() {
                    lines.push(format!(
                        "[{:02}:{:02}] {label} — {words}",
                        time / 60,
                        time % 60
                    ))
                }
            }
        }
        Ok(lines)
    });
    let start = Instant::now();
    let mut time = 0;
    mic.buffer.start();
    system.buffer.start();
    let _ = app.emit("recording", true);
    loop {
        mic.drain()?;
        system.drain()?;
        let done = !flag.load(Ordering::Acquire);
        if done || start.elapsed().as_secs() >= time + 15 {
            tx.try_send((
                time,
                mic.buffer.stop().unwrap().0,
                system.buffer.stop().unwrap().0,
            ))
            .map_err(|_| "Meeting engine overloaded")?;
            if done {
                break;
            }
            time = start.elapsed().as_secs();
            mic.buffer.start();
            system.buffer.start();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(mic);
    drop(system);
    drop(tx);
    let lines = worker.join().map_err(|_| "Meeting engine stopped")??;
    if lines.is_empty() {
        return Err("No speech detected".into());
    }
    let notes = markdown(&lines);
    if save && get(&db, "retention") == "on" {
        db.execute(
            "INSERT INTO meetings VALUES(?1,datetime('now','localtime'))",
            [&notes],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(notes)
}
pub fn markdown(lines: &[String]) -> String {
    let pick = |keys: &[&str]| {
        let matches: Vec<_> = lines
            .iter()
            .filter(|l| keys.iter().any(|k| l.to_lowercase().contains(k)))
            .map(|l| format!("- {l}"))
            .collect();
        if matches.is_empty() {
            "No explicit items detected.".into()
        } else {
            matches.join("\n")
        }
    };
    format!("# Meeting notes\n\n## Summary\n{}\n\n## Key decisions\n{}\n\n## Action items\n{}\n\n## Transcript\n{}",lines.iter().take(2).cloned().collect::<Vec<_>>().join(" "),pick(&["agreed","decided","approved","decision"]),pick(&[" will ","action item","follow up","assigned","needs to"]),lines.join("\n\n"))
}
#[tauri::command]
pub fn export_notes(app: AppHandle, body: String) -> Res<String> {
    let dir = app
        .path()
        .document_dir()
        .map_err(|e| e.to_string())?
        .join("Riko Flow");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(
        chrono::Local::now()
            .format("Meeting-%Y%m%d-%H%M%S-%f.md")
            .to_string(),
    );
    std::fs::write(&file, body).map_err(|e| e.to_string())?;
    Ok(file.display().to_string())
}
#[test]
fn notes_test() {
    let n = markdown(&["We agreed to ship.".into(), "Eva will call.".into()]);
    assert!(n.contains("## Action items\n- Eva will call."));
}

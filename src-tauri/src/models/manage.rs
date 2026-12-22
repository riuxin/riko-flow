use sha2::{Digest, Sha256};
use std::{
    io::Write,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};
const SHA: &str = "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2";
pub fn path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("turbo.bin"))
}
const URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin";
const SIZE: usize = 574041195;
async fn download(app: &AppHandle, tmp: &std::path::Path) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(30))
        .read_timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let mut r = client
        .get(URL)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let mut f = std::fs::File::create(tmp).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut bytes = 0;
    let mut progress = 0;
    while let Some(b) = r.chunk().await.map_err(|e| e.to_string())? {
        bytes += b.len();
        if bytes > SIZE {
            return Err("Unexpected file size".into());
        }
        h.update(&b);
        f.write_all(&b).map_err(|e| e.to_string())?;
        let n = bytes * 100 / SIZE;
        if n > progress {
            progress = n;
            let _ = app.emit("progress", n);
        }
    }
    if format!("{:x}", h.finalize()) != SHA {
        return Err("Model failed verification".into());
    }
    Ok(())
}
#[tauri::command]
pub async fn model(app: AppHandle, action: String) -> Result<bool, String> {
    let file = path(&app)?;
    match action.as_str() {
        "status" => return Ok(file.exists()),
        "remove" => {
            std::fs::remove_file(file).map_err(|e| e.to_string())?;
            return Ok(false);
        }
        "install" => {
            static BUSY: AtomicBool = AtomicBool::new(false);
            if BUSY.swap(true, Ordering::AcqRel) {
                return Err("Download already running".into());
            }
            let tmp = file.with_extension("part");
            let result = match download(&app, &tmp).await {
                Ok(()) => std::fs::rename(&tmp, file).map_err(|e| e.to_string()),
                Err(e) => Err(e),
            };
            if result.is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
            BUSY.store(false, Ordering::Release);
            result?;
        }
        _ => return Err("Unknown model action".into()),
    }
    Ok(true)
}

use sha2::{Digest, Sha256};
use std::io::Write;
use tauri::{AppHandle, Emitter, Manager};
const SHA: &str = "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2";
pub fn path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("turbo.bin"))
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
            let mut r=reqwest::get("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin").await.and_then(|r|r.error_for_status()).map_err(|e|e.to_string())?;
            let tmp = file.with_extension("part");
            let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
            let mut h = Sha256::new();
            let mut bytes = 0;
            let mut progress = 0;
            while let Some(b) = r.chunk().await.map_err(|e| e.to_string())? {
                bytes += b.len();
                if bytes > 574041195 {
                    return Err("Unexpected file size".into());
                }
                h.update(&b);
                f.write_all(&b).map_err(|e| e.to_string())?;
                let n = bytes * 100 / 574041195;
                if n > progress {
                    progress = n;
                    let _ = app.emit("progress", n);
                }
            }
            drop(f);
            if format!("{:x}", h.finalize()) != SHA {
                return Err("Model failed verification".into());
            }
            std::fs::rename(tmp, file).map_err(|e| e.to_string())?;
        }
        _ => return Err("Unknown model action".into()),
    }
    Ok(true)
}

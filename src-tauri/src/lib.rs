pub mod audio;
pub mod context;
pub mod db;
pub mod injector;
pub mod llm;
pub mod meetings;
pub mod models;
pub mod os_hooks;
mod session;
pub mod stt;

#[derive(Debug)]
pub enum Failure {
    Cancelled,
    TargetChanged,
    AccessDenied,
    Device(String),
    Engine(String),
    Storage(String),
}
pub type Result<T> = std::result::Result<T, Failure>;

#[tauri::command]
fn runtime_info() -> (&'static str, &'static str, &'static str) {
    (
        std::env::consts::OS,
        std::env::consts::ARCH,
        env!("CARGO_PKG_VERSION"),
    )
}
type Handler = Box<dyn Fn(tauri::ipc::Invoke) -> bool + Send + Sync>;
/// The HUD only draws a waveform, so every command is limited to the main window.
fn commands() -> Handler {
    let handler: Handler = Box::new(tauri::generate_handler![
        runtime_info,
        session::arm,
        db::store::list,
        db::store::save,
        db::store::clear,
        meetings::record::meeting,
        meetings::record::export_notes,
        models::manage::model
    ]);
    Box::new(move |invoke| {
        if invoke.message.webview_ref().label() != "main" {
            invoke.resolver.reject("Not allowed from this window");
            return true;
        }
        handler(invoke)
    })
}
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            use tauri::Manager;
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .manage(session::Control::default())
        .manage(meetings::record::Meeting::default())
        .setup(session::setup)
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(commands())
        .run(tauri::generate_context!())
        .expect("Riko Flow startup failed");
}
mod live;
pub mod providers;

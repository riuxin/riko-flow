#[derive(Default, serde::Serialize)]
pub struct Timing {
    pub vad_trim_ms: u64,
    pub stt_ms: u64,
    pub llm_cleanup_ms: u64,
    pub inject_ms: u64,
    pub total_ms: u64,
}
pub mod store;

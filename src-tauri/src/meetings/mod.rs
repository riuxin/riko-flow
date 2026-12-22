pub enum Track {
    Microphone,
    Loopback,
}
pub struct Segment {
    pub track: Track,
    pub start: std::time::Duration,
    pub speech: crate::audio::Speech,
}
pub mod record;

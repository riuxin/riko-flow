pub const RATE: usize = 16000;
pub const PRE_ROLL: usize = RATE * 350 / 1000;
pub struct Speech(pub Box<[i16]>);
impl Speech {
    pub fn duration(&self) -> std::time::Duration {
        std::time::Duration::from_secs_f64(self.0.len() as f64 / RATE as f64)
    }
}
pub mod capture;
pub mod vad;

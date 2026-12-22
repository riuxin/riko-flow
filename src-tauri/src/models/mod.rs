#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Location {
    OnDevice,
    Remote,
}
pub struct Engine {
    pub name: String,
    pub model: String,
    pub location: Location,
}
pub mod manage;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Hold,

    Command,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Idle,
    Listening(Mode),
    Processing,
    Injecting,
    Error,
}
pub mod gesture;
pub mod native;

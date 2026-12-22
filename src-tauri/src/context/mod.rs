#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub window: isize,
    pub pid: u32,
    pub executable: String,
    pub title: String,
}
pub struct Surroundings {
    pub before: String,
    pub selection: String,
    pub after: String,
}
#[async_trait::async_trait]
pub trait ContextReader: Send + Sync {
    async fn foreground(&self) -> crate::Result<Target>;
    async fn read(&self, target: &Target) -> crate::Result<Surroundings>;
}
pub mod project;
pub mod windows_reader;

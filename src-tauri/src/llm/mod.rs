pub enum Intent<'a> {
    Dictate,
    Edit { instruction: &'a str },
    Restyle,
}
pub struct Request<'a> {
    pub intent: Intent<'a>,
    pub text: &'a str,
    pub style: &'a str,
    pub context: Option<&'a crate::context::Surroundings>,
    pub vocabulary: &'a [String],
}
#[async_trait::async_trait]
pub trait LlmProvider: Send + Sync {
    fn engine(&self) -> &crate::models::Engine;
    async fn clean(&self, request: Request<'_>) -> crate::Result<String>;
}
pub mod commands;
pub mod edit;

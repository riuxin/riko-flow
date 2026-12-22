pub struct Options<'a> {
    pub language: Option<&'a str>,
    pub translate: bool,
    pub vocabulary: &'a [String],
}
#[async_trait::async_trait]
pub trait SttProvider: Send + Sync {
    fn engine(&self) -> &crate::models::Engine;
    async fn transcribe(
        &self,
        pcm: &crate::audio::Speech,
        options: Options<'_>,
    ) -> crate::Result<String>;
}
pub mod resident;
pub mod whisper;

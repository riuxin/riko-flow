use crate::{context::Target, Result};
pub struct Receipt {
    pub target: Target,
    pub inserted: String,
    pub replaced: String,
}
#[async_trait::async_trait]
pub trait TextInjector: Send + Sync {
    async fn replace(
        &self,
        target: &Target,
        expected_selection: &str,
        text: &str,
    ) -> Result<Receipt>;
    async fn undo(&self, receipt: &Receipt) -> Result<()>;
}
pub mod unicode;

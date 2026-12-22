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
/// A line break in a shell runs the command, so dictation must not send one there.
pub fn is_terminal(executable: &str) -> bool {
    matches!(
        executable.to_ascii_lowercase().as_str(),
        "cmd.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "windowsterminal.exe"
            | "openconsole.exe"
            | "conhost.exe"
            | "wsl.exe"
            | "bash.exe"
            | "mintty.exe"
            | "alacritty.exe"
            | "wezterm-gui.exe"
            | "putty.exe"
    )
}
/// Control characters act as key presses. Bidirectional marks disguise what was typed.
pub fn is_unsafe_char(c: char) -> bool {
    (c.is_control() && c != '\n' && c != '\r')
        || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}
#[test]
fn typing_guards() {
    assert!(is_terminal("PowerShell.exe") && is_terminal("wsl.exe"));
    assert!(!is_terminal("notepad.exe"));
    for c in ['\t', '\u{1b}', '\u{202e}', '\u{2028}'] {
        assert!(is_unsafe_char(c));
    }
    for c in ['a', 'é', '\n', '\u{200d}'] {
        assert!(!is_unsafe_char(c));
    }
}

use super::*;
use crate::{
    context::windows_reader::{inspect, target},
    Failure,
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
pub struct Unicode;
pub fn insert(t: &Target, selection: &str, text: &str) -> Result<Receipt> {
    if text.is_empty()
        || text
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\r')
    {
        return Err(Failure::AccessDenied);
    }
    // Release of the first modifier ends dictation. Never inject under the other one.
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(750);
    while unsafe {
        [VK_CONTROL, VK_LWIN, VK_RWIN]
            .iter()
            .any(|k| GetAsyncKeyState(k.0 as i32) < 0)
    } {
        if std::time::Instant::now() >= deadline {
            return Err(Failure::AccessDenied);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    if inspect(t)?.selection != selection {
        return Err(Failure::TargetChanged);
    }
    let mut inputs = Vec::new();
    for code in text
        .replace("\r\n", "\n")
        .replace('\n', "\r")
        .encode_utf16()
    {
        for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: code,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            });
        }
    }
    if inputs.len() > 32768 || target()? != *t {
        return Err(Failure::TargetChanged);
    }
    unsafe {
        for key in [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN] {
            if GetAsyncKeyState(key.0 as i32) < 0 {
                return Err(Failure::AccessDenied);
            }
        }
        if SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) != inputs.len() as u32 {
            return Err(Failure::AccessDenied);
        }
    }
    Ok(Receipt {
        target: t.clone(),
        inserted: text.into(),
        replaced: selection.into(),
    })
}
#[async_trait::async_trait]
impl TextInjector for Unicode {
    async fn replace(&self, t: &Target, expected: &str, text: &str) -> Result<Receipt> {
        insert(t, expected, text)
    }
    async fn undo(&self, r: &Receipt) -> Result<()> {
        if inspect(&r.target)?.selection != r.inserted {
            return Err(Failure::TargetChanged);
        }
        if !r.replaced.is_empty() {
            return insert(&r.target, &r.inserted, &r.replaced).map(|_| ());
        }
        let mut keys = [INPUT::default(); 2];
        for (i, key) in keys.iter_mut().enumerate() {
            key.r#type = INPUT_KEYBOARD;
            key.Anonymous.ki = KEYBDINPUT {
                wVk: VK_BACK,
                dwFlags: if i == 0 {
                    KEYBD_EVENT_FLAGS(0)
                } else {
                    KEYEVENTF_KEYUP
                },
                ..Default::default()
            }
        }
        if target()? != r.target {
            return Err(Failure::TargetChanged);
        }
        if unsafe { SendInput(&keys, std::mem::size_of::<INPUT>() as i32) } == 2 {
            Ok(())
        } else {
            Err(Failure::AccessDenied)
        }
    }
}

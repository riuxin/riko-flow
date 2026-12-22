use std::{cell::RefCell, sync::mpsc::SyncSender, time::Instant};
use windows::Win32::{
    Foundation::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Key {
    Chord,
    Interrupt,
}
pub type Edge = (Key, bool, Instant);
#[derive(Default)]
struct Keys {
    mods: u8,
    chord: bool,
}
impl Keys {
    fn update(&mut self, vk: u32, down: bool) -> Option<Key> {
        let bit = match vk {
            0xa2 | 0x11 => 1,
            0xa3 => 2,
            0x5b => 4,
            0x5c => 8,
            0xa0 | 0x10 => 16,
            0xa1 => 32,
            0xa4 | 0x12 => 64,
            0xa5 => 128,
            _ => 0,
        };
        if bit != 0 {
            let before = self.mods;
            if down {
                self.mods |= bit
            } else {
                self.mods &= !bit
            }
            if self.mods == before {
                return None;
            }
            let both = self.mods & 3 != 0 && self.mods & 12 != 0;
            if self.chord && !both {
                self.chord = false;
                return Some(Key::Chord);
            }
            if down && both && self.mods & 240 == 0 && (before & 3 == 0 || before & 12 == 0) {
                self.chord = true;
                return Some(Key::Chord);
            }
            if !down || bit <= 8 {
                return None;
            }
        }
        if down && self.chord {
            self.chord = false;
            return Some(Key::Interrupt);
        }
        None
    }
}
thread_local! {
static EVENTS:RefCell<Option<SyncSender<Edge>>>=const {RefCell::new(None)};
static KEYS:RefCell<Keys>=RefCell::new(Keys::default());
}
unsafe extern "system" fn keyboard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == 0 {
        let key = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if !key.flags.contains(LLKHF_INJECTED) {
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let event = KEYS.with(|keys| keys.borrow_mut().update(key.vkCode, down));
            if let Some(k) = event {
                let sent = EVENTS.with(|tx| {
                    tx.borrow()
                        .as_ref()
                        .is_some_and(|s| s.try_send((k, down, Instant::now())).is_ok())
                });

                if sent && k == Key::Chord && down && matches!(key.vkCode, 0x5b | 0x5c) {
                    // Mask a bare Windows key release without swallowing either modifier.
                    let mut mask = [INPUT::default(); 2];
                    for (i, item) in mask.iter_mut().enumerate() {
                        item.r#type = INPUT_KEYBOARD;
                        item.Anonymous.ki = KEYBDINPUT {
                            wVk: VIRTUAL_KEY(0xe8),
                            dwFlags: if i == 1 {
                                KEYEVENTF_KEYUP
                            } else {
                                KEYBD_EVENT_FLAGS(0)
                            },
                            ..Default::default()
                        };
                    }
                    SendInput(&mask, std::mem::size_of::<INPUT>() as i32);
                }
            }
        }
    }
    CallNextHookEx(None, code, w, l)
}
/// Sleeps until input or a hook call arrives for this thread, or the timeout passes.
pub fn wait(timeout: std::time::Duration) {
    unsafe {
        MsgWaitForMultipleObjectsEx(
            None,
            timeout.as_millis() as u32,
            QS_ALLINPUT,
            MWMO_INPUTAVAILABLE,
        );
    }
}
pub struct Hook(HHOOK);
impl Hook {
    pub fn attach(tx: SyncSender<Edge>) -> windows::core::Result<Self> {
        unsafe {
            let h = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(keyboard),
                Some(GetModuleHandleW(None)?.into()),
                0,
            )?;
            EVENTS.with(|x| x.replace(Some(tx)));
            Ok(Self(h))
        }
    }
    // Recover a missed key-up if Windows or another hook swallowed the event.
    pub fn reconcile(&self) {
        KEYS.with(|keys| {
            let mut state = keys.borrow_mut();
            if !state.chord {
                return;
            }
            let before = state.mods;
            for (vk, bit) in [
                (VK_LCONTROL, 1),
                (VK_RCONTROL, 2),
                (VK_LWIN, 4),
                (VK_RWIN, 8),
            ] {
                if unsafe { GetAsyncKeyState(vk.0 as i32) } >= 0 {
                    state.mods &= !bit;
                }
            }
            if before != state.mods && (state.mods & 3 == 0 || state.mods & 12 == 0) {
                let sent = EVENTS.with(|tx| {
                    tx.borrow()
                        .as_ref()
                        .is_some_and(|s| s.try_send((Key::Chord, false, Instant::now())).is_ok())
                });
                if sent {
                    state.chord = false;
                } else {
                    state.mods = before;
                }
            }
        });
    }
    pub fn pump(&self) {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWindowsHookEx(self.0);
        }
        EVENTS.with(|x| x.replace(None));
    }
}
pub fn configure(w: &tauri::WebviewWindow) -> tauri::Result<()> {
    unsafe {
        let h = HWND(w.hwnd()?.0);
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
        SetWindowLongPtrW(
            h,
            GWL_EXSTYLE,
            style | (WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW).0 as isize,
        );
    }
    w.set_ignore_cursor_events(true)?;
    if let Some(m) = w.primary_monitor()? {
        let size = w.outer_size()?;
        let p = m.position();
        let area = m.size();
        w.set_position(tauri::PhysicalPosition::new(
            p.x + (area.width as i32 - size.width as i32) / 2,
            p.y + area.height as i32 - size.height as i32 - (84. * m.scale_factor()) as i32,
        ))?;
    }
    Ok(())
}
pub fn hide(w: &tauri::WebviewWindow) -> Result<(), String> {
    let h = HWND(w.hwnd().map_err(|e| e.to_string())?.0);
    unsafe {
        SetWindowPos(
            h,
            None,
            0,
            0,
            0,
            0,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE | SWP_HIDEWINDOW,
        )
        .map_err(|e| e.to_string())?;
        if IsWindowVisible(h).as_bool() {
            return Err("Indicator failed to hide".into());
        }
    }
    Ok(())
}
pub fn show(w: &tauri::WebviewWindow) -> Result<(), String> {
    let h = HWND(w.hwnd().map_err(|e| e.to_string())?.0);
    unsafe {
        let before = GetForegroundWindow();
        let mask = (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST).0;
        let current = GetWindowLongPtrW(h, GWL_EXSTYLE);
        SetWindowLongPtrW(
            h,
            GWL_EXSTYLE,
            current | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0 as isize,
        );
        SetWindowPos(
            h,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
        )
        .map_err(|e| e.to_string())?;
        let actual = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        if actual & mask != mask {
            return Err(format!("HUD styles {actual:x}, required {mask:x}"));
        }
        if !IsWindowVisible(h).as_bool()
            || before != GetForegroundWindow()
            || GetForegroundWindow() == h
        {
            return Err("HUD focus check failed".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn either_order_and_side() {
        for (a, b) in [(0xa2, 0x5b), (0x5c, 0xa3), (0x5b, 0xa3), (0xa2, 0x5c)] {
            let mut k = Keys::default();
            assert_eq!(k.update(a, true), None);
            assert_eq!(k.update(b, true), Some(Key::Chord));
            assert_eq!(k.update(b, true), None);
            assert_eq!(k.update(a, false), Some(Key::Chord));
            assert_eq!(k.update(b, false), None);
        }
    }
    #[test]
    fn wait_sleeps_until_a_message_arrives() {
        use windows::Win32::System::Threading::GetCurrentThreadId;
        let limit = std::time::Duration::from_millis(400);
        let mut msg = MSG::default();
        // Creates this thread's message queue.
        let _ = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) };
        let idle = Instant::now();
        wait(limit);
        assert!(idle.elapsed() >= limit / 2);
        unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_APP, WPARAM(0), LPARAM(0)) }.unwrap();
        let woken = Instant::now();
        wait(limit);
        assert!(woken.elapsed() < limit / 2);
    }
    #[test]
    fn shortcuts() {
        let mut k = Keys::default();
        assert_eq!(k.update(0x77, true), None);
        assert_eq!(k.update(0x78, true), None);
        assert_eq!(k.update(0x78, false), None);
        k.update(0xa2, true);
        k.update(0x5b, true);
        assert_eq!(k.update(0x27, true), Some(Key::Interrupt));
        assert_eq!(k.update(0x5b, false), None);
        k.update(0xa0, true);
        assert_eq!(k.update(0x5b, true), None);
    }
}

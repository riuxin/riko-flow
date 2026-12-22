use super::*;
use crate::{Failure, Result};
use windows::Win32::{
    Foundation::*,
    System::{Com::*, Threading::*},
    UI::{Accessibility::*, WindowsAndMessaging::*},
};
pub struct Desktop;
pub fn target() -> Result<Target> {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() {
            return Err(Failure::AccessDenied);
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .map_err(|_| Failure::AccessDenied)?;
        let mut buf = [0u16; 2048];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            proc,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut n,
        );
        let _ = CloseHandle(proc);
        ok.map_err(|_| Failure::AccessDenied)?;
        let executable = String::from_utf16_lossy(&buf[..n as usize])
            .rsplit('\\')
            .next()
            .unwrap()
            .to_string();
        let len = GetWindowTextW(h, &mut buf);
        Ok(Target {
            window: h.0 as isize,
            pid,
            executable,
            title: String::from_utf16_lossy(&buf[..len as usize]),
        })
    }
}
pub fn inspect(t: &Target) -> Result<Surroundings> {
    if target()? != *t {
        return Err(Failure::TargetChanged);
    }
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(|_| Failure::AccessDenied)?;
        let r = (|| -> windows::core::Result<Option<Surroundings>> {
            let u: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let e = u.GetFocusedElement()?;
            if e.CurrentIsPassword()?.as_bool() {
                return Ok(None);
            }
            let mut s = Surroundings {
                before: String::new(),
                selection: String::new(),
                after: String::new(),
            };
            if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
                let ranges = p.GetSelection()?;
                if ranges.Length()? == 1 {
                    let range = ranges.GetElement(0)?;
                    s.selection = range.GetText(16385)?.to_string();
                    if s.selection.encode_utf16().count() > 16384 {
                        return Ok(None);
                    }
                    let _ = (|| -> windows::core::Result<()> {
                        let left = range.Clone()?;
                        left.MoveEndpointByRange(
                            TextPatternRangeEndpoint_End,
                            &range,
                            TextPatternRangeEndpoint_Start,
                        )?;
                        left.MoveEndpointByUnit(
                            TextPatternRangeEndpoint_Start,
                            TextUnit_Character,
                            -256,
                        )?;
                        s.before = left.GetText(256)?.to_string();
                        let right = range.Clone()?;
                        right.MoveEndpointByRange(
                            TextPatternRangeEndpoint_Start,
                            &range,
                            TextPatternRangeEndpoint_End,
                        )?;
                        right.MoveEndpointByUnit(
                            TextPatternRangeEndpoint_End,
                            TextUnit_Character,
                            128,
                        )?;
                        s.after = right.GetText(128)?.to_string();
                        Ok(())
                    })();
                }
            }
            Ok(Some(s))
        })();
        CoUninitialize();
        r.ok().flatten().ok_or(Failure::AccessDenied)
    }
}
#[async_trait::async_trait]
impl ContextReader for Desktop {
    async fn foreground(&self) -> Result<Target> {
        target()
    }
    async fn read(&self, t: &Target) -> Result<Surroundings> {
        let t = t.clone();
        std::thread::spawn(move || inspect(&t))
            .join()
            .map_err(|_| Failure::AccessDenied)?
    }
}

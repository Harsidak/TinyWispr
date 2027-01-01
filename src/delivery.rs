use super::*;
use windows::Win32::{System::Com::*, UI::Accessibility::*};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub window: HWND,
    pub focus: HWND,
    tid: u32,
    pid: u32,
    caret: Option<(i32, i32)>,
}
impl Target {
    pub fn same(&self, other: Self) -> bool {
        self.window == other.window
            && self.focus == other.focus
            && self.tid == other.tid
            && self.pid == other.pid
    }
    pub unsafe fn read() -> Option<Self> {
        let window = GetForegroundWindow();
        let mut pid = 0;
        let tid = GetWindowThreadProcessId(window, Some(&mut pid));
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if tid == 0
            || GetGUIThreadInfo(tid, &mut info).is_err()
            || info.hwndFocus.0 == 0
            || info.hwndActive != window
            || info.flags.0 & 0x1e != 0
        {
            return None;
        }
        let focus = info.hwndFocus;
        let caret = (info.hwndCaret.0 != 0).then_some((info.rcCaret.left, info.rcCaret.top));
        Some(Self {
            window,
            focus,
            tid,
            pid,
            caret,
        })
    }
}
pub struct Check {
    pub first: bool,
    pub token: u64,
    pub result: mpsc::Sender<bool>,
}
pub fn inspector(rx: mpsc::Receiver<Check>) {
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        let Ok(ui): windows::core::Result<IUIAutomation> =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        else {
            return;
        };
        let mut saved: Option<(u64, IUIAutomationElement)> = None;
        for req in rx {
            let valid = (|| -> windows::core::Result<bool> {
                let item = ui.GetFocusedElement()?;
                let ty = item.CurrentControlType()?;
                if item.CurrentIsPassword()?.as_bool()
                    || !item.CurrentIsEnabled()?.as_bool()
                    || !item.CurrentHasKeyboardFocus()?.as_bool()
                {
                    return Ok(false);
                }
                if ty != UIA_EditControlTypeId
                    && ty != UIA_DocumentControlTypeId
                    && ty != UIA_ComboBoxControlTypeId
                {
                    return Ok(false);
                }
                if let Ok(value) =
                    item.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                {
                    if value.CurrentIsReadOnly()?.as_bool() {
                        return Ok(false);
                    }
                }
                if req.first {
                    saved = Some((req.token, item));
                    Ok(true)
                } else if let Some((id, old)) = saved.take() {
                    Ok(id == req.token && ui.CompareElements(&old, &item)?.as_bool())
                } else {
                    Ok(false)
                }
            })()
            .unwrap_or(false);
            let _ = req.result.send(valid);
        }
    }
}
pub unsafe fn check(
    tx: &mpsc::Sender<Check>,
    token: u64,
    first: bool,
    target: Target,
) -> mpsc::Receiver<bool> {
    let (result, rx) = mpsc::channel();
    let mut class = [0u16; 128];
    let n = GetClassNameW(target.focus, &mut class);
    let name = String::from_utf16_lossy(&class[..n as usize]).to_lowercase();
    if name == "edit" || name.starts_with("richedit") {
        let mut mask = 0;
        let enabled = GetWindowLongW(target.focus, GWL_STYLE)
            & (ES_PASSWORD | ES_READONLY | WS_DISABLED.0 as i32)
            == 0;
        let answered = SendMessageTimeoutW(
            target.focus,
            0xd2,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            75,
            Some(&mut mask),
        )
        .0 != 0;
        let _ = result.send(enabled && answered && mask == 0);
    } else {
        let _ = tx.send(Check {
            token,
            first,
            result,
        });
    }
    rx
}
pub unsafe fn modifiers() -> bool {
    [16, 17, 18, 91, 92].iter().any(|v| down(*v))
}
unsafe fn selection(h: HWND) -> Option<usize> {
    let mut result = 0;
    if SendMessageTimeoutW(
        h,
        0xb0,
        WPARAM(0),
        LPARAM(0),
        SMTO_ABORTIFHUNG,
        60,
        Some(&mut result),
    )
    .0 == 0
        || result >= 0xffffffff
    {
        return None;
    }
    Some(result & 65535)
}
pub enum Outcome {
    Verified,
    Sent,
    Failed,
}
pub unsafe fn insert(target: Target, text: &str) -> Outcome {
    if text.is_empty()
        || text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\r' | '\n'))
        || text.encode_utf16().count() > 16000
    {
        return Outcome::Failed;
    }
    let mut class = [0u16; 128];
    let n = GetClassNameW(target.focus, &mut class);
    let class = String::from_utf16_lossy(&class[..n as usize]).to_lowercase();
    let edit = class == "edit" || class.starts_with("richedit");
    if text.contains(['\r', '\n'])
        && (!edit || GetWindowLongW(target.focus, GWL_STYLE) & ES_MULTILINE == 0)
    {
        return Outcome::Failed;
    }
    let data: Vec<u16> = text.encode_utf16().chain([0]).collect();
    if edit {
        let style = GetWindowLongW(target.focus, GWL_STYLE);
        if style & (ES_PASSWORD | ES_READONLY) != 0 {
            return Outcome::Failed;
        }
        let pos = selection(target.focus);
        if Target::read() != Some(target) || modifiers() || down(27) {
            return Outcome::Failed;
        }
        // EM_REPLACESEL is synchronous and preserves selection semantics and undo.
        if SendMessageTimeoutW(
            target.focus,
            0xc2,
            WPARAM(1),
            LPARAM(data.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            350,
            None,
        )
        .0 == 0
        {
            return Outcome::Failed;
        }
        return match (pos, selection(target.focus)) {
            (Some(a), Some(b)) if a + data.len() - 1 == b => Outcome::Verified,
            _ => Outcome::Sent,
        };
    }
    let mut events = Vec::with_capacity(data.len() * 2);
    for &unit in &data[..data.len() - 1] {
        for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
            events.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: unit,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            })
        }
    }
    if Target::read() != Some(target) || modifiers() || down(27) {
        return Outcome::Failed;
    }
    if SendInput(&events, size_of::<INPUT>() as i32) as usize == events.len() {
        Outcome::Sent
    } else {
        Outcome::Failed
    }
}

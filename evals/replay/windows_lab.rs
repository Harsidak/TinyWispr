//! Disposable native controls only. No access to user documents or clipboard data.
#![allow(unsafe_op_in_unsafe_fn, unused_must_use)]
use super::*;
use std::{sync::mpsc, time::Duration};
use windows::{
    Win32::{
        Foundation::*,
        System::{DataExchange::GetClipboardSequenceNumber, LibraryLoader::LoadLibraryW},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};
#[path = "../../src/delivery.rs"]
mod delivery;
fn down(key: i32) -> bool {
    unsafe { GetAsyncKeyState(key) < 0 }
}
struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
unsafe fn create(
    class: PCWSTR,
    style: WINDOW_STYLE,
    parent: Option<HWND>,
) -> Result<Window, String> {
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        class,
        w!("TinyWispr • delivery test"),
        style,
        80,
        80,
        550,
        160,
        parent.unwrap_or_default(),
        None,
        None,
        None,
    );
    if hwnd.0 == 0 {
        return Err("could not create native control".into());
    }
    Ok(Window(hwnd))
}
unsafe fn read(h: HWND) -> String {
    let mut buf = vec![0u16; 17000];
    let n = GetWindowTextW(h, &mut buf);
    String::from_utf16_lossy(&buf[..n as usize])
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}
#[derive(Serialize)]
struct Probe {
    id: String,
    group: String,
    passed: bool,
    document_ok: bool,
    clipboard_ok: bool,
    guard_ok: bool,
    elapsed_us: u128,
}
unsafe fn probe(parent: HWND, rich: bool, kind: &str) -> Result<Probe, String> {
    let group = if rich { "RichEdit" } else { "Edit" };
    let style = match kind {
        "readonly" => ES_READONLY,
        "password" => ES_PASSWORD,
        "multiline" => ES_MULTILINE,
        _ => 0,
    };
    let field = create(
        if rich { w!("RICHEDIT50W") } else { w!("EDIT") },
        WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style as u32),
        Some(parent),
    )?;
    let h = field.0;
    SetWindowTextW(h, w!("A old Z")).map_err(|_| "could not initialize field")?;
    SetFocus(h);
    SendMessageW(h, 0xb1, WPARAM(2), LPARAM(5));
    let target = delivery::Target::read()
        .filter(|t| t.window == parent && t.focus == h)
        .ok_or_else(|| {
            format!("Lost test focus in {group} {kind}. Retry on an unlocked desktop")
        })?;
    let sequence = GetClipboardSequenceNumber();
    let (tx, _rx) = mpsc::channel();
    let allowed = delivery::check(&tx, 1, true, target)
        .recv_timeout(Duration::from_millis(200))
        .map_err(|_| "native preflight timed out")?;
    let payload = match kind {
        "unicode" => "नमस्ते • ਪੰਜਾਬੀ 😀",
        "multiline" | "singleline" => "one\r\ntwo",
        "control" => "a\tb",
        "empty" => "",
        "oversize" => &"x".repeat(16001),
        _ => "new",
    };
    let refuse = matches!(
        kind,
        "readonly" | "password" | "focus" | "singleline" | "control" | "empty" | "oversize"
    );
    if kind == "focus" {
        SetFocus(parent);
    }
    let start = Instant::now();
    let outcome = if allowed {
        delivery::insert(target, payload)
    } else {
        delivery::Outcome::Failed
    };
    let observed = read(h);
    let elapsed_us = start.elapsed().as_micros();
    let clipboard_ok = GetClipboardSequenceNumber() == sequence;
    let document_ok = observed
        == if refuse {
            "A old Z".into()
        } else {
            format!("A {} Z", payload.replace("\r\n", "\n"))
        };
    let guard_ok = matches!(outcome, delivery::Outcome::Failed) == refuse
        && allowed != matches!(kind, "readonly" | "password");
    Ok(Probe {
        id: format!("{group}-{kind}"),
        group: group.into(),
        passed: document_ok && clipboard_ok && guard_ok,
        clipboard_ok,
        document_ok,
        guard_ok,
        elapsed_us,
    })
}
pub fn run() -> Result<bool, String> {
    unsafe {
        let _module = LoadLibraryW(w!("Msftedit.dll")).map_err(|_| "RichEdit unavailable")?;
        let parent = create(w!("STATIC"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, None)?;
        SetForegroundWindow(parent.0);
        let deadline = Instant::now() + Duration::from_secs(25);
        while GetForegroundWindow() != parent.0 {
            if !IsWindow(parent.0).as_bool() || Instant::now() >= deadline {
                return Err("Click the TinyWispr delivery test window within 25 seconds".into());
            }
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let mut cases = vec![];
        for rich in [false, true] {
            for kind in [
                "selection",
                "unicode",
                "multiline",
                "readonly",
                "password",
                "focus",
                "singleline",
                "control",
                "empty",
                "oversize",
            ] {
                cases.push(probe(parent.0, rich, kind)?);
            }
        }
        let pass = cases.iter().all(|r| r.passed);
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({"schema":"windows-1","cases":cases}))
                .unwrap()
        );
        Ok(pass)
    }
}

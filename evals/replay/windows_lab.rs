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

// End-to-end desktop smoke test. Restrict every write to the exact scratch
// document and the same native editor. Never send a global keystroke.
unsafe fn text_of_editor(h: HWND) -> Option<String> {
    let mut text = [0u16; 256];
    let mut n = 0;
    if SendMessageTimeoutW(
        h,
        WM_GETTEXT,
        WPARAM(text.len()),
        LPARAM(text.as_mut_ptr() as isize),
        SMTO_ABORTIFHUNG,
        500,
        Some(&mut n),
    )
    .0 == 0
        || n >= text.len()
    {
        return None;
    }
    Some(String::from_utf16_lossy(&text[..n]))
}
unsafe fn class_of(h: HWND) -> String {
    let mut name = [0u16; 120];
    let n = GetClassNameW(h, &mut name);
    String::from_utf16_lossy(&name[..n as usize]).to_ascii_lowercase()
}
unsafe fn notepad_probe(token: &str) -> Result<Probe, String> {
    let deadline = Instant::now() + Duration::from_secs(25);
    let (tx, _rx) = mpsc::channel();
    let target = loop {
        if let Some(t) = delivery::Target::read() {
            let class = class_of(t.focus);
            if class_of(t.window) == "notepad"
                && read(t.window).contains(token)
                && (class == "edit" || class.starts_with("richedit"))
                && text_of_editor(t.focus).as_deref() == Some(token)
            {
                break t;
            }
        }
        if Instant::now() >= deadline {
            return Err("No focused scratch document. Check the Notepad test window.".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let focus = target.focus;
    if !delivery::check(&tx, 1, true, target)
        .recv_timeout(Duration::from_millis(500))
        .unwrap_or(false)
    {
        return Err("Notepad preflight refused".into());
    }
    let before = GetClipboardSequenceNumber();
    // The caret may be at either edge after the document loads. Select the
    // full known marker, then reacquire the target after selection changes.
    if text_of_editor(focus).as_deref() != Some(token) {
        return Err("scratch document changed".into());
    }
    SendMessageTimeoutW(
        focus,
        0xb1,
        WPARAM(0),
        LPARAM(token.len() as isize),
        SMTO_ABORTIFHUNG,
        500,
        None,
    );
    let mut sel = 0usize;
    SendMessageTimeoutW(
        focus,
        0xb0,
        WPARAM(0),
        LPARAM(0),
        SMTO_ABORTIFHUNG,
        500,
        Some(&mut sel),
    );
    let current = delivery::Target::read()
        .filter(|t| t.same(target))
        .ok_or("Notepad focus changed")?;
    if sel != token.len() << 16
        || text_of_editor(focus).as_deref() != Some(token)
        || !read(target.window).contains(token)
    {
        return Err("scratch selection changed".into());
    }
    let payload = "TinyWispr • test 42";
    let start = Instant::now();
    let outcome = delivery::insert(current, payload);
    let document_ok = text_of_editor(focus).as_deref() == Some(payload);
    let elapsed_us = start.elapsed().as_micros();
    let guard_ok = !matches!(outcome, delivery::Outcome::Failed);
    if document_ok
        && delivery::Target::read().is_some_and(|t| t.same(target))
        && read(target.window).contains(token)
    {
        SendMessageTimeoutW(
            focus,
            WM_UNDO,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            500,
            None,
        );
    }
    let restored = text_of_editor(focus).as_deref() == Some(token);
    let clipboard_ok = before == GetClipboardSequenceNumber();
    if restored
        && delivery::Target::read().is_some_and(|t| t.same(target))
        && read(target.window).contains(token)
    {
        PostMessageW(target.window, WM_CLOSE, WPARAM(0), LPARAM(0))
            .map_err(|_| "cannot close test document")?;
    }
    Ok(Probe {
        id: "Notepad-replace-undo".into(),
        group: "Notepad".into(),
        passed: guard_ok && document_ok && restored && clipboard_ok,
        document_ok: document_ok && restored,
        guard_ok,
        clipboard_ok,
        elapsed_us,
    })
}
pub fn notepad() -> Result<bool, String> {
    use std::io::Write;
    if unsafe { FindWindowW(w!("Notepad"), None) }.0 != 0 {
        return Err("Notepad is already open. Leave the existing window untouched.".into());
    }
    let token = format!(
        "TinyWisprProbe-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let path = std::env::temp_dir().join(format!("{token}.txt"));
    let mut file = fs::File::create_new(&path).map_err(|_| "cannot create scratch file")?;
    file.write_all(token.as_bytes())
        .map_err(|_| "scratch write failed")?;
    drop(file);
    let exe = std::path::PathBuf::from(
        std::env::var_os("SystemRoot").ok_or("Windows directory unavailable")?,
    )
    .join("System32/notepad.exe");
    let result = std::process::Command::new(exe)
        .arg(&path)
        .spawn()
        .map_err(|_| String::from("Notepad unavailable"))
        .and_then(|_child| unsafe { notepad_probe(&token) });
    if fs::read(&path).ok().as_deref() == Some(token.as_bytes()) {
        let _ = fs::remove_file(&path);
    }
    let probe = result?;
    let passed = probe.passed;
    println!(
        "{}",
        serde_json::json!({"schema":"windows-1","cases":[probe]})
    );
    Ok(passed)
}

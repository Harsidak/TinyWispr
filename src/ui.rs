use super::*;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use windows::Win32::{
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, RemoteDesktop::*},
};
pub static ACTION: AtomicUsize = AtomicUsize::new(0);
pub static LOCK: AtomicUsize = AtomicUsize::new(0);
static METER: AtomicUsize = AtomicUsize::new(0);
static COLOR: AtomicUsize = AtomicUsize::new(0);
static FONT: AtomicUsize = AtomicUsize::new(0);
unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            if matches!(w.0, 1 | 2 | 3 | 4 | 6 | 8) {
                ACTION.store(w.0, Relaxed)
            }
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE if w.0 == WTS_SESSION_LOCK as usize => {
            LOCK.store(1, Relaxed);
            LRESULT(0)
        }
        WM_POWERBROADCAST if w.0 == PBT_APMSUSPEND as usize => {
            LOCK.store(1, Relaxed);
            LRESULT(1)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}
unsafe extern "system" fn overlay(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let mut rect = RECT::default();
            let _ = GetClientRect(h, &mut rect);
            let bg = CreateSolidBrush(COLORREF(0x28221d));
            FillRect(dc, &rect, bg);
            let _ = DeleteObject(bg);
            let color = COLOR.load(Relaxed);
            let brush = CreateSolidBrush(COLORREF([0xbde45c, 0x52aafa, 0x8376ff][color]));
            for i in 0..5i32 {
                let height = if i == 2 { 6 } else { 3 }
                    + ((METER.load(Relaxed) as i32) * (3 - (i - 2).abs())) / 4;
                let x = 18 + i * 5;
                FillRect(
                    dc,
                    &RECT {
                        left: x,
                        top: 24 - height,
                        right: x + 3,
                        bottom: 24 + height,
                    },
                    brush,
                );
            }
            let _ = DeleteObject(brush);
            let old = SelectObject(dc, HFONT(FONT.load(Relaxed) as isize));
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0xffffff));
            let mut buf = [0u16; 160];
            let n = GetWindowTextW(h, &mut buf);
            rect.left = 56;
            rect.right -= 10;
            DrawTextW(
                dc,
                &mut buf[..n as usize],
                &mut rect,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            SelectObject(dc, old);
            let _ = EndPaint(h, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}
unsafe fn font(size: i32, weight: i32) -> HFONT {
    CreateFontW(
        -size,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        w!("Segoe UI"),
    )
}
pub struct Ui {
    pub main: HWND,
    pub list: HWND,

    pub popup: HWND,
    pub editor: HWND,
    pub shown: String,
    pub until: Option<Instant>,
    pub editing: bool,
}
impl Ui {
    pub unsafe fn new(test: bool) -> Self {
        let inst = HINSTANCE(GetModuleHandleW(None).unwrap().0);
        for (name, callback) in [
            (
                w!("TinyWisprEngineV6"),
                Some(proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT),
            ),
            (w!("TinyWisprOverlay"), Some(overlay)),
        ] {
            let class = WNDCLASSW {
                hInstance: inst,
                lpfnWndProc: callback,
                lpszClassName: name,
                hbrBackground: HBRUSH(6),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                ..Default::default()
            };
            RegisterClassW(&class);
        }
        let main = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("TinyWisprEngineV6"),
            w!("TinyWispr  /  Offline dictation"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            620,
            if test { 524 } else { 455 },
            None,
            None,
            inst,
            None,
        );
        let _ = WTSRegisterSessionNotification(main, NOTIFY_FOR_THIS_SESSION);
        let popup = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_TRANSPARENT,
            w!("TinyWisprOverlay"),
            w!(""),
            WS_POPUP,
            0,
            0,
            336,
            48,
            None,
            None,
            inst,
            None,
        );
        SetWindowRgn(popup, CreateRoundRectRgn(0, 0, 337, 49, 48, 48), true);
        FONT.store(font(17, 600).0 as usize, Relaxed);
        let make = |style| {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                w!(""),
                WS_CHILD | WS_VISIBLE | WS_BORDER | WINDOW_STYLE(style),
                20,
                20,
                460,
                120,
                main,
                None,
                inst,
                None,
            )
        };
        let editor = if test {
            make((ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL) as u32)
        } else {
            HWND(0)
        };
        let list = if test { make(0) } else { HWND(0) };
        Self {
            main,
            list,
            popup,
            editor,
            shown: String::new(),
            until: None,
            editing: false,
        }
    }
    pub unsafe fn refresh(&self, _: &[String]) {
        desktop::REV.fetch_add(1, Relaxed);
    }
    pub unsafe fn show(&mut self, s: &str, color: usize, level: usize) {
        self.until = None;
        let changed = self.shown != s;
        if changed {
            self.shown = s.to_owned();
            COLOR.store(color, Relaxed);
            let _ = SetWindowTextW(self.popup, PCWSTR(wide(s).as_ptr()));
            let mut mon = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let _ = GetMonitorInfoW(
                MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST),
                &mut mon,
            );
            let r = mon.rcWork;
            let _ = SetWindowPos(
                self.popup,
                HWND_TOPMOST,
                (r.left + r.right - 336) / 2,
                r.bottom - 100,
                336,
                48,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        if METER.swap(level, Relaxed) != level || changed {
            let _ = InvalidateRect(self.popup, None, false);
        }
    }
    pub unsafe fn flash(&mut self, s: &str, error: bool) {
        self.show(s, if error { 2 } else { 0 }, 0);

        self.until = Some(Instant::now() + Duration::from_millis(if error { 3200 } else { 950 }))
    }
    pub unsafe fn hide(&mut self) {
        let _ = ShowWindow(self.popup, SW_HIDE);
        self.shown.clear();
        self.until = None
    }
}

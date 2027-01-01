use super::*;
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
thread_local! {static PREVIOUS:RefCell<Option<Receipt>>=const{RefCell::new(None)};}
struct Receipt {
    target: Target,
    at: Instant,
    from: usize,
    to: usize,
    len: usize,
    hash: [u8; 32],
}
pub fn forget() {
    PREVIOUS.with(|r| *r.borrow_mut() = None)
}
pub unsafe fn expire() {
    PREVIOUS.with(|r| {
        let mut r = r.borrow_mut();
        if r.as_ref().is_some_and(|x| {
            x.at.elapsed().as_secs() > 90 || Target::read() != Some(x.target) || down(1) || down(2)
        }) {
            *r = None
        }
    })
}
unsafe fn message(h: HWND, m: u32, w: usize, l: isize) -> Option<usize> {
    let mut v = 0;
    (SendMessageTimeoutW(
        h,
        m,
        WPARAM(w),
        LPARAM(l),
        SMTO_ABORTIFHUNG,
        150,
        Some(&mut v),
    )
    .0 != 0)
        .then_some(v)
}
unsafe fn caret(h: HWND) -> Option<usize> {
    let value = message(h, 0xb0, 0, 0)?;
    (value < 0xffffffff && value >> 16 == value & 65535).then_some(value & 65535)
}
unsafe fn native(h: HWND) -> bool {
    let mut class = [0u16; 128];
    let n = GetClassNameW(h, &mut class);
    let name = String::from_utf16_lossy(&class[..n as usize]).to_lowercase();
    (name == "edit" || name.starts_with("richedit"))
        && (GetWindowLongW(h, GWL_STYLE) & (ES_READONLY | ES_PASSWORD) == 0)
        && message(h, 0xd2, 0, 0) == Some(0)
}
// Only check text when explicitly asked to undo. Retain a digest of the
// insertion, not the destination document.
unsafe fn fingerprint(h: HWND, r: &Receipt) -> Option<[u8; 32]> {
    if !native(h) {
        return None;
    }
    let len = message(h, WM_GETTEXTLENGTH, 0, 0)?;
    if len != r.len || r.to > 32000 {
        return None;
    }
    let mut text = vec![0u16; r.to + 1];
    let n = message(h, WM_GETTEXT, text.len(), text.as_mut_ptr() as isize)?;
    if n != r.to {
        return None;
    }
    let mut hash = Sha256::new();
    for c in &text[r.from..n] {
        hash.update(c.to_le_bytes())
    }
    text.fill(0);
    Some(hash.finalize().into())
}
unsafe fn undo(target: Target) -> bool {
    let Some(r) = PREVIOUS.with(|p| p.borrow_mut().take()) else {
        return false;
    };
    let h = target.focus;
    if r.target != target
        || r.at.elapsed().as_secs() > 90
        || fingerprint(h, &r) != Some(r.hash)
        || caret(h) != Some(r.to)
        || Target::read() != Some(target)
        || down(27)
        || delivery::modifiers()
    {
        return false;
    }
    if message(h, 0xb1, r.from, r.to as isize).is_none() {
        return false;
    }
    if message(h, 0xb0, 0, 0) != Some(r.from | (r.to << 16))
        || Target::read().is_none_or(|a| !a.same(target))
        || down(27)
    {
        return false;
    }
    message(h, 0xc2, 1, w!("").as_ptr() as isize).is_some() && caret(h) == Some(r.from)
}
unsafe fn enter(target: Target) -> bool {
    let pair = [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP].map(|flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_RETURN,
                dwFlags: flags,
                ..Default::default()
            },
        },
    });
    if delivery::modifiers() || down(27) || down(13) || Target::read() != Some(target) {
        return false;
    }
    SendInput(&pair, size_of::<INPUT>() as i32) == 2
}
pub unsafe fn perform(target: Target, plan: &commands::Plan) -> (&'static str, bool) {
    if plan.undo_previous {
        return if undo(target) {
            ("Undone", false)
        } else {
            ("No verified insertion to undo", true)
        };
    }
    if plan.blocked {
        return ("Enter blocked · check history", true);
    }
    if plan.text.is_empty() {
        if plan.enter {
            forget();
            return if enter(target) {
                ("Enter sent", false)
            } else {
                ("Enter blocked", true)
            };
        }
        return ("Draft cleared", false);
    }
    forget();
    let from = if native(target.focus) {
        caret(target.focus)
    } else {
        None
    };
    match delivery::insert(target, &plan.text) {
        Outcome::Verified => {
            if let Some(after) = Target::read().filter(|a| a.same(target)) {
                if plan.enter {
                    return if enter(after) {
                        ("Enter sent", false)
                    } else {
                        ("Inserted · Enter blocked", true)
                    };
                }
                if let (Some(a), Some(b)) = (from, caret(target.focus)) {
                    if b == a + plan.text.encode_utf16().count() {
                        if let Some(len) = message(target.focus, WM_GETTEXTLENGTH, 0, 0) {
                            let hash = Sha256::digest(
                                plan.text
                                    .encode_utf16()
                                    .flat_map(u16::to_le_bytes)
                                    .collect::<Vec<_>>(),
                            )
                            .into();
                            PREVIOUS.with(|p| {
                                *p.borrow_mut() = Some(Receipt {
                                    target: after,
                                    from: a,
                                    to: b,
                                    at: Instant::now(),
                                    len,
                                    hash,
                                })
                            });
                        }
                    }
                }
            }
            if plan.enter {
                ("Inserted · Enter blocked", true)
            } else {
                ("Inserted", false)
            }
        }
        Outcome::Sent => {
            if plan.enter {
                ("Check text · Enter blocked", true)
            } else {
                ("Check insertion · in history", false)
            }
        }
        Outcome::Failed if plan.text.trim().is_empty() => ("Use a multiline text field", true),
        Outcome::Failed => ("Couldn’t insert · see history", true),
    }
}

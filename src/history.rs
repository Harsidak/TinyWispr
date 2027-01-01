use super::*;
use std::{fs, path::PathBuf};
use windows::Win32::{
    Security::Cryptography::*,
    System::{DataExchange::*, Memory::*},
};
pub fn protect(data: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    unsafe {
        let src = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut _,
        };
        let mut dst = CRYPT_INTEGER_BLOB::default();
        if encrypt {
            CryptProtectData(
                &src,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut dst,
            )
            .ok()?
        } else {
            CryptUnprotectData(
                &src,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut dst,
            )
            .ok()?
        }
        let bytes = std::slice::from_raw_parts(dst.pbData, dst.cbData as usize).to_vec();
        LocalFree(HLOCAL(dst.pbData.cast()));
        Some(bytes)
    }
}
pub struct History {
    path: Option<PathBuf>,
    pub items: Vec<String>,
    pub durable: bool,
}
impl History {
    pub fn load(path: Option<PathBuf>) -> Self {
        let mut items = vec![];
        let mut durable = true;
        if let Some(p) = &path {
            if p.exists() {
                match fs::read(p)
                    .ok()
                    .and_then(|b| protect(&b, false))
                    .and_then(|b| String::from_utf8(b).ok())
                {
                    Some(s) => {
                        items = s
                            .split('\0')
                            .filter(|s| !s.is_empty())
                            .take(50)
                            .map(str::to_owned)
                            .collect()
                    }
                    None => durable = false,
                }
            }
        }
        Self {
            path,
            items,
            durable,
        }
    }
    pub fn add(&mut self, t: &str) {
        self.items.insert(0, t.replace('\0', ""));
        self.items.truncate(50);
        self.persist()
    }
    pub fn persist(&mut self) {
        if let Some(p) = &self.path {
            if self.durable {
                let temp = p.with_extension("partial");
                self.durable = protect(self.items.join("\0").as_bytes(), true).is_some_and(|b| {
                    fs::write(&temp, b)
                        .and_then(|_| fs::rename(&temp, p))
                        .is_ok()
                });
            }
        }
    }
    pub fn clear(&mut self) -> bool {
        if let Some(p) = &self.path {
            for f in [p.clone(), p.with_extension("partial")] {
                if f.exists() && fs::remove_file(f).is_err() {
                    return false;
                }
            }
        }
        self.items.clear();
        self.durable = true;
        true
    }
}
// Only an explicit click on Copy opens the clipboard.
pub unsafe fn copy(hwnd: HWND, text: &str) -> bool {
    let units = wide(text);
    let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2) else {
        return false;
    };
    let ptr = GlobalLock(mem);
    if ptr.is_null() {
        let _ = GlobalFree(mem);
        return false;
    }
    std::ptr::copy_nonoverlapping(units.as_ptr(), ptr.cast(), units.len());
    let _ = GlobalUnlock(mem);
    if OpenClipboard(hwnd).is_err() {
        let _ = GlobalFree(mem);
        return false;
    }
    let ok = EmptyClipboard().is_ok() && SetClipboardData(13, HANDLE(mem.0 as isize)).is_ok();
    let _ = CloseClipboard();
    if !ok {
        let _ = GlobalFree(mem);
    }
    ok
}
#[test]
fn roundtrip() {
    let input = "one\0two".as_bytes();
    assert_eq!(
        protect(&protect(input, true).unwrap(), false).unwrap(),
        input
    )
}

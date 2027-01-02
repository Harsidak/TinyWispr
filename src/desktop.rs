use super::*;
use cpal::traits::{DeviceTrait, HostTrait};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        OnceLock, RwLock,
        atomic::{AtomicBool, AtomicU32, AtomicU64},
    },
};
use tauri::{
    Manager,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use winreg::{RegKey, enums::*};
pub static KEY: AtomicU32 = AtomicU32::new(119);
pub static REV: AtomicU64 = AtomicU64::new(0);
pub static ACTIVE: AtomicBool = AtomicBool::new(false);
static MIC: OnceLock<RwLock<String>> = OnceLock::new();
static STOP: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
pub fn shutting_down() -> bool {
    STOP.load(Relaxed)
}
pub fn cancelled() -> bool {
    CANCEL.swap(false, Relaxed)
}
fn microphone() -> &'static RwLock<String> {
    MIC.get_or_init(|| RwLock::new(String::new()))
}
pub fn device() -> Option<cpal::Device> {
    let name = microphone().read().ok()?.clone();
    let host = cpal::default_host();
    if name.is_empty() {
        host.default_input_device()
    } else {
        let mut found = host
            .input_devices()
            .ok()?
            .filter(|d| d.name().ok().as_deref() == Some(&name));
        let first = found.next()?;
        found.next().is_none().then_some(first)
    }
}
fn inputs() -> Result<Value, String> {
    let h = cpal::default_host();
    let default = h.default_input_device().and_then(|d| d.name().ok());
    let list = h
        .input_devices()
        .map_err(|e| e.to_string())?
        .filter_map(|d| d.name().ok())
        .collect::<Vec<_>>();
    Ok(json!({"devices":list,"default":default}))
}
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
fn startup() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN)
        .and_then(|key| key.get_value::<String, _>("TinyWispr"))
        .is_ok()
}
fn write_run(on: bool, path: &str) -> std::io::Result<()> {
    let reg = RegKey::predef(HKEY_CURRENT_USER).create_subkey(path)?.0;
    if on {
        reg.set_value(
            "TinyWispr",
            &format!("\"{}\" --background", std::env::current_exe()?.display()),
        )
    } else {
        match reg.delete_value("TinyWispr") {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            x => x,
        }
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Config {
    pub key: u32,
    pub mods: u32,
    pub mic: String,
    pub startup: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            key: 119,
            mods: 0,
            mic: String::new(),
            startup: false,
        }
    }
}
impl Config {
    fn validate(&self) -> Result<(), String> {
        let function = (112..=135).contains(&self.key) && self.key != 123;
        let chord =
            ((65..=90).contains(&self.key) || (48..=57).contains(&self.key) || self.key == 32)
                && self.mods & 3 != 0;
        if self.mods > 7 || !(function || chord) {
            return Err(
                "Use a function key except F12, or Ctrl/Alt with a letter, digit or Space.".into(),
            );
        }
        if self.mic.len() > 1000 {
            return Err("Invalid input device".into());
        }
        Ok(())
    }
    unsafe fn bind(&self, window: HWND, id: i32) -> Result<(), String> {
        self.validate()?;
        RegisterHotKey(
            window,
            id,
            MOD_NOREPEAT | HOT_KEY_MODIFIERS(self.mods),
            self.key,
        )
        .map_err(|_| "Shortcut already in use. Choose another shortcut.".into())
    }
    fn activate(&self) {
        KEY.store(self.key, Relaxed);
        *microphone().write().unwrap() = self.mic.clone();
    }
}
pub struct Request {
    op: String,
    arg: Value,
    response: mpsc::SyncSender<Result<Value, String>>,
}
#[tauri::command]
async fn control(
    op: String,
    arg: Value,
    tx: tauri::State<'_, mpsc::Sender<Request>>,
) -> Result<Value, String> {
    let sender = tx.inner().clone();
    if op == "status" {
        return Ok(json!({"rev":REV.load(Relaxed),"busy":ACTIVE.load(Relaxed)}));
    }
    tauri::async_runtime::spawn_blocking(move || {
        if op == "inputs" {
            return inputs();
        }
        let (response, rx) = mpsc::sync_channel(1);
        sender
            .send(Request { op, arg, response })
            .map_err(|_| "The dictation engine stopped. Restart TinyWispr.".to_string())?;
        rx.recv_timeout(Duration::from_secs(15))
            .map_err(|_| "TinyWispr is still starting. Please try again.".to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}
pub struct State {
    settings: Config,
    pub binding: i32,
    root: PathBuf,
    learned: Option<dictionary::Undo>,
    pub warning: String,
}
impl State {
    pub unsafe fn open(root: &Path, h: HWND, test: bool) -> Self {
        let p = root.join("settings.json");
        let mut warning = String::new();
        let mut settings = if test || !p.exists() {
            Config::default()
        } else {
            fs::read(&p)
                .ok()
                .and_then(|b| serde_json::from_slice::<Config>(&b).ok())
                .unwrap_or_else(|| {
                    warning = "Settings could not be read. Defaults loaded.".into();
                    Config::default()
                })
        };
        settings.startup = startup();
        let binding = match settings.bind(h, 1) {
            Ok(_) => 1,
            Err(e) => {
                warning = e;
                0
            }
        };
        settings.activate();
        Self {
            settings,
            binding,
            root: root.into(),
            learned: None,
            warning,
        }
    }
    unsafe fn save(&mut self, next: Config, h: HWND) -> Result<(), String> {
        next.validate()?;
        let previous = self.settings.clone();
        if next.mic != previous.mic
            && !next.mic.is_empty()
            && inputs()?["devices"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|v| **v == next.mic)
                .count()
                != 1
        {
            return Err("Microphone unavailable. Refresh the device list.".into());
        }
        let rebind = self.binding == 0 || previous.key != next.key || previous.mods != next.mods;
        let id = if self.binding == 1 { 3 } else { 1 };
        if rebind {
            next.bind(h, id)?;
        }
        let tmp = self.root.join("settings.tmp");
        let persist = (|| -> std::io::Result<()> {
            fs::write(&tmp, serde_json::to_vec_pretty(&next)?)?;
            if next.startup != previous.startup {
                write_run(next.startup, RUN)?
            }
            if let Err(e) = fs::rename(&tmp, self.root.join("settings.json")) {
                if next.startup != previous.startup {
                    let _ = write_run(previous.startup, RUN);
                }
                return Err(e);
            }
            Ok(())
        })();
        if let Err(e) = persist {
            if rebind {
                let _ = UnregisterHotKey(h, id);
            }
            return Err(format!("Could not save settings. {e}"));
        }
        if rebind {
            if self.binding != 0 {
                let _ = UnregisterHotKey(h, self.binding);
            }
            self.binding = id;
        }
        next.activate();
        self.settings = next;
        self.warning.clear();
        Ok(())
    }
    pub unsafe fn handle(&mut self, r: Request, ui: &Ui, hist: &mut history::History, busy: bool) {
        let data = r.arg;
        let result = (|| -> Result<Value, String> {
            if r.op == "settings" {
                self.settings.startup = startup();
                return Ok(
                    json!({"config":self.settings,"warning":self.warning,"bound":self.binding!=0,"durable":hist.durable}),
                );
            }
            if r.op == "history" {
                return Ok(
                    json!({"undoLearn":self.learned.is_some(),"items":hist.items,"revision":REV.load(Relaxed),"durable":hist.durable}),
                );
            }
            if r.op == "words" {
                return Ok(json!(personal::rules().source));
            }
            if busy {
                return Err("Finish or cancel dictation before changing anything.".into());
            }
            let selected = || -> Result<usize, String> {
                if data["rev"].as_u64() != Some(REV.load(Relaxed)) {
                    return Err("History changed. Reopen this entry.".into());
                }
                data["index"]
                    .as_u64()
                    .map(|n| n as usize)
                    .filter(|&i| i < hist.items.len())
                    .ok_or("Select a dictation first.".to_owned())
            };
            match r.op.as_str() {
                "save" => self.save(
                    serde_json::from_value(data.clone())
                        .map_err(|_| "Invalid shortcut or microphone")?,
                    ui.main,
                )?,
                "copy" => {
                    let i = selected()?;
                    if !history::copy(ui.main, &hist.items[i]) {
                        return Err("Clipboard busy. Try again.".into());
                    }
                }
                "clear" => {
                    if data["rev"].as_u64() != Some(REV.load(Relaxed)) {
                        return Err("History changed. Review it before clearing.".into());
                    }
                    if !hist.clear() {
                        return Err("Could not clear local history.".into());
                    }
                    actions::forget();
                    ui.refresh(&hist.items)
                }
                "change" => {
                    let i = selected()?;
                    let text = data["text"].as_str().ok_or("Missing text")?;
                    if text.trim().is_empty() || text.contains('\0') || text.len() > 100000 {
                        return Err("Enter corrected text.".into());
                    }
                    let change = dictionary::suggest(&hist.items[i], text);
                    if data["preview"] == true {
                        return Ok(json!(change));
                    }
                    if data["learn"] == true {
                        let (a, b) = change
                            .ok_or("Suggestion no longer available. Reopen the correction.")?;
                        self.learned = Some(dictionary::learn(
                            &self.root.join("dictionary.json"),
                            &a,
                            &b,
                        )?);
                    }
                    hist.items[i] = text.to_owned();
                    hist.persist();
                    ui.refresh(&hist.items);
                    if !hist.durable {
                        return Err("Edited in memory. Could not save history.".into());
                    }
                }
                "undoLearn" => {
                    self.learned
                        .as_ref()
                        .ok_or("No dictionary change to undo.")?
                        .restore(&self.root.join("dictionary.json"))?;
                    self.learned = None;
                }
                "saveWords" => personal::save(
                    &self.root.join("personal.dpapi"),
                    data["text"].as_str().ok_or("Missing words")?,
                )?,
                "dictionary" => {
                    std::process::Command::new("notepad.exe")
                        .arg(self.root.join("dictionary.json"))
                        .spawn()
                        .map_err(|e| e.to_string())?;
                }
                "reload" => {
                    dictionary::load(&self.root.join("dictionary.json"))?;
                    self.learned = None;
                }
                _ => return Err("Unknown action".into()),
            }
            Ok(json!(true))
        })();
        let _ = r.response.send(result);
    }
}
fn show(app: &tauri::AppHandle, page: &str) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if !page.is_empty() {
            let _ = w.eval(format!("window.navigateTo?.('{}')", page));
        }
    }
}
fn exit(app: &tauri::AppHandle) {
    STOP.store(true, Relaxed);
    CANCEL.store(true, Relaxed);
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(120));
        app.exit(0);
    });
}
pub fn launch() {
    let (tx, rx) = mpsc::channel::<Request>();
    let background = std::env::args().any(|s| s == "--background");
    tauri::Builder::default()
        .manage(tx)
        .invoke_handler(tauri::generate_handler![control])
        .on_window_event(|win, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = win.hide();
            }
        })
        .setup(move |app| {
            let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
            let history = MenuItem::with_id(app, "history", "History", true, None::<&str>)?;
            let words = MenuItem::with_id(app, "words", "Words & snippets", true, None::<&str>)?;
            let cancel = MenuItem::with_id(app, "cancel", "Cancel dictation", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit TinyWispr", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&settings, &history, &words, &cancel, &quit])?;
            TrayIconBuilder::with_id("tinywispr")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("TinyWispr · Offline dictation")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "quit" => exit(app),
                    "cancel" => CANCEL.store(true, Relaxed),
                    "history" => show(app, "history"),
                    "words" => show(app, "words"),
                    _ => show(app, "settings"),
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show(tray.app_handle(), "")
                    }
                })
                .build(app)?;
            let handle = app.handle().clone();
            if !background {
                show(&handle, "")
            }
            thread::spawn(move || unsafe {
                if let Err(e) = super::run(rx, Some(handle.clone())) {
                    error(&e);
                    handle.exit(1);
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("TinyWispr failed to start");
}
pub fn reveal(app: &tauri::AppHandle) {
    show(app, "settings")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcut_validation_and_rebinding() {
        let mut config = Config::default();
        for key in [27, 32, 65, 123, 136] {
            config.key = key;
            assert!(config.validate().is_err())
        }
        config.key = 65;
        config.mods = 2;
        assert!(config.validate().is_ok());
        let dir = std::env::temp_dir().join(format!("TinyWisprTest{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        config.key = 132;
        config.mods = 7;
        config.startup = startup();
        unsafe {
            let h = HWND(0);
            let mut state = State {
                settings: Config {
                    startup: config.startup,
                    ..Default::default()
                },
                root: dir.clone(),
                learned: None,
                binding: 0,
                warning: String::new(),
            };
            state.save(config.clone(), h).unwrap();
            assert_eq!(state.binding, 1);
            let mut taken = config.clone();
            taken.key = 133;
            taken.bind(h, 7).unwrap();
            assert!(state.save(taken.clone(), h).is_err());
            assert_eq!(state.settings, config);
            UnregisterHotKey(h, 7).unwrap();
            state.save(taken.clone(), h).unwrap();
            assert_eq!(state.binding, 3);
            UnregisterHotKey(h, 3).unwrap();
            assert_eq!(
                serde_json::from_slice::<Config>(&fs::read(dir.join("settings.json")).unwrap())
                    .unwrap(),
                taken
            );
        }
        fs::remove_file(dir.join("settings.json")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn startup_round_trip_in_test_key() {
        let path = format!(r"Software\TinyWisprTest{}", std::process::id());
        let hk = RegKey::predef(HKEY_CURRENT_USER);
        assert!(hk.open_subkey(&path).is_err());
        write_run(true, &path).unwrap();
        let key = hk.open_subkey(&path).unwrap();
        assert_eq!(
            key.get_value::<String, _>("TinyWispr").unwrap(),
            format!(
                "\"{}\" --background",
                std::env::current_exe().unwrap().display()
            )
        );
        write_run(false, &path).unwrap();
        assert!(key.get_value::<String, _>("TinyWispr").is_err());
        drop(key);
        hk.delete_subkey(&path).unwrap();
    }
    #[test]
    #[ignore = "Requires a real Windows input device"]
    fn microphone_selection() {
        let list = inputs().unwrap();
        let names = list["devices"].as_array().unwrap();
        let name = names
            .iter()
            .find(|n| names.iter().filter(|x| x == n).count() == 1)
            .unwrap()
            .as_str()
            .unwrap();
        let mut c = Config::default();
        c.mic = name.into();
        c.activate();
        assert_eq!(device().unwrap().name().unwrap(), name);
        c.mic = "TinyWispr nonexistent device".into();
        c.activate();
        assert!(device().is_none());
        Config::default().activate();
    }
    #[test]
    fn private_history() {
        let p = std::env::temp_dir().join(format!("TinyWisprTest{}.dpapi", std::process::id()));
        assert!(!p.exists());
        let mut h = history::History::load(Some(p.clone()));
        for i in 0..52 {
            h.add(&format!("demo entry {i}"));
        }
        assert!(h.durable);
        assert!(!String::from_utf8_lossy(&fs::read(&p).unwrap()).contains("demo entry"));
        let mut h = history::History::load(Some(p.clone()));
        assert_eq!(h.items.len(), 50);
        assert_eq!(h.items[0], "demo entry 51");
        assert!(h.clear());
        assert!(!p.exists());
    }
}

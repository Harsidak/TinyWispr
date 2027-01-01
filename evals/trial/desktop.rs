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

pub fn config(root: &Path) -> u32 {
    let c: Value = fs::read(root.join("settings.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    *microphone().write().unwrap() = c["mic"].as_str().unwrap_or("").into();
    let k = if c["key"] == 120 { 121 } else { 120 };
    KEY.store(k, Relaxed);
    k
}

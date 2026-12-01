use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Shiori RPC";
const SETTINGS: &str = "settings.json";

fn settings(data: &Path) -> Value {
    fs::read(data.join(SETTINGS))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_else(|| json!({}))
}

fn from_registry() -> Option<PathBuf> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(UNINSTALL).ok()?;
    let icon: Option<String> = key.get_value("DisplayIcon").ok();
    if let Some(icon) = icon {
        let path = PathBuf::from(icon.trim().trim_matches('"'));
        if path.exists() {
            return Some(path);
        }
    }
    let folder: String = key.get_value("InstallLocation").ok()?;
    let path = PathBuf::from(folder.trim().trim_matches('"')).join("shiori.exe");
    path.exists().then_some(path)
}

fn default_place() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let path = PathBuf::from(local).join("Shiori RPC").join("shiori.exe");
    path.exists().then_some(path)
}

pub fn find(data: &Path) -> Option<PathBuf> {
    settings(data)["shiori"]
        .as_str()
        .map(PathBuf::from)
        .filter(|path| path.exists())
        .or_else(from_registry)
        .or_else(default_place)
}

pub fn status(data: &Path) -> Value {
    match find(data) {
        Some(path) => json!({ "found": true, "path": path }),
        None => json!({ "found": false, "path": null }),
    }
}

pub fn remember(data: &Path, path: &str) -> Result<Value, String> {
    let exe = PathBuf::from(path);
    if !exe.exists() || !exe.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe")) {
        return Err("Pick Shiori RPC's .exe file.".into());
    }
    let mut saved = settings(data);
    saved["shiori"] = json!(exe);
    fs::write(data.join(SETTINGS), saved.to_string()).map_err(|e| e.to_string())?;
    Ok(status(data))
}

pub fn send(data: &Path, pack: &Path) -> Result<(), String> {
    let exe = find(data).ok_or("Shiori RPC wasn't found. Point Mascot Maker to shiori.exe.")?;
    Command::new(&exe)
        .arg("--import-mascot")
        .arg(pack)
        .current_dir(exe.parent().unwrap_or(Path::new(".")))
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Couldn't start Shiori RPC: {e}"))
}

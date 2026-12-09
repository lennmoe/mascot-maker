use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use serde_json::json;

use crate::garbro;

const REPO: &str = "crskycode/KrkrDump";
const LOADER: &str = "KrkrDumpLoader.exe";
const DLL: &str = "KrkrDump.dll";
const NO_WINDOW: u32 = 0x0800_0000;
const NOT_THE_GAME: [&str; 8] = ["unins", "setup", "config", "crash", "launcher", "update", "patch", "krkrdump"];

fn dir(data: &Path) -> PathBuf {
    data.join("krkrdump")
}

fn installed(data: &Path) -> bool {
    dir(data).join(LOADER).exists() && dir(data).join(DLL).exists()
}

fn install(data: &Path) -> Result<(), String> {
    let zip_path = data.join("krkrdump.zip.part");
    garbro::download_latest(REPO, &zip_path, |_| {})?;
    let staging = data.join("krkrdump.new");
    let _ = fs::remove_dir_all(&staging);
    let unpacked = garbro::unpack(&zip_path, &staging, LOADER);
    let _ = fs::remove_file(&zip_path);
    unpacked?;
    let target = dir(data);
    let _ = fs::remove_dir_all(&target);
    fs::rename(&staging, &target).map_err(|e| e.to_string())
}

pub fn game_exe(folder: &Path) -> Option<PathBuf> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|item| item.path())
        .filter(|path| path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe")))
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            !NOT_THE_GAME.iter().any(|word| name.contains(word))
        })
        .max_by_key(|path| fs::metadata(path).map(|meta| meta.len()).unwrap_or(0))
}

fn quoted(line: &str, field: &str) -> Option<String> {
    let rest = line.trim().strip_prefix(&format!("\"{field}\""))?;
    Some(rest.trim().trim_matches('"').to_string())
}

fn steam_app_id(folder: &Path) -> Option<String> {
    let name = folder.file_name()?.to_string_lossy().to_lowercase();
    let common = folder.parent()?;
    if !common.file_name()?.to_string_lossy().eq_ignore_ascii_case("common") {
        return None;
    }
    for item in fs::read_dir(common.parent()?).ok()?.flatten() {
        let file = item.file_name().to_string_lossy().to_lowercase();
        if !file.starts_with("appmanifest_") || !file.ends_with(".acf") {
            continue;
        }
        let text = fs::read_to_string(item.path()).unwrap_or_default();
        let installdir = text.lines().find_map(|line| quoted(line, "installdir"));
        if installdir.is_some_and(|dir| dir.to_lowercase() == name) {
            return text.lines().find_map(|line| quoted(line, "appid"));
        }
    }
    None
}

pub fn start(data: &Path, folder: &Path, out: &Path) -> Result<Child, String> {
    let exe = game_exe(folder).ok_or("There's no game .exe in that folder.")?;
    if !installed(data) {
        install(data)?;
    }
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let config = json!({
        "logLevel": 0,
        "truncateLog": true,
        "enableExtract": true,
        "outputDirectory": out.to_string_lossy(),
        "rules": ["archive://(.+)"],
        "includeExtensions": [],
        "excludeExtensions": [],
        "decryptSimpleCrypt": true,
        "patchSbeam": true,
    });
    let home = dir(data);
    fs::write(home.join("KrkrDump.json"), serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut command = Command::new(home.join(LOADER));
    if let Some(id) = steam_app_id(folder) {
        command.env("SteamAppId", &id).env("SteamGameId", &id);
    }
    command
        .arg(&exe)
        .current_dir(&home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Couldn't start the game: {e}"))
}

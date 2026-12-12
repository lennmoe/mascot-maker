#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bgi;
mod game;
mod garbro;
mod krkrdump;
mod mware;
mod npk;
mod pack;
mod pickle;
mod ps3;
mod psb;
mod rpa;
mod rpyc;
mod scn;
mod shiori;
mod text;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::UpdaterExt;

use game::Engine;

const MAX_SCRIPT: u64 = 8 * 1024 * 1024;
const MAX_SCRIPTS: usize = 5000;
const CACHE_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

struct Shared {
    data: PathBuf,
    engine: Mutex<Engine>,
    playing: Mutex<Option<std::process::Child>>,
}

type Ctx<'a> = State<'a, Arc<Shared>>;

async fn blocking<F>(shared: &Arc<Shared>, work: F) -> Result<Value, String>
where
    F: FnOnce(&Shared) -> Result<Value, String> + Send + 'static,
{
    let shared = shared.clone();
    tauri::async_runtime::spawn_blocking(move || work(&shared))
        .await
        .map_err(|e| e.to_string())?
}

fn project_dir(data: &Path) -> PathBuf {
    data.join("project")
}

fn assets_dir(data: &Path) -> PathBuf {
    project_dir(data).join("assets")
}

fn inside(data: &Path, path: &Path) -> bool {
    !path.components().any(|part| matches!(part, std::path::Component::ParentDir)) && path.starts_with(data)
}

fn free_name(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let (mut target, mut n) = (dir.join(format!("{stem}.{ext}")), 2);
    while target.exists() {
        target = dir.join(format!("{stem}_{n}.{ext}"));
        n += 1;
    }
    target
}

#[tauri::command]
fn garbro_status(ctx: Ctx<'_>) -> Value {
    garbro::status(&ctx.data)
}

#[tauri::command]
async fn garbro_install(app: AppHandle, ctx: Ctx<'_>) -> Result<Value, String> {
    blocking(&ctx, move |shared| {
        *shared.engine.lock().unwrap() = Engine::default();
        garbro::install(&shared.data, |value| {
            let _ = app.emit("garbro-progress", value);
        })
    })
    .await
}

#[tauri::command]
async fn scan_game(ctx: Ctx<'_>, folder: String) -> Result<Value, String> {
    blocking(&ctx, move |shared| {
        let mut engine = shared.engine.lock().unwrap();
        game::scan(&mut engine, &shared.data, Path::new(&folder))
    })
    .await
}

#[tauri::command]
async fn dump_start(ctx: Ctx<'_>, folder: String) -> Result<Value, String> {
    blocking(&ctx, move |shared| {
        let mut playing = shared.playing.lock().unwrap();
        if let Some(child) = playing.as_mut() {
            if matches!(child.try_wait(), Ok(None)) {
                return Err("The game is already running.".into());
            }
        }
        let folder = Path::new(&folder);
        let out = game::dump_dir(&shared.data, folder);
        *playing = Some(krkrdump::start(&shared.data, folder, &out)?);
        Ok(json!({ "running": true, "files": game::dump_count(&shared.data, folder) }))
    })
    .await
}

#[tauri::command]
async fn dump_status(ctx: Ctx<'_>, folder: String) -> Result<Value, String> {
    blocking(&ctx, move |shared| {
        let running = shared.playing.lock().unwrap().as_mut().is_some_and(|child| matches!(child.try_wait(), Ok(None)));
        Ok(json!({ "running": running, "files": game::dump_count(&shared.data, Path::new(&folder)) }))
    })
    .await
}

#[tauri::command]
async fn unlock_archives(ctx: Ctx<'_>, folder: String, paths: Vec<String>, scheme: String, check: bool) -> Result<Value, String> {
    blocking(&ctx, move |shared| {
        let mut engine = shared.engine.lock().unwrap();
        game::unlock(&mut engine, &shared.data, Path::new(&folder), &paths, &scheme, check)
    })
    .await
}

#[tauri::command]
async fn reopen_archives(ctx: Ctx<'_>, archives: Vec<(String, Option<String>)>) -> Result<Value, String> {
    blocking(&ctx, move |shared| {
        let mut engine = shared.engine.lock().unwrap();
        for (path, scheme) in archives {
            game::reopen(&mut engine, &shared.data, &path, scheme.as_deref());
        }
        Ok(Value::Null)
    })
    .await
}

#[tauri::command]
async fn open_nested(ctx: Ctx<'_>, source: String, entry: String, label: String) -> Result<Value, String> {
    blocking(&ctx, move |shared| {
        let mut engine = shared.engine.lock().unwrap();
        game::open_nested(&mut engine, &shared.data, &source, &entry, &label)
    })
    .await
}

#[tauri::command]
async fn preview(ctx: Ctx<'_>, source: String, entry: String, kind: String) -> Result<Value, String> {
    blocking(&ctx, move |shared| {
        let mut engine = shared.engine.lock().unwrap();
        match kind.as_str() {
            "image" => game::image(&mut engine, &shared.data, &source, &entry),
            "audio" => game::audio(&mut engine, &shared.data, &source, &entry),
            _ => game::script(&mut engine, &shared.data, &source, &entry),
        }
    })
    .await
}

#[tauri::command]
async fn find_lines(app: AppHandle, ctx: Ctx<'_>, scripts: Vec<(String, String, u64)>, stems: Vec<String>) -> Result<Value, String> {
    blocking(&ctx, move |shared| {
        let stems: HashSet<String> = stems.into_iter().map(|stem| stem.to_lowercase()).collect();
        let wanted: Vec<_> = scripts.into_iter().filter(|(_, _, size)| *size <= MAX_SCRIPT).take(MAX_SCRIPTS).collect();
        let total = wanted.len();
        let mut texts = Vec::new();
        for (index, (source, entry, _)) in wanted.into_iter().enumerate() {
            if index % 20 == 0 {
                let _ = app.emit("lines-progress", json!({ "done": index, "total": total }));
            }
            let bytes = {
                let mut engine = shared.engine.lock().unwrap();
                game::raw(&mut engine, &shared.data, &source, &entry).map(|(bytes, _)| bytes)
            };
            if let Some(text) = bytes.ok().and_then(|bytes| text::script_text(&bytes)) {
                texts.push((entry, text));
            }
        }
        let _ = app.emit("lines-progress", json!({ "done": total, "total": total }));
        let found = text::link(&texts, &stems);
        Ok(json!({ "lines": found, "read": texts.len(), "total": total }))
    })
    .await
}

#[tauri::command]
fn data_url(ctx: Ctx<'_>, path: String) -> Result<String, String> {
    let path = PathBuf::from(path);
    if !inside(&ctx.data, &path) {
        return Err("That file isn't one of Mascot Maker's.".into());
    }
    let bytes = fs::read(&path).map_err(|e| e.to_string())?;
    let mime = match path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        _ => "image/png",
    };
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

#[tauri::command]
fn keep_file(ctx: Ctx<'_>, path: String, name: Option<String>) -> Result<String, String> {
    let source = PathBuf::from(&path);
    if !source.exists() {
        return Err("That file is gone. Preview it again.".into());
    }
    let dir = assets_dir(&ctx.data);
    if source.starts_with(&dir) {
        return Ok(path);
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ext = source.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let stem = name.unwrap_or_else(|| source.file_stem().unwrap_or_default().to_string_lossy().to_string());
    let target = free_name(&dir, &game::clean_stem(&stem), &ext);
    fs::copy(&source, &target).map_err(|e| e.to_string())?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
fn save_png(ctx: Ctx<'_>, name: String, data: String) -> Result<String, String> {
    let encoded = data.split_once(',').map_or(data.as_str(), |(_, rest)| rest);
    let bytes = base64::engine::general_purpose::STANDARD.decode(encoded).map_err(|e| e.to_string())?;
    if !bytes.starts_with(b"\x89PNG") {
        return Err("That isn't a PNG.".into());
    }
    let dir = assets_dir(&ctx.data);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let target = free_name(&dir, &game::clean_stem(&name), "png");
    fs::write(&target, bytes).map_err(|e| e.to_string())?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
async fn cache_info(ctx: Ctx<'_>) -> Result<Value, String> {
    blocking(&ctx, |shared| Ok(json!({ "bytes": game::cache_size(&shared.data) }))).await
}

#[tauri::command]
async fn clear_cache(ctx: Ctx<'_>) -> Result<Value, String> {
    blocking(&ctx, |shared| {
        *shared.engine.lock().unwrap() = Engine::default();
        game::clear_cache(&shared.data);
        Ok(json!({ "bytes": game::cache_size(&shared.data) }))
    })
    .await
}

#[tauri::command]
fn load_project(ctx: Ctx<'_>) -> Value {
    fs::read(project_dir(&ctx.data).join("project.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or(Value::Null)
}

#[tauri::command]
fn save_project(ctx: Ctx<'_>, project: Value) -> Result<(), String> {
    let dir = project_dir(&ctx.data);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join("project.json");
    let part = dir.join("project.json.part");
    fs::write(&part, serde_json::to_vec(&project).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    fs::rename(&part, &file).map_err(|e| e.to_string())
}

#[tauri::command]
fn reset_project(ctx: Ctx<'_>) -> Result<(), String> {
    let _ = fs::remove_dir_all(project_dir(&ctx.data));
    game::clear_cache(&ctx.data);
    Ok(())
}

#[tauri::command]
async fn export_pack(ctx: Ctx<'_>, project: Value, dest: String) -> Result<Value, String> {
    blocking(&ctx, move |_| pack::export(&project, Path::new(&dest))).await
}

#[tauri::command]
fn shiori_status(ctx: Ctx<'_>) -> Value {
    shiori::status(&ctx.data)
}

#[tauri::command]
fn set_shiori_path(ctx: Ctx<'_>, path: String) -> Result<Value, String> {
    shiori::remember(&ctx.data, &path)
}

#[tauri::command]
async fn send_to_shiori(ctx: Ctx<'_>, project: Value) -> Result<Value, String> {
    blocking(&ctx, move |shared| {
        let folder = shared.data.join("exports");
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let name = game::clean_stem(project["name"].as_str().unwrap_or("mascot").trim());
        let dest = folder.join(format!("{name}.shiorimascot"));
        let counts = pack::export(&project, &dest)?;
        shiori::send(&shared.data, &dest)?;
        Ok(counts)
    })
    .await
}

#[tauri::command]
fn save_copy(from: String, to: String) -> Result<(), String> {
    let source = PathBuf::from(from);
    if !source.is_file() {
        return Err("That file is gone. Preview it again.".into());
    }
    fs::copy(source, to).map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn reveal(path: String) -> Result<(), String> {
    std::process::Command::new("explorer")
        .arg(format!("/select,{path}"))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn check_update(app: AppHandle) -> Value {
    let Ok(updater) = app.updater() else {
        return Value::Null;
    };
    match updater.check().await {
        Ok(Some(update)) => json!({ "version": update.version, "current": update.current_version, "notes": update.body }),
        _ => Value::Null,
    }
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| format!("Couldn't reach GitHub: {e}"))?
        .ok_or("You already have the latest version.")?;
    let (mut done, events) = (0usize, app.clone());
    update
        .download_and_install(
            |chunk, total| {
                done += chunk;
                let _ = events.emit("update-progress", json!({ "done": done, "total": total }));
            },
            || {},
        )
        .await
        .map_err(|e| format!("The update didn't install: {e}"))?;
    app.restart()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let data = match std::env::var_os("MASCOT_MAKER_DATA") {
                Some(dir) => PathBuf::from(dir),
                None => app.path().app_local_data_dir()?,
            };
            app.asset_protocol_scope().allow_directory(&data, true)?;
            fs::create_dir_all(&data)?;
            let trimmed = data.clone();
            std::thread::spawn(move || game::trim_cache(&trimmed, CACHE_LIMIT));
            app.manage(Arc::new(Shared { data, engine: Mutex::new(Engine::default()), playing: Mutex::new(None) }));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            garbro_status,
            garbro_install,
            scan_game,
            unlock_archives,
            dump_start,
            dump_status,
            reopen_archives,
            preview,
            open_nested,
            find_lines,
            data_url,
            keep_file,
            save_png,
            load_project,
            save_project,
            reset_project,
            export_pack,
            shiori_status,
            set_shiori_path,
            send_to_shiori,
            save_copy,
            reveal,
            check_update,
            install_update,
            cache_info,
            clear_cache
        ])
        .run(tauri::generate_context!())
        .expect("Mascot Maker failed to start");
}

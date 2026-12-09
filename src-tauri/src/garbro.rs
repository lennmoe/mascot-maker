use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

const REPO: &str = "crskycode/GARbro";
const SOURCE: &str = include_str!("../bridge/Bridge.cs");
const EXE: &str = "mascot-bridge.exe";
const STAMP: &str = "bridge.stamp";
const VERSION: &str = "version.txt";
const NO_WINDOW: u32 = 0x0800_0000;
const AGENT: &str = "mascot-maker";

pub fn dir(data: &Path) -> PathBuf {
    data.join("garbro")
}

pub fn installed(data: &Path) -> bool {
    dir(data).join("GameRes.dll").exists()
}

pub fn status(data: &Path) -> Value {
    let version = fs::read_to_string(dir(data).join(VERSION)).unwrap_or_default();
    json!({ "installed": installed(data), "version": version.trim() })
}

fn source_stamp() -> String {
    let mut hasher = DefaultHasher::new();
    SOURCE.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn csc() -> Result<PathBuf, String> {
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    ["Framework64", "Framework"]
        .iter()
        .map(|folder| Path::new(&windows).join("Microsoft.NET").join(folder).join("v4.0.30319").join("csc.exe"))
        .find(|path| path.exists())
        .ok_or_else(|| "The .NET Framework 4 compiler is missing from Windows.".into())
}

pub fn ensure_bridge(data: &Path) -> Result<(), String> {
    let garbro = dir(data);
    let stamp = fs::read_to_string(garbro.join(STAMP)).unwrap_or_default();
    if stamp.trim() == source_stamp() && garbro.join(EXE).exists() {
        return Ok(());
    }
    let csc = csc()?;
    let framework = csc.parent().unwrap().to_path_buf();
    fs::write(garbro.join("Bridge.cs"), SOURCE).map_err(|e| e.to_string())?;
    let wpf = framework.join("WPF");
    let output = Command::new(&csc)
        .current_dir(&garbro)
        .creation_flags(NO_WINDOW)
        .args(["-nologo", "-target:exe", "-optimize", &format!("-out:{EXE}"), "-r:GameRes.dll", "-r:ArcFormats.dll", "-r:Newtonsoft.Json.dll"])
        .arg(format!("-r:{}", wpf.join("PresentationCore.dll").display()))
        .arg(format!("-r:{}", wpf.join("PresentationFramework.dll").display()))
        .arg(format!("-r:{}", wpf.join("WindowsBase.dll").display()))
        .arg(format!("-r:{}", framework.join("System.Xaml.dll").display()))
        .arg("Bridge.cs")
        .output()
        .map_err(|e| format!("Couldn't run the C# compiler: {e}"))?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stdout);
        return Err(format!("The GARbro bridge didn't compile:\n{}", text.trim()));
    }
    let config = garbro.join("GARbro.Console.exe.config");
    if config.exists() {
        fs::copy(&config, garbro.join(format!("{EXE}.config"))).map_err(|e| e.to_string())?;
    }
    fs::write(garbro.join(STAMP), source_stamp()).map_err(|e| e.to_string())
}

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(AGENT)
        .timeout(None)
        .build()
        .map_err(|e| e.to_string())
}

pub fn download_latest(repo: &str, zip_path: &Path, progress: impl Fn(Value)) -> Result<String, String> {
    let client = client()?;
    let release: Value = client
        .get(format!("https://api.github.com/repos/{repo}/releases/latest"))
        .send()
        .and_then(|reply| reply.error_for_status())
        .map_err(|e| format!("Couldn't reach GitHub: {e}"))?
        .json()
        .map_err(|e| e.to_string())?;
    let tag = release["tag_name"].as_str().unwrap_or("unknown").to_string();
    let asset = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|asset| asset["name"].as_str().is_some_and(|name| name.to_lowercase().ends_with(".zip")))
        .ok_or("The latest release has no zip.")?;
    let url = asset["browser_download_url"].as_str().ok_or("The download link is missing.")?;

    let mut reply = client
        .get(url)
        .send()
        .and_then(|reply| reply.error_for_status())
        .map_err(|e| format!("Couldn't download {repo}: {e}"))?;
    let total = reply.content_length().unwrap_or(0);
    if let Some(parent) = zip_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut file = File::create(zip_path).map_err(|e| e.to_string())?;
    let (mut done, mut buffer, mut last) = (0u64, vec![0u8; 1 << 16], 0u64);
    loop {
        let read = reply.read(&mut buffer).map_err(|e| format!("The download stopped: {e}"))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read]).map_err(|e| e.to_string())?;
        done += read as u64;
        if done - last > 1 << 19 {
            last = done;
            progress(json!({ "done": done, "total": total }));
        }
    }
    drop(file);
    progress(json!({ "done": done, "total": total, "unpacking": true }));
    Ok(tag)
}

pub fn install(data: &Path, progress: impl Fn(Value)) -> Result<Value, String> {
    let zip_path = data.join("garbro.zip.part");
    let tag = download_latest(REPO, &zip_path, progress)?;

    let staging = data.join("garbro.new");
    let _ = fs::remove_dir_all(&staging);
    let unpacked = unpack(&zip_path, &staging, "GameRes.dll");
    let _ = fs::remove_file(&zip_path);
    unpacked?;
    let target = dir(data);
    let _ = fs::remove_dir_all(&target);
    fs::rename(&staging, &target).map_err(|e| e.to_string())?;
    fs::write(target.join(VERSION), &tag).map_err(|e| e.to_string())?;
    ensure_bridge(data)?;
    Ok(status(data))
}

pub fn unpack(zip_path: &Path, target: &Path, marker: &str) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(File::open(zip_path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let root = common_root(&mut zip, marker);
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|e| e.to_string())?;
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let name = match &root {
            Some(root) => match name.strip_prefix(root) {
                Ok(rest) => rest.to_path_buf(),
                Err(_) => continue,
            },
            None => name,
        };
        if name.as_os_str().is_empty() {
            continue;
        }
        let out = target.join(name);
        if entry.is_dir() {
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut file = File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut file).map_err(|e| e.to_string())?;
    }
    if !target.join(marker).exists() {
        return Err(format!("That download doesn't contain {marker}."));
    }
    Ok(())
}

fn common_root(zip: &mut zip::ZipArchive<File>, marker: &str) -> Option<PathBuf> {
    let has_top = zip.file_names().any(|name| name == marker);
    if has_top {
        return None;
    }
    let nested = format!("/{marker}");
    zip.file_names()
        .find(|name| name.ends_with(&nested))
        .and_then(|name| Path::new(name).parent().map(Path::to_path_buf))
}

pub struct Bridge {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    seq: u64,
}

impl Bridge {
    pub fn start(data: &Path) -> Result<Self, String> {
        if !installed(data) {
            return Err("Install GARbro first.".into());
        }
        ensure_bridge(data)?;
        let garbro = dir(data);
        let mut child = Command::new(garbro.join(EXE))
            .current_dir(&garbro)
            .creation_flags(NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Couldn't start the GARbro bridge: {e}"))?;
        let input = child.stdin.take().ok_or("The bridge has no input.")?;
        let output = BufReader::new(child.stdout.take().ok_or("The bridge has no output.")?);
        let mut bridge = Bridge { child, input, output, seq: 0 };
        let hello = bridge.read()?;
        if hello["ready"].as_bool() != Some(true) {
            return Err("The GARbro bridge didn't start.".into());
        }
        Ok(bridge)
    }

    fn read(&mut self) -> Result<Value, String> {
        let mut line = String::new();
        let read = self.output.read_line(&mut line).map_err(|e| e.to_string())?;
        if read == 0 {
            return Err("The GARbro bridge stopped.".into());
        }
        serde_json::from_str(&line).map_err(|e| format!("The bridge said something odd: {e}"))
    }

    pub fn call(&mut self, mut request: Value) -> Result<Value, String> {
        self.seq += 1;
        request["seq"] = json!(self.seq);
        writeln!(self.input, "{request}").map_err(|_| "The GARbro bridge stopped.".to_string())?;
        self.input.flush().map_err(|_| "The GARbro bridge stopped.".to_string())?;
        loop {
            let reply = self.read()?;
            if reply["seq"].as_u64() == Some(self.seq) {
                if let Some(error) = reply["error"].as_str() {
                    return Err(error.to_string());
                }
                return Ok(reply);
            }
        }
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore]
    fn downloads_and_starts() {
        let data = PathBuf::from(std::env::var("MM_INSTALL_DATA").unwrap());
        let _ = fs::remove_dir_all(&data);
        let last = std::cell::Cell::new(0u64);
        let status = install(&data, |value| last.set(value["done"].as_u64().unwrap_or(0))).unwrap();
        println!("{status} after {} bytes", last.get());
        assert_eq!(status["installed"], true);
        let mut bridge = Bridge::start(&data).unwrap();
        assert_eq!(bridge.call(json!({ "cmd": "ping" })).unwrap()["ok"], true);
    }
}

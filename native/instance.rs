//! One foreground player per data directory. Subsequent launches forward file
//! arguments as data only. The primary process owns the exclusive file lock.
use crate::{desktop, library};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub struct Instance {
    _lock: File,
    home: PathBuf,
    token: u64,
    checked: Instant,
}
fn announcement(dir: &Path) -> PathBuf {
    dir.join("running-window.json")
}
fn receive<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let file = File::open(path).ok()?;
    serde_json::from_reader(file.take(512 * 1024)).ok()
}
pub fn arguments() -> Vec<PathBuf> {
    std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter_map(|p| std::path::absolute(p).ok())
        .filter(|p| p.exists())
        .take(4096)
        .collect()
}
impl Instance {
    pub fn acquire(home: &Path) -> Result<Option<Self>, String> {
        fs::create_dir_all(home).map_err(|e| e.to_string())?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(home.join("instance.lock"))
            .map_err(|e| e.to_string())?;
        let directory = home.join("requests");
        if let Err(e) = fs2::FileExt::try_lock_exclusive(&lock) {
            if e.kind() != fs2::lock_contended_error().kind() {
                return Err(e.to_string());
            }
            for _ in 0..200 {
                if let Some((pid, hwnd, token)) = receive::<(u32, isize, u64)>(&announcement(home))
                {
                    let paths = arguments();
                    if !paths.is_empty() {
                        let path = directory.join(format!("{token}-{}.json", std::process::id()));
                        let data = serde_json::to_vec(&paths).map_err(|e| e.to_string())?;
                        if data.len() > 512 * 1024 {
                            return Err("请分批导入文件".into());
                        }
                        library::atomic_write(&path, &data)?;
                    }
                    desktop::wake(hwnd, pid);
                    return Ok(None);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            return Err("正在启动的声屿音乐未响应".into());
        }
        let token = rand::random::<u64>();
        let _ = fs::remove_file(announcement(home));
        fs::create_dir_all(&directory).map_err(|e| format!("无法创建文件传递目录：{e}"))?;
        Ok(Some(Self {
            _lock: lock,
            home: home.into(),
            token,
            checked: Instant::now(),
        }))
    }
    pub fn announce(&self, hwnd: isize) {
        if let Ok(bytes) = serde_json::to_vec(&(std::process::id(), hwnd, self.token)) {
            let _ = library::atomic_write(&announcement(&self.home), &bytes);
        }
    }
    pub fn pending(&mut self) -> Vec<PathBuf> {
        if self.checked.elapsed() < Duration::from_millis(300) {
            return vec![];
        }
        self.checked = Instant::now();
        let (home, token) = (&self.home, self.token);
        let mut files = Vec::new();
        if let Ok(entries) = fs::read_dir(home.join("requests")) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(pid) = name
                    .to_str()
                    .and_then(|s| s.strip_prefix(&format!("{token}-")))
                    .and_then(|s| s.strip_suffix(".json"))
                    .and_then(|s| s.parse::<u32>().ok())
                else {
                    continue;
                };
                if pid == 0 || !entry.file_type().is_ok_and(|t| t.is_file()) {
                    continue;
                }
                let path = entry.path();
                if let Some(paths) = receive::<Vec<PathBuf>>(&path) {
                    files.extend(paths.into_iter().filter(|p| p.is_absolute()).take(4096));
                }
                let _ = fs::remove_file(path);
            }
        }
        files
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        let _ = fs::remove_file(announcement(&self.home));
    }
}

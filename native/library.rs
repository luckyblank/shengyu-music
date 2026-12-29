//! Local library and isolated persistence. Electron profiles are read-only migration sources.
use chrono::{Local, NaiveDate, TimeZone};
use encoding_rs::GB18030;
use lofty::{prelude::*, probe::Probe};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};

const MAX_STATE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_LRC_BYTES: u64 = 8 * 1024 * 1024;
const MAX_COVER_BYTES: usize = 20 * 1024 * 1024;
const MAX_TRACKS: usize = 50_000;
const MAX_LOG_ENTRIES: usize = 80_000;
static IO_LOCK: Mutex<()> = Mutex::new(());
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f32,
    pub path: Option<PathBuf>,
    pub cover: Option<PathBuf>,
    pub art: usize,
    pub demo: Option<usize>,
    pub lyrics: Option<PathBuf>,
    pub service_id: Option<u64>,
    pub popularity: u8,
    pub added: i64,
    pub genre: String,
    pub artwork: String,
    /// Temporary provider results are separate from explicit library imports.
    /// Old libraries without this field retain all previously saved songs.
    pub catalog_only: bool,
    #[serde(skip)]
    pub missing: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlist {
    pub name: String,
    pub ids: Vec<String>,
}

/// Electron's dayLog stores only dates. Use its separate hourly counters for
/// all-time summaries and never count the synthetic noon date anchor as a play.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LegacyStats {
    pub records: usize,
    pub dates_only: bool,
    pub hours: [u32; 24],
    pub genres: std::collections::HashMap<String, u32>,
    pub artists: std::collections::HashMap<String, u32>,
}
impl LegacyStats {
    pub fn unknown_time(&self, n: usize) -> bool {
        self.dates_only && n < self.records
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub imported_stats: LegacyStats,
    pub local_charts: std::collections::HashMap<usize, crate::online::Snapshot>,
    pub tracks: Vec<Track>,
    pub liked: Vec<String>,
    pub playlists: Vec<Playlist>,
    pub recent: Vec<String>,
    pub log: Vec<(i64, String)>,
    pub queue: Vec<String>,
    pub current: Option<String>,
    pub position: f32,
    pub volume: f32,
    pub muted: bool,
    pub eq_enabled: bool,
    pub queue_initialized: bool,
    pub eq: [f32; 5],
    pub mode: usize,
    pub light: bool,
    pub private: bool,
    pub fade: f32,
    pub searches: Vec<String>,
    pub lyric_color: [u8; 3],
    pub auto_lyrics: bool,
    pub lyrics_preferences: std::collections::HashMap<String, crate::lyrics::Preference>,
    pub charts: std::collections::HashMap<usize, crate::online::Snapshot>,
    pub effect: usize,
}

impl Default for State {
    fn default() -> Self {
        Self {
            imported_stats: Default::default(),
            local_charts: Default::default(),
            tracks: vec![],
            liked: vec![],
            playlists: vec![],
            recent: vec![],
            log: vec![],
            queue: vec![],
            current: None,
            position: 0.0,
            volume: 0.68,
            muted: false,
            eq_enabled: true,
            queue_initialized: false,
            eq: [0.0; 5],
            mode: 0,
            light: false,
            private: false,
            fade: 6.0,
            searches: vec![],
            lyric_color: [255, 255, 255],
            auto_lyrics: true,
            lyrics_preferences: Default::default(),
            charts: Default::default(),
            effect: 0,
        }
    }
}

fn finite(value: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

fn unique(values: &mut Vec<String>) {
    let mut seen = HashSet::new();
    values.retain(|s| !s.is_empty() && seen.insert(s.clone()));
}

impl State {
    /// Keep references usable across restarts without writing entire searches
    /// or expired links to the profile. The catalog IDs are sufficient to
    /// resolve a fresh grant on demand.
    pub fn prune_catalog(&mut self, visible: &[String]) {
        if !self.tracks.iter().any(|t| t.catalog_only) {
            return;
        }
        let keep: HashSet<&str> = self
            .liked
            .iter()
            .chain(&self.recent)
            .chain(&self.queue)
            .chain(self.current.iter())
            .chain(self.playlists.iter().flat_map(|pl| &pl.ids))
            .chain(self.log.iter().map(|entry| &entry.1))
            .chain(self.charts.values().flat_map(|chart| &chart.ids))
            .chain(self.lyrics_preferences.keys())
            .chain(visible)
            .map(String::as_str)
            .collect();
        self.tracks.retain(|t| {
            !t.catalog_only
                || t.path.is_some()
                || t.id.starts_with("editor-")
                || keep.contains(t.id.as_str())
        });
    }
}

fn normalize(state: &mut State) {
    discard_retired_sources(state);
    state.effect = state.effect.min(4);
    state.local_charts.retain(|k, _| (1..=3).contains(k));
    state.charts.retain(|k, _| *k < crate::online::CHARTS.len());
    for pref in state.lyrics_preferences.values_mut() {
        pref.offset = pref.offset.clamp(-10000, 10000);
    }
    state.position = finite(state.position, 0.0, 0.0, 604_800.0);
    state.volume = finite(state.volume, 0.68, 0.0, 1.0);
    state.fade = finite(state.fade, 6.0, 0.0, 12.0);
    state.mode = state.mode.min(3);
    for gain in &mut state.eq {
        *gain = finite(*gain, 0.0, -12.0, 12.0);
    }
    let mut seen = HashSet::new();
    state
        .tracks
        .retain(|track| !track.id.is_empty() && seen.insert(track.id.clone()));
    for track in &mut state.tracks {
        track.duration = finite(track.duration, 0.0, 0.0, 604_800.0);
        track.art %= 20;
        if !track.artwork.is_empty() {
            track.artwork = crate::online::artwork_url(&track.artwork).unwrap_or_default()
        }
        if !crate::online::online(track) {
            track.catalog_only = false
        }
        if track.demo.is_some_and(|n| n >= 6) {
            track.demo = None;
        }
        if track.title.trim().is_empty() {
            track.title = track
                .path
                .as_ref()
                .and_then(|p| p.file_stem())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "未命名歌曲".into());
        }
    }
    unique(&mut state.liked);
    unique(&mut state.recent);
    unique(&mut state.queue);
    unique(&mut state.searches);
    for list in &mut state.playlists {
        unique(&mut list.ids);
    }
    state.log.retain(|(time, id)| *time > 0 && !id.is_empty());
    if state.log.len() > MAX_LOG_ENTRIES {
        state.imported_stats.records = state
            .imported_stats
            .records
            .saturating_sub(state.log.len() - MAX_LOG_ENTRIES);
        state.log.drain(..state.log.len() - MAX_LOG_ENTRIES);
    }
    if state.current.as_deref() == Some("") {
        state.current = None;
    }
}

fn home() -> Result<PathBuf, String> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| "无法确定用户主目录".into())
}

fn path_key(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    }
}

fn profile_from(
    user: Option<&Path>,
    explicit: Option<PathBuf>,
) -> Result<(PathBuf, Option<PathBuf>), String> {
    if let Some(directory) = explicit {
        if !directory.is_absolute() {
            return Err("SHENGYU_RUST_HOME 必须为非空绝对路径".into());
        }
        // Even an explicit override cannot accidentally overwrite the Electron profile.
        if let Some(user) = user {
            let legacy = user.join(".shengyu-music");
            let a = fs::canonicalize(&directory).unwrap_or_else(|_| directory.clone());
            let b = fs::canonicalize(&legacy).unwrap_or(legacy);
            if path_key(&a) == path_key(&b) {
                return Err("Rust 数据目录不能使用 Electron 原存档目录".into());
            }
        }
        return Ok((directory, None));
    }
    let user = user.ok_or("无法确定用户主目录")?;
    Ok((
        user.join(".shengyu-music-rust"),
        Some(user.join(".shengyu-music/state.json")),
    ))
}

pub(crate) fn profile() -> Result<(PathBuf, Option<PathBuf>), String> {
    let user = home().ok();
    profile_from(
        user.as_deref(),
        std::env::var_os("SHENGYU_RUST_HOME").map(PathBuf::from),
    )
}

fn read_bounded(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| format!("无法读取 {}：{e}", path.display()))?;
    if file.metadata().map_err(|e| e.to_string())?.len() > max {
        return Err(format!("文件过大，已保留原文件：{}", path.display()));
    }
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err("读取的文件超过大小限制".into());
    }
    Ok(bytes)
}

fn decode_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let little = bytes[0] == 0xff;
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| {
                if little {
                    u16::from_le_bytes([b[0], b[1]])
                } else {
                    u16::from_be_bytes([b[0], b[1]])
                }
            })
            .collect();
        return String::from_utf16_lossy(&units);
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => GB18030.decode_without_bom_handling(bytes).0.into_owned(),
    }
}

fn parse_json(bytes: &[u8]) -> Result<Value, String> {
    // JSON state must be UTF-8. LRC files separately support legacy text encodings.
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    serde_json::from_slice(bytes).map_err(|e| format!("存档格式损坏，未覆盖原文件：{e}"))
}

fn read_json(path: &Path) -> Result<Value, String> {
    parse_json(&read_bounded(path, MAX_STATE_BYTES)?)
}

fn decode_native(value: Value) -> Result<State, String> {
    if !value.is_object() {
        return Err("Rust 存档必须为对象".into());
    }
    let state_value = if value.get("format").is_some() {
        if value["format"] != "shengyu-rust" || value["version"].as_u64() != Some(1) {
            return Err("不支持此 Rust 存档版本，已保留原文件".into());
        }
        value.get("state").cloned().ok_or("Rust 存档缺少 state")?
    } else {
        if value.get("playback").is_some()
            || !(value.get("tracks").is_some() || value.get("volume").is_some())
        {
            return Err("无法识别 Rust 存档结构".into());
        }
        value
    };
    if !state_value.is_object() {
        return Err("Rust state 字段格式错误".into());
    }
    let mut state: State =
        serde_json::from_value(state_value).map_err(|e| format!("无法读取 Rust 存档：{e}"))?;
    normalize(&mut state);
    Ok(state)
}

fn make_directory(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|e| format!("无法创建数据目录：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("目标路径缺少父目录")?;
    make_directory(parent)?;
    let serial = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(
        ".{}.{}.{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id(),
        serial
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // Only remove a temporary file after this operation successfully created it.
    let mut file = options.open(&temp).map_err(|e| e.to_string())?;
    let result = (|| {
        file.write_all(bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        fs::rename(&temp, path).map_err(|e| format!("无法原子保存存档：{e}"))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn write_state_impl(directory: &Path, state: &State, first_migration: bool) -> Result<(), String> {
    let path = directory.join("state.json");
    match fs::metadata(&path) {
        Ok(_) => {
            // Do not let a caller save default UI state over an unreadable/corrupt profile.
            decode_native(read_json(&path)?)?;
            let previous = read_bounded(&path, MAX_STATE_BYTES)?;
            atomic_write(&directory.join("state.previous.json"), &previous)?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if directory.join("state.previous.json").exists()
                || (!first_migration && directory.join("electron-state.original.json").exists())
            {
                return Err("当前存档缺失但备份仍存在，已取消保存，请先恢复存档".into());
            }
        }
        Err(error) => return Err(format!("无法检查现有存档，已取消保存：{error}")),
    }
    let mut clean = state.clone();
    clean.prune_catalog(&[]);
    normalize(&mut clean);
    let bytes =
        serde_json::to_vec_pretty(&json!({"format":"shengyu-rust","version":1,"state":clean}))
            .map_err(|e| format!("无法序列化存档：{e}"))?;
    if bytes.len() as u64 > MAX_STATE_BYTES {
        return Err("存档过大，保存已取消".into());
    }
    atomic_write(&path, &bytes)
}

fn write_state(directory: &Path, state: &State) -> Result<(), String> {
    write_state_impl(directory, state, false)
}

fn load_at(directory: &Path, legacy: Option<&Path>) -> Result<State, String> {
    let path = directory.join("state.json");
    match fs::metadata(&path) {
        Ok(_) => return decode_native(read_json(&path)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("无法检查 Rust 存档：{error}")),
    }
    // A missing current file after an earlier save/migration requires explicit recovery.
    if directory.join("state.previous.json").exists()
        || directory.join("electron-state.original.json").exists()
    {
        return Err("Rust 当前存档缺失，请从独立数据目录的备份恢复，未重新导入或创建空存档".into());
    }
    if let Some(source) = legacy {
        match fs::metadata(source) {
            Ok(_) => {
                // Parse and back up the same snapshot if Electron saves concurrently.
                let raw = read_bounded(source, MAX_STATE_BYTES)?;
                let value = parse_json(&raw)?;
                let state = migrate_electron(&value, directory)?;
                // Preserve exact source bytes in the new directory. Source is never written.
                atomic_write(&directory.join("electron-state.original.json"), &raw)?;
                write_state_impl(directory, &state, true)?;
                return Ok(state);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("无法检查旧 Electron 存档：{error}")),
        }
    }
    Ok(State::default())
}

pub fn load() -> Result<State, String> {
    let _guard = IO_LOCK.lock().map_err(|_| "存档读写锁不可用")?;
    let (directory, legacy) = profile()?;
    load_at(&directory, legacy.as_deref())
}

pub fn save(state: &State) -> Result<(), String> {
    let _guard = IO_LOCK.lock().map_err(|_| "存档读写锁不可用")?;
    let (directory, _) = profile()?;
    write_state(&directory, state)
}

fn string(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}
fn ids(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}
fn number(value: &Value, key: &str, fallback: f32) -> f32 {
    value
        .get(key)
        .and_then(Value::as_f64)
        .map(|n| n as f32)
        .unwrap_or(fallback)
}

// This non-cryptographic hash only names local cache entries and stable path IDs.
pub(crate) fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}

fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

pub(crate) fn cache_picture(directory: &Path, bytes: &[u8]) -> Option<PathBuf> {
    if bytes.len() > MAX_COVER_BYTES {
        return None;
    }
    let extension = image_extension(bytes)?;
    let path = directory
        .join("covers")
        .join(format!("{:016x}.{extension}", fingerprint(bytes)));
    if !path.is_file() {
        atomic_write(&path, bytes).ok()?;
    }
    Some(path)
}

fn decode_base64_url(text: &str) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    let mut bits = 0u32;
    let mut count = 0u32;
    for c in text.bytes().take_while(|b| *b != b'=') {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        bits = ((bits << 6) | u32::from(value)) & 0x00ff_ffff;
        count += 6;
        if count >= 8 {
            count -= 8;
            output.push((bits >> count) as u8);
        }
    }
    Some(output)
}

fn old_cover(value: &Value, directory: &Path) -> Option<PathBuf> {
    let url = string(value, "coverUrl");
    let source = if url.starts_with("shengyu-media://cover/") {
        let parsed = url::Url::parse(&url).ok()?;
        let encoded = parsed
            .query_pairs()
            .find(|(k, _)| k == "src")?
            .1
            .into_owned();
        PathBuf::from(String::from_utf8(decode_base64_url(&encoded)?).ok()?)
    } else {
        PathBuf::from(&url)
    };
    if !source.is_absolute() {
        return None;
    }
    cache_picture(
        directory,
        &read_bounded(&source, MAX_COVER_BYTES as u64).ok()?,
    )
}

fn import_history(value: &Value, state: &mut State) {
    let stats = &value["playStats"];
    let counts = |name: &str| {
        stats[name]
            .as_object()
            .into_iter()
            .flat_map(|map| map.iter())
            .filter_map(|(name, num)| Some((name.clone(), u32::try_from(num.as_u64()?).ok()?)))
            .filter(|(name, n)| !name.trim().is_empty() && *n > 0)
            .collect()
    };
    let hours = stats["hours"].as_array().filter(|v| v.len() == 24);
    state.imported_stats = LegacyStats {
        records: state.log.len(),
        dates_only: value["dayLog"].is_array(),
        hours: std::array::from_fn(|i| {
            hours
                .and_then(|v| v[i].as_u64())
                .and_then(|v| v.try_into().ok())
                .unwrap_or(0)
        }),
        genres: counts("genres"),
        artists: counts("artists"),
    };
    for (i, (_, key)) in crate::online::CHARTS.iter().enumerate() {
        let snapshot = &value["chartSnapshots"][*key];
        let Some(at) = snapshot["date"]
            .as_str()
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
            .and_then(|date| date.and_hms_opt(0, 0, 0))
            .and_then(|local| Local.from_local_datetime(&local).earliest())
            .map(|t| t.timestamp())
        else {
            continue;
        };
        let Some(ranks) = snapshot["ranks"].as_object() else {
            continue;
        };
        let mut pairs = ranks
            .iter()
            .filter(|(id, _)| crate::online::provider_id(id).is_some())
            .filter_map(|(id, n)| Some((n.as_u64()?, id.clone())))
            .filter(|(n, _)| *n > 0)
            .collect::<Vec<_>>();
        pairs.sort();
        if pairs.is_empty() {
            continue;
        }
        let ids = pairs.into_iter().take(150).map(|(_, id)| id).collect();
        state.charts.insert(
            i,
            crate::online::Snapshot {
                at,
                ids,
                label: "旧版名次".into(),
                ..Default::default()
            },
        );
    }
}

fn discard_retired_sources(state: &mut State) {
    let alive = |id: &String| !id.starts_with("audius-");
    state.tracks.retain(|t| alive(&t.id) || t.path.is_some());
    state.liked.retain(alive);
    state.queue.retain(alive);
    state.recent.retain(alive);
    state.log.retain(|(_, id)| alive(id));
    for list in &mut state.playlists {
        list.ids.retain(alive)
    }
    state.lyrics_preferences.retain(|id, _| alive(id));
    if !state.current.as_ref().is_none_or(alive) {
        state.current = None;
        state.position = 0.
    }
}

fn migrate_electron(value: &Value, directory: &Path) -> Result<State, String> {
    if !value.is_object() || !value.get("playback").is_some_and(Value::is_object) {
        return Err("旧 Electron 存档结构无法识别，未修改原文件".into());
    }
    if value.get("version").is_some_and(|v| v.as_u64() != Some(1)) {
        return Err("旧 Electron 存档版本不受支持，未修改原文件".into());
    }
    let mut state = State::default();
    for field in ["imported", "onlineTracks"] {
        if let Some(array) = value.get(field).and_then(Value::as_array) {
            for item in array {
                let id = string(item, "id");
                if id.is_empty() {
                    continue;
                }
                let path = item
                    .get("path")
                    .and_then(Value::as_str)
                    .filter(|p| !p.is_empty())
                    .map(PathBuf::from);
                let lyrics = item
                    .get("lyricsPath")
                    .and_then(Value::as_str)
                    .filter(|p| !p.is_empty())
                    .map(PathBuf::from);
                state.tracks.push(Track {
                    art: (fingerprint(id.as_bytes()) % 20) as usize,
                    id,
                    title: string(item, "title"),
                    artist: string(item, "artist"),
                    album: string(item, "album"),
                    duration: number(item, "duration", 0.0),
                    path,
                    cover: old_cover(item, directory),
                    demo: None,
                    lyrics,
                    added: number(item, "addedAt", 0.0) as i64 / 1000,
                    genre: string(item, "genre"),
                    popularity: number(item, "playCount", 0.0).clamp(0., 100.) as u8,
                    artwork: if field == "onlineTracks" {
                        crate::online::trusted_url(&string(item, "coverUrl")).unwrap_or_default()
                    } else {
                        String::new()
                    },
                    ..Default::default()
                });
            }
        }
    }
    state.liked = ids(&value["liked"]);
    state.queue = ids(&value["playback"]["queue"]);
    state.current = value["playback"]["trackId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    state.position = number(&value["playback"], "position", 0.0);
    state.volume = number(&value["playback"], "volume", 0.68);
    state.muted = value["playback"]["muted"] == true;
    state.queue_initialized = value["playback"].get("queue").is_some();
    state.mode = if value["playback"]["shuffled"] == true {
        3
    } else {
        match value["playback"]["repeat"].as_str() {
            Some("all") => 1,
            Some("one") => 2,
            _ => 0,
        }
    };
    if let Some(array) = value["playlists"].as_array() {
        for list in array {
            if matches!(list["id"].as_str(), Some("p-online-1" | "p-online-2")) {
                continue;
            }
            state.playlists.push(Playlist {
                name: string(list, "title"),
                ids: ids(&list["trackIds"]),
            });
        }
    }
    if let Some(array) = value["recent"].as_array() {
        let mut recent: Vec<_> = array
            .iter()
            .filter_map(|entry| {
                let id = entry["id"].as_str()?.to_owned();
                let ms = entry["at"].as_i64().unwrap_or(0);
                Some((ms / 1000, id))
            })
            .collect();
        recent.sort_by_key(|entry| std::cmp::Reverse(entry.0));
        state.recent = recent.iter().map(|(_, id)| id.clone()).collect();
        if value.get("dayLog").and_then(Value::as_array).is_none() {
            state.log = recent;
        }
    }
    if let Some(array) = value["dayLog"].as_array() {
        for item in array {
            if let (Some(date), Some(id)) = (item["d"].as_str(), item["id"].as_str()) {
                if let Ok(date) = NaiveDate::parse_from_str(date, "%Y-%m-%d") {
                    if let Some(local) = date
                        .and_hms_opt(12, 0, 0)
                        .and_then(|d| Local.from_local_datetime(&d).earliest())
                    {
                        state.log.push((local.timestamp(), id.to_owned()));
                    }
                }
            }
        }
    }
    state.eq_enabled = value["equalizer"]["enabled"] != false;
    {
        if let Some(gains) = value["equalizer"]["gains"].as_array() {
            for (index, gain) in gains.iter().take(5).enumerate() {
                state.eq[index] = gain.as_f64().unwrap_or(0.0) as f32;
            }
        }
    }
    let settings = &value["settings"];
    state.light = settings["theme"].as_str() == Some("light");
    state.private = settings["privateSession"] == true;
    state.fade = number(
        settings,
        "crossfadeSec",
        if settings["crossfade"] == false {
            0.
        } else {
            6.
        },
    );
    state.effect = match settings["fx"].as_str() {
        Some("live") => 1,
        Some("vocal") => 2,
        Some("bass") => 3,
        Some("3d") => 4,
        _ => 0,
    };
    state.searches = ids(&settings["searchHistory"]);
    if let Some(color) = settings["lyricsColor"]
        .as_str()
        .and_then(|s| s.strip_prefix('#'))
    {
        if color.len() == 6 && color.is_ascii() {
            if let Ok(rgb) = u32::from_str_radix(color, 16) {
                state.lyric_color = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
            }
        }
    }
    // Preserve references to the six existing demos without inventing replacements for remote media.
    let mut referenced = state.liked.clone();
    referenced.extend(state.queue.clone());
    referenced.extend(state.recent.clone());
    referenced.extend(state.log.iter().map(|(_, id)| id.clone()));
    if let Some(id) = &state.current {
        referenced.push(id.clone());
    }
    for list in &state.playlists {
        referenced.extend(list.ids.clone());
    }
    if let Some(lyrics) = value["lyricsTexts"].as_object() {
        referenced.extend(lyrics.keys().cloned());
    }
    for demo in 0..6 {
        let id = (demo + 1).to_string();
        if referenced.contains(&id) && !state.tracks.iter().any(|t| t.id == id) {
            state.tracks.push(crate::online::demos().swap_remove(demo));
        }
    }
    if let Some(lyrics) = value["lyricsTexts"].as_object() {
        for track in &mut state.tracks {
            if let Some(text) = lyrics.get(&track.id).and_then(Value::as_str) {
                if !text.is_empty() && text.len() as u64 <= MAX_LRC_BYTES {
                    let path = directory
                        .join("lyrics")
                        .join(format!("{:016x}.lrc", fingerprint(track.id.as_bytes())));
                    atomic_write(&path, text.as_bytes())?;
                    track.lyrics = Some(path);
                }
            }
        }
    }
    discard_retired_sources(&mut state);
    import_history(value, &mut state);
    normalize(&mut state);
    Ok(state)
}

fn audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "mp3"
                    | "flac"
                    | "wav"
                    | "wave"
                    | "m4a"
                    | "aac"
                    | "aiff"
                    | "aif"
                    | "ogg"
                    | "oga"
                    | "opus"
                    | "wma"
                    | "mp4"
                    | "webm"
                    | "ape"
                    | "wv"
            )
        })
}

pub(crate) fn sidecar(path: &Path) -> Option<PathBuf> {
    let direct = path.with_extension("lrc");
    if direct.is_file() {
        return Some(direct);
    }
    // Avoid enumerating the complete folder once per song on Windows.
    // Its normal file lookup already ignores extension case.
    if cfg!(windows) {
        return None;
    }
    let stem = path.file_stem()?.to_string_lossy().to_lowercase();
    fs::read_dir(path.parent()?)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|candidate| {
            candidate
                .extension()
                .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("lrc"))
                && candidate
                    .file_stem()
                    .is_some_and(|s| s.to_string_lossy().to_lowercase() == stem)
                && candidate.is_file()
        })
}

fn describe(path: PathBuf, cache: Option<&Path>) -> Track {
    let key = path_key(&path);
    let hash = fingerprint(key.as_bytes());
    let mut track = Track {
        id: format!("local-rust-{hash:016x}"),
        added: Local::now().timestamp(),
        title: path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        artist: "未知歌手".into(),
        album: "未知专辑".into(),
        art: (hash % 20) as usize,
        lyrics: sidecar(&path),
        path: Some(path.clone()),
        ..Track::default()
    };
    if let Ok(tagged) = Probe::open(&path).and_then(|probe| probe.read()) {
        track.duration = tagged.properties().duration().as_secs_f32();
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            if let Some(title) = tag.title().filter(|v| !v.trim().is_empty()) {
                track.title = title.into_owned();
            }
            if let Some(artist) = tag.artist().filter(|v| !v.trim().is_empty()) {
                track.artist = artist.into_owned();
            }
            if let Some(album) = tag.album().filter(|v| !v.trim().is_empty()) {
                track.album = album.into_owned();
            }
            track.genre = tag.genre().map(|g| g.into_owned()).unwrap_or_default();
            if let Some(directory) = cache {
                for picture in tag.pictures() {
                    if let Some(cover) = cache_picture(directory, picture.data()) {
                        track.cover = Some(cover);
                        break;
                    }
                }
            }
        }
    }
    if track.artist == "未知歌手" {
        if let Some((who, name)) = track
            .title
            .split_once(" - ")
            .filter(|(a, t)| !a.trim().is_empty() && !t.trim().is_empty())
        {
            track.artist = who.trim().to_owned();
            track.title = name.trim().to_owned();
        }
    }
    track
}

fn import_into(paths: Vec<PathBuf>, cache: Option<&Path>) -> Vec<Track> {
    let mut pending: Vec<_> = paths.into_iter().map(|p| (p, 0usize)).collect();
    let mut visited = HashSet::new();
    let mut files = Vec::new();
    while let Some((path, depth)) = pending.pop() {
        if files.len() >= MAX_TRACKS || depth > 128 {
            continue;
        }
        let Ok(path) = fs::canonicalize(path) else {
            continue;
        };
        if !visited.insert(path_key(&path)) {
            continue;
        }
        if path.is_dir() {
            if let Ok(entries) = fs::read_dir(path) {
                let mut children: Vec<_> = entries
                    .filter_map(Result::ok)
                    .filter(|entry| entry.file_type().is_ok_and(|kind| !kind.is_symlink()))
                    .map(|entry| entry.path())
                    .collect();
                children.sort();
                pending.extend(children.into_iter().rev().map(|p| (p, depth + 1)));
            }
        } else if path.is_file() && audio_file(&path) {
            files.push(path);
        }
    }
    files.sort();
    files
        .into_iter()
        .map(|path| describe(path, cache))
        .collect()
}

/// Imports readable local audio paths. Unsupported metadata falls back to the file name.
/// Nested symbolic links are skipped, preventing recursive directory cycles.
fn import_at(paths: Vec<PathBuf>, directory: Option<&Path>) -> Vec<Track> {
    let mut tracks = import_into(paths, directory);
    // An imported Electron track retains its old ID when the same file is imported again.
    // This reads only the selected Rust profile, never the Electron migration source.
    if let Some(state) = directory
        .and_then(|d| read_json(&d.join("state.json")).ok())
        .and_then(|v| decode_native(v).ok())
    {
        let existing = state
            .tracks
            .iter()
            .filter_map(|t| {
                let path = t.path.as_ref()?;
                let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
                Some((path_key(&canonical), &t.id))
            })
            .collect::<std::collections::HashMap<_, _>>();
        for track in &mut tracks {
            if let Some(id) = track.path.as_ref().and_then(|p| existing.get(&path_key(p))) {
                track.id = (*id).clone()
            }
        }
    }
    tracks
}

pub fn import(paths: Vec<PathBuf>) -> Vec<Track> {
    let directory = profile().ok().map(|(directory, _)| directory);
    import_at(paths, directory.as_deref())
}

pub(crate) fn timestamp(text: &str) -> Option<f32> {
    let parts: Vec<_> = text.trim().split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let seconds = parts.last()?.parse::<f64>().ok()?;
    if !seconds.is_finite() || !(0.0..60.0).contains(&seconds) {
        return None;
    }
    let minutes = parts[parts.len() - 2].parse::<u32>().ok()?;
    let hours = if parts.len() == 3 {
        if minutes >= 60 {
            return None;
        }
        parts[0].parse::<u32>().ok()?
    } else {
        0
    };
    let value = f64::from(hours) * 3600.0 + f64::from(minutes) * 60.0 + seconds;
    if value <= 604_800.0 {
        Some(value as f32)
    } else {
        None
    }
}

pub fn parse_lrc(text: &str) -> Vec<(f32, String)> {
    crate::lyrics::parse(text).lines
}
pub(crate) fn lyric_text(path: &Path) -> Option<String> {
    read_bounded(path, MAX_LRC_BYTES)
        .ok()
        .map(|bytes| decode_text(&bytes))
}
#[cfg(test)]
pub fn read_lrc(path: &Path) -> Vec<(f32, String)> {
    lyric_text(path)
        .map(|text| parse_lrc(&text))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            loop {
                let serial = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir().join(format!(
                    "shengyu-rust-library-{}-{serial}",
                    std::process::id()
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("cannot create isolated test directory: {error}"),
                }
            }
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            // Tests never enumerate, read or recursively remove a real application profile.
            if self.0.parent() == Some(std::env::temp_dir().as_path())
                && self
                    .0
                    .file_name()
                    .is_some_and(|s| s.to_string_lossy().starts_with("shengyu-rust-library-"))
            {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
    }

    // Small PCM fixture generated entirely offline. The payload is digital silence.
    fn silent_wav(path: &Path) {
        silent_wav_for(path, 1)
    }
    fn silent_wav_for(path: &Path, seconds: u32) {
        let sample_rate = 8_000u32;
        let data_len = sample_rate * 2 * seconds;
        let mut bytes = Vec::with_capacity((44 + data_len) as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.resize((44 + data_len) as usize, 0);
        fs::write(path, bytes).unwrap();
    }

    #[test]
    #[ignore = "requires a real output device, plays only generated digital silence"]
    fn silent_wav_reaches_the_system_output_and_can_seek() {
        use std::time::{Duration, Instant};
        let dir = Temp::new();
        let wav = dir.0.join("silent.wav");
        silent_wav(&wav);
        let mut audio = crate::audio::Audio::new();
        let mut job = crate::streaming::Job::start(describe(wav, None));
        let prepared = crate::streaming::test_http::wait(&mut job).expect("WAV decoder");
        assert!(prepared.id.is_none());
        audio
            .buffered(prepared.stream, 0.)
            .expect("default audio output");
        let deadline = Instant::now() + Duration::from_secs(5);
        while audio.position() < 0.05 && Instant::now() < deadline {
            audio.tick();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(audio.position() >= 0.05, "the sink consumed no frames");
        audio.pause();
        assert!(!audio.playing());
        audio.seek(0.5).expect("WAV seek");
        audio.resume();
        assert!(audio.playing());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !audio.finished() && Instant::now() < deadline {
            audio.tick();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(audio.finished());
        audio.stop();
    }

    #[test]
    #[ignore = "needs a system audio device, plays only generated silent WAV files"]
    fn play_all_skips_missing_first_file_and_crossfades_local_tracks() {
        use std::time::{Duration, Instant};
        let dir = Temp::new();
        let mut tracks = Vec::new();
        for file in ["unreadable.mp3", "first.wav", "second.wav"] {
            let path = dir.0.join(file);
            if file.ends_with("wav") {
                silent_wav_for(&path, 3)
            }
            tracks.push(describe(path, None))
        }
        let ids = tracks.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
        let mut app = crate::model::Music::from_state(
            State {
                tracks,
                auto_lyrics: false,
                fade: 0.6,
                ..Default::default()
            },
            None,
        );
        let previous = app.s.queue.clone();
        app.play_set(ids.clone());
        assert_eq!(app.s.queue, previous, "pending decoder replaced queue");
        let until = Instant::now() + Duration::from_secs(9);
        while !app.loaded {
            app.tick_playback();
            assert!(Instant::now() < until, "first playable song never started");
            std::thread::sleep(Duration::from_millis(8));
        }
        assert_eq!(app.current().id, ids[1]);
        assert_eq!(app.s.queue, ids[1..]);
        assert_eq!(app.s.log.len(), 1);
        app.tick_playback();
        app.toggle();
        assert!(!app.audio.playing());
        app.seek(2.1);
        app.toggle();
        while app.current().id == ids[1] {
            app.tick_playback();
            assert!(Instant::now() < until, "next source never started");
            std::thread::sleep(Duration::from_millis(8));
        }
        assert_eq!(app.current().id, ids[2]);
        assert_eq!(app.s.log.len(), 2);
        assert_eq!(app.s.recent, [ids[2].clone(), ids[1].clone()]);
        assert!(app.audio.playing());
        assert!(app.playback.failed.is_none());
        assert!(app.current().service_id.is_none());
        app.stop()
    }

    #[test]
    #[ignore = "requires FFmpeg and its common encoders, converts only generated digital silence"]
    fn silent_local_formats_decode_and_seek_to_real_frames() {
        use rodio::Source;
        use std::time::{Duration, Instant};
        let dir = Temp::new();
        let wav = dir.0.join("silence.wav");
        silent_wav_for(&wav, 2);
        for (ext, codec) in [
            ("mp3", "libmp3lame"),
            ("flac", "flac"),
            ("aiff", "pcm_s16be"),
            ("ogg", "libvorbis"),
            ("m4a", "aac"),
            ("aac", "aac"),
            ("opus", "libopus"),
            ("webm", "libopus"),
            ("wma", "wmav2"),
            ("wv", "wavpack"),
        ] {
            let path = dir.0.join(format!("静音 测试.{ext}"));
            let mut cmd = std::process::Command::new(crate::broadcast::decoder_path());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            let status = cmd
                .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-i"])
                .arg(&wav)
                .args([
                    "-ac",
                    "2",
                    "-ar",
                    if codec == "libopus" { "48000" } else { "44100" },
                    "-c:a",
                    codec,
                ])
                .arg(&path)
                .status()
                .expect("local encoder");
            assert!(status.success(), "test fixture {ext}");
            let mut items = import_into(vec![path], None);
            let song = items
                .pop()
                .unwrap_or_else(|| panic!("unrecognized file {ext}"));
            let mut job = crate::streaming::Job::start(song);
            let prepared = crate::streaming::test_http::wait(&mut job)
                .unwrap_or_else(|e| panic!("{ext} could not decode: {e}"));
            assert!(prepared.id.is_none());
            let mut source = prepared.stream;
            let length = source.total_duration().unwrap_or_default().as_secs_f32();
            eprintln!("local {ext}, {length:.3}s, {}Hz", source.sample_rate());
            assert!(
                (1.8..2.3).contains(&length),
                "duration for {ext} was {length}s"
            );
            source.try_seek(Duration::from_millis(500)).unwrap();
            let deadline = Instant::now() + Duration::from_secs(4);
            while source.clock.position() < 0.65 {
                let sample = source.next().unwrap_or_else(|| {
                    panic!("no samples after {ext} seek {:?}", source.clock.error())
                });
                assert!(sample.is_finite() && sample.abs() < 0.02);
                if source.clock.buffering() {
                    std::thread::sleep(Duration::from_millis(1))
                }
                assert!(Instant::now() < deadline, "{ext} seek timed out");
            }
            assert!(source.clock.error().is_none());
        }
    }

    #[test]
    fn saved_profile_retains_selected_catalog_rows_without_caching_searches_or_signed_queries() {
        let dir = Temp::new();
        let mut state = State {
            private: true,
            ..Default::default()
        };
        for n in 1..=8 {
            state.tracks.push(Track {
                id: format!("netease-{n}"),
                catalog_only: n != 1,
                artwork: "https://p1.music.126.net/cover.jpg?ignored=temp#fragment".into(),
                ..Default::default()
            });
        }
        state.liked.push("netease-2".into());
        state.playlists.push(Playlist {
            name: "测试".into(),
            ids: vec!["netease-3".into()],
        });
        state.queue.push("netease-4".into());
        state.charts.insert(
            0,
            crate::online::Snapshot {
                ids: vec!["netease-5".into()],
                ..Default::default()
            },
        );
        state.log.push((1000, "netease-6".into()));
        state
            .lyrics_preferences
            .insert("netease-7".into(), Default::default());
        write_state(&dir.0, &state).unwrap();
        let next = load_at(&dir.0, None).unwrap();
        assert_eq!(state.tracks.len(), 8);
        assert_eq!(next.tracks.len(), 7);
        assert_eq!(next.tracks.iter().filter(|t| !t.catalog_only).count(), 1);
        assert!(!next.tracks.iter().any(|t| t.id == "netease-8"));
        assert!(next
            .tracks
            .iter()
            .all(|t| t.artwork == "https://p1.music.126.net/cover.jpg"));
    }

    fn png_fixture() -> Vec<u8> {
        let image = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            2,
            2,
            image::Rgba([90, 130, 170, 255]),
        ));
        let mut out = std::io::Cursor::new(Vec::new());
        image.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn base64_url(text: &[u8]) -> String {
        let table = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut result = String::new();
        let mut bits = 0u32;
        let mut count = 0u32;
        for b in text {
            bits = ((bits << 8) | u32::from(*b)) & 0x00ff_ffff;
            count += 8;
            while count >= 6 {
                count -= 6;
                result.push(table[((bits >> count) & 63) as usize] as char);
            }
        }
        if count > 0 {
            result.push(table[((bits << (6 - count)) & 63) as usize] as char);
        }
        result
    }

    #[test]
    fn silent_wav_tags_picture_and_lrc_import_is_offline_and_deduplicated() {
        use lofty::{
            config::WriteOptions,
            picture::{MimeType, Picture, PictureType},
            tag::{Tag, TagType},
        };
        let dir = Temp::new();
        let music = dir.0.join("嵌套音乐");
        let cache = dir.0.join("rust-data");
        fs::create_dir(&music).unwrap();
        let wav = music.join("静音测试.WAV");
        silent_wav(&wav);
        let picture = png_fixture();
        let mut tag = Tag::new(TagType::Id3v2);
        tag.set_title("离线测试曲".into());
        tag.set_artist("测试音乐人".into());
        tag.set_album("本地回归".into());
        tag.push_picture(Picture::new_unchecked(
            PictureType::CoverFront,
            Some(MimeType::Png),
            None,
            picture.clone(),
        ));
        tag.save_to_path(&wav, WriteOptions::default()).unwrap();
        let lrc = music.join("静音测试.LRC");
        fs::write(&lrc, "\u{feff}[00:00.10]第一行\n[00:00.75]第二行").unwrap();
        fs::write(music.join("说明.txt"), "此目录全部为测试生成数据").unwrap();
        let original = fs::read(&wav).unwrap();
        let tracks = import_at(
            vec![dir.0.clone(), wav.clone(), music.join("./静音测试.WAV")],
            Some(&cache),
        );
        assert_eq!(tracks.len(), 1);
        let track = &tracks[0];
        assert_eq!(track.title, "离线测试曲");
        assert_eq!(track.artist, "测试音乐人");
        assert_eq!(track.album, "本地回归");
        assert!(
            (track.duration - 1.0).abs() < 0.02,
            "unexpected WAV duration {}",
            track.duration
        );
        assert_eq!(track.path, Some(fs::canonicalize(&wav).unwrap()));
        assert!(track.art < 20);
        assert!(track.demo.is_none());
        assert_eq!(
            fs::canonicalize(track.lyrics.as_ref().unwrap()).unwrap(),
            fs::canonicalize(&lrc).unwrap()
        );
        assert_eq!(
            read_lrc(track.lyrics.as_ref().unwrap()),
            vec![(0.1, "第一行".into()), (0.75, "第二行".into())]
        );
        let cover = track
            .cover
            .as_ref()
            .expect("embedded picture must be cached");
        assert!(cover.starts_with(cache.join("covers")));
        assert_eq!(fs::read(cover).unwrap(), picture);
        let again = import_at(vec![wav.clone()], Some(&cache));
        assert_eq!(again[0].id, track.id);
        assert_eq!(again[0].cover, track.cover);
        assert_eq!(fs::read_dir(cache.join("covers")).unwrap().count(), 1);
        assert_eq!(
            fs::read(&wav).unwrap(),
            original,
            "import must never modify source audio"
        );
    }

    #[test]
    fn reimport_preserves_migrated_electron_id_using_only_selected_rust_profile() {
        let dir = Temp::new();
        let wav = dir.0.join("source.wav");
        silent_wav(&wav);
        let profile = dir.0.join("profile");
        let mut state = State::default();
        state.tracks.push(Track {
            id: "local-electron-id".into(),
            path: Some(wav.clone()),
            ..Track::default()
        });
        state.liked.push("local-electron-id".into());
        write_state(&profile, &state).unwrap();
        let tracks = import_at(
            vec![wav.clone(), dir.0.join("./source.wav")],
            Some(&profile),
        );
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].id, "local-electron-id");
        assert_eq!(load_at(&profile, None).unwrap().liked, state.liked);
    }

    #[test]
    fn complete_native_round_trip_bom_and_exact_previous_snapshot() {
        let dir = Temp::new();
        let profile = dir.0.join("profile");
        let mut state = State::default();
        state.tracks = vec![Track {
            id: "song-a".into(),
            title: "测试曲".into(),
            artist: "测试者".into(),
            album: "离线专辑".into(),
            duration: 37.5,
            path: Some(dir.0.join("sample.wav")),
            cover: Some(dir.0.join("cover.png")),
            art: 19,
            demo: None,
            lyrics: Some(dir.0.join("sample.lrc")),
            ..Default::default()
        }];
        state.liked = vec!["song-a".into(), "unavailable-preserved".into()];
        state.playlists = vec![Playlist {
            name: "我的回归歌单".into(),
            ids: state.liked.clone(),
        }];
        state.queue = state.liked.clone();
        state.current = Some("song-a".into());
        state.position = 12.5;
        state.recent = vec!["song-a".into()];
        state.log = vec![(1_700_000_000, "song-a".into())];
        state.volume = 0.37;
        state.eq = [1.0, -2.0, 3.0, 0.5, -1.5];
        state.mode = 3;
        state.light = true;
        state.private = true;
        state.fade = 4.0;
        state.searches = vec!["离线搜索".into()];
        state.lyric_color = [11, 22, 33];
        write_state(&profile, &state).unwrap();
        let path = profile.join("state.json");
        let first = fs::read(&path).unwrap();
        let mut bom = vec![0xef, 0xbb, 0xbf];
        bom.extend_from_slice(&first);
        fs::write(&path, &bom).unwrap();
        let loaded = load_at(&profile, None).unwrap();
        assert_eq!(
            serde_json::to_value(&loaded).unwrap(),
            serde_json::to_value(&state).unwrap()
        );
        state.volume = 0.91;
        write_state(&profile, &state).unwrap();
        assert_eq!(fs::read(profile.join("state.previous.json")).unwrap(), bom);
        assert_eq!(load_at(&profile, None).unwrap().volume, 0.91);
        assert!(fs::read_dir(&profile)
            .unwrap()
            .filter_map(Result::ok)
            .all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")));
    }

    #[test]
    fn missing_current_state_blocks_both_loading_and_direct_saving() {
        let dir = Temp::new();
        for backup in ["state.previous.json", "electron-state.original.json"] {
            let profile = dir.0.join(backup.replace('.', "_"));
            make_directory(&profile).unwrap();
            fs::write(profile.join(backup), b"important backup").unwrap();
            assert!(load_at(&profile, None).is_err());
            assert!(write_state(&profile, &State::default()).is_err());
            assert!(!profile.join("state.json").exists());
            assert_eq!(fs::read(profile.join(backup)).unwrap(), b"important backup");
        }
    }

    #[test]
    fn explicit_profile_resolution_never_selects_a_legacy_source() {
        let dir = Temp::new();
        let user = dir.0.join("fictional-user");
        let legacy = user.join(".shengyu-music");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("state.json"), b"not to be parsed").unwrap();
        let explicit = dir.0.join("isolated-rust");
        let (directory, source) = profile_from(Some(&user), Some(explicit.clone())).unwrap();
        assert_eq!(directory, explicit);
        assert!(source.is_none());
        assert!(load_at(&directory, source.as_deref())
            .unwrap()
            .tracks
            .is_empty());
        assert_eq!(
            fs::read(legacy.join("state.json")).unwrap(),
            b"not to be parsed"
        );
        assert!(profile_from(Some(&user), Some(legacy.join("."))).is_err());
        assert!(profile_from(Some(&user), Some(PathBuf::from("relative"))).is_err());
        assert!(profile_from(Some(&user), Some(PathBuf::new())).is_err());
        assert!(
            profile_from(None, Some(dir.0.join("explicit-without-home")))
                .unwrap()
                .1
                .is_none()
        );
        let normal = profile_from(Some(&user), None).unwrap();
        assert_eq!(normal.0, user.join(".shengyu-music-rust"));
        assert_eq!(normal.1, Some(legacy.join("state.json")));
    }

    #[test]
    fn invalid_legacy_and_future_native_profiles_remain_byte_identical() {
        let dir = Temp::new();
        for (index, raw) in [
            b"broken JSON".to_vec(),
            serde_json::to_vec(&json!({"version":2,"playback":{}})).unwrap(),
            b"[]".to_vec(),
        ]
        .iter()
        .enumerate()
        {
            let legacy = dir.0.join(format!("legacy-{index}.json"));
            let native = dir.0.join(format!("native-{index}"));
            fs::write(&legacy, raw).unwrap();
            assert!(load_at(&native, Some(&legacy)).is_err());
            assert_eq!(fs::read(&legacy).unwrap(), *raw);
            assert!(!native.join("state.json").exists());
        }
        let native = dir.0.join("future");
        make_directory(&native).unwrap();
        let future = serde_json::to_vec(
            &json!({"format":"shengyu-rust","version":999,"state":{"tracks":[]}}),
        )
        .unwrap();
        fs::write(native.join("state.json"), &future).unwrap();
        assert!(load_at(&native, None).is_err());
        assert!(write_state(&native, &State::default()).is_err());
        assert_eq!(fs::read(native.join("state.json")).unwrap(), future);
    }

    #[test]
    fn electron_inline_only_demo_lyrics_and_encoded_cover_are_copied_read_only() {
        let dir = Temp::new();
        let legacy = dir.0.join("old-state.json");
        let native = dir.0.join("native");
        let cover = dir.0.join("中文封面.png");
        let picture = png_fixture();
        fs::write(&cover, &picture).unwrap();
        let encoded = base64_url(cover.to_string_lossy().as_bytes());
        assert_eq!(
            decode_base64_url(&encoded).unwrap(),
            cover.to_string_lossy().as_bytes()
        );
        let value = json!({"version":1,"playback":{},"imported":[{"id":"local-cover","title":"本地封面", "coverUrl":format!("shengyu-media://cover/?src={encoded}")}],
            "lyricsTexts":{"6":"[00:00.25]仅用于测试的文本"},"liked":["local-cover"]});
        let raw = serde_json::to_vec(&value).unwrap();
        fs::write(&legacy, &raw).unwrap();
        let state = load_at(&native, Some(&legacy)).unwrap();
        let demo = state.tracks.iter().find(|t| t.id == "6").unwrap();
        assert_eq!(demo.demo, Some(5));
        let lyrics = demo.lyrics.as_ref().unwrap();
        assert!(lyrics.starts_with(native.join("lyrics")));
        assert_eq!(read_lrc(lyrics), vec![(0.25, "仅用于测试的文本".into())]);
        let migrated = state
            .tracks
            .iter()
            .find(|t| t.id == "local-cover")
            .unwrap()
            .cover
            .as_ref()
            .unwrap();
        assert!(migrated.starts_with(native.join("covers")));
        assert_eq!(fs::read(migrated).unwrap(), picture);
        assert_eq!(fs::read(&cover).unwrap(), picture);
        assert_eq!(fs::read(&legacy).unwrap(), raw);
    }

    #[test]
    fn lrc_multiple_stamps_offset_and_enhanced_words() {
        let lines = parse_lrc("[ar:测试]\n[00:02.25][00:01.50]<00:02.25>你好<00:02.5>世界\n[offset:-500]\n[bad]ignored\n[99:99]bad");
        assert_eq!(
            lines,
            vec![(1.0, "你好世界".into()), (1.75, "你好世界".into())]
        );
        assert!(parse_lrc("[00:NaN]bad\n[00:inf]bad\nordinary text").is_empty());
    }

    #[test]
    fn lrc_legacy_encodings_and_uppercase_sidecar() {
        let dir = Temp::new();
        let file = dir.0.join("歌曲.LRC");
        let (bytes, _, _) = GB18030.encode("[00:01.20]测试歌词");
        fs::write(&file, &bytes).unwrap();
        assert_eq!(read_lrc(&file), vec![(1.2, "测试歌词".into())]);
        let mut utf16 = vec![0xff, 0xfe];
        for unit in "[00:03]中文".encode_utf16() {
            utf16.extend(unit.to_le_bytes());
        }
        fs::write(&file, utf16).unwrap();
        assert_eq!(read_lrc(&file), vec![(3.0, "中文".into())]);
        let side = sidecar(&dir.0.join("歌曲.mp3")).expect("uppercase lyrics sidecar");
        assert_eq!(
            fs::canonicalize(side).unwrap(),
            fs::canonicalize(file).unwrap()
        );
    }

    #[test]
    fn recursive_import_deduplicates_and_falls_back_without_tags() {
        let dir = Temp::new();
        fs::create_dir(dir.0.join("sub")).unwrap();
        let path = dir.0.join("sub/测试.MP3");
        fs::write(&path, b"unreadable metadata").unwrap();
        fs::write(dir.0.join("ignore.txt"), b"not audio").unwrap();
        let tracks = import_into(vec![dir.0.clone(), path.clone()], None);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].title, "测试");
        assert_eq!(tracks[0].path, Some(fs::canonicalize(&path).unwrap()));
        assert_eq!(tracks[0].id, import_into(vec![path], None)[0].id);
        assert!(tracks[0].art < 20);
    }

    #[test]
    fn native_round_trip_and_corrupt_state_cannot_be_overwritten() {
        let dir = Temp::new();
        let state = State {
            liked: vec!["missing-preserved".into()],
            volume: 0.37,
            ..Default::default()
        };
        write_state(&dir.0, &state).unwrap();
        let loaded = load_at(&dir.0, None).unwrap();
        assert_eq!(loaded.liked, state.liked);
        assert_eq!(loaded.volume, 0.37);
        fs::write(dir.0.join("state.json"), b"broken original").unwrap();
        assert!(load_at(&dir.0, None).is_err());
        assert!(write_state(&dir.0, &State::default()).is_err());
        assert_eq!(
            fs::read(dir.0.join("state.json")).unwrap(),
            b"broken original"
        );
    }

    #[test]
    fn migrates_real_counters_and_rank_order_without_retired_sources() {
        let tmp = Temp::new();
        let data = json!({"version":1,"playback":{"trackId":"audius-0","queue":["audius-0","1"]},
            "onlineTracks":[{"id":"audius-0"},{"id":"netease-80"},{"id":"netease-4"}],
            "dayLog":[{"d":"2025-01-01","id":"1"},{"d":"2025-01-02","id":"audius-0"}],
            "playStats":{"genres":{"民谣":2},"artists":{"歌手":2},"hours":[0,2,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]},
            "playlists":[{"id":"p-online-1","title":"旧歌单"},{"id":"user","title":"我的","trackIds":["audius-0","1"]}],
            "chartSnapshots":{"19723756":{"date":"2025-01-02","ranks":{"netease-4":2,"netease-80":1,"audius-0":3}}}
        });
        let s = migrate_electron(&data, &tmp.0).unwrap();
        assert_eq!(s.charts[&0].ids, ["netease-80", "netease-4"]);
        assert_eq!(s.queue, ["1"]);
        assert_eq!(s.playlists.len(), 1);
        assert_eq!(s.playlists[0].ids, ["1"]);
        assert!(s.current.is_none());
        assert!(s.imported_stats.unknown_time(0));
        assert!(!s.imported_stats.unknown_time(1));
        assert_eq!(s.imported_stats.hours[1], 2);
        assert_eq!(s.imported_stats.artists["歌手"], 2);
        assert_eq!(s.imported_stats.genres["民谣"], 2);
        write_state(&tmp.0, &s).unwrap();
        let reloaded = load_at(&tmp.0, None).unwrap();
        assert_eq!(reloaded.charts[&0].ids, s.charts[&0].ids);
        assert_eq!(reloaded.imported_stats.hours[1], 2);
    }
    #[test]
    fn legacy_audio_settings_keep_muted_volume_and_disabled_curve() {
        let dir = Temp::new();
        let input = json!({"version":1,"playback":{"trackId":"2","queue":[],"volume":0.4,"muted":true},
            "equalizer":{"enabled":false,"gains":[1.5,0,-1,0,3]},
            "settings":{"fx":"3d","crossfade":false}});
        let state = migrate_electron(&input, &dir.0).unwrap();
        assert!(state.muted && state.queue_initialized && !state.eq_enabled);
        assert_eq!(state.volume, 0.4);
        assert_eq!(state.fade, 0.);
        assert_eq!(state.effect, 4);
        assert_eq!(state.eq[0], 1.5);
        assert_eq!(state.tracks[0].title, crate::online::demos()[1].title);
    }
    #[test]
    fn readonly_electron_migration_preserves_ids_and_runs_once() {
        let dir = Temp::new();
        let native = dir.0.join("rust");
        let legacy = dir.0.join("electron.json");
        let value = json!({"version":1,"imported":[{"id":"local-abc","path":"D:/music/test.flac","title":"本地音乐","duration":200}],
            "liked":["1","local-abc","netease-123"],"onlineTracks":[{"id":"netease-123","title":"已收藏在线曲目"}],
            "playback":{"trackId":"1","queue":["1","local-abc"],"position":12,"volume":0.5,"repeat":"one"},
            "recent":[{"id":"local-abc","at":1_700_000_000_000i64}],"dayLog":[{"d":"2026-06-21","id":"1"}],
            "playlists":[{"title":"原歌单","trackIds":["1","local-abc","netease-123"]}],
            "lyricsTexts":{"1":"[00:01]用户提供的歌词"},"equalizer":{"enabled":true,"gains":[1,2,3,4,5]},
            "settings":{"theme":"dark","privateSession":true,"crossfadeSec":3,"searchHistory":["旧搜索"],"lyricsColor":"#ffaa22"}});
        let raw = serde_json::to_vec(&value).unwrap();
        fs::write(&legacy, &raw).unwrap();
        let state = load_at(&native, Some(&legacy)).unwrap();
        assert_eq!(state.liked, vec!["1", "local-abc", "netease-123"]);
        assert_eq!(state.playlists[0].name, "原歌单");
        assert_eq!(
            state.tracks.iter().find(|t| t.id == "1").unwrap().demo,
            Some(0)
        );
        assert_eq!(state.mode, 2);
        assert_eq!(state.lyric_color, [255, 170, 34]);
        assert_eq!(state.log.len(), 1);
        assert_eq!(state.eq, [1.0, 2.0, 3.0, 4.0, 5.0]);
        assert!(state.private);
        assert_eq!(fs::read(&legacy).unwrap(), raw);
        assert_eq!(
            fs::read(native.join("electron-state.original.json")).unwrap(),
            raw
        );
        fs::write(&legacy, b"changed after migration").unwrap();
        assert_eq!(load_at(&native, Some(&legacy)).unwrap().liked, state.liked);
    }

    #[test]
    fn isolation_and_recovery_protection() {
        let dir = Temp::new();
        let legacy = dir.0.join("electron.json");
        fs::write(&legacy, b"must never read").unwrap();
        assert!(load_at(&dir.0.join("isolated"), None)
            .unwrap()
            .tracks
            .is_empty());
        let native = dir.0.join("native");
        make_directory(&native).unwrap();
        fs::write(native.join("electron-state.original.json"), b"backup").unwrap();
        assert!(load_at(&native, Some(&legacy)).is_err());
        assert!(decode_native(json!({"format":"shengyu-rust","version":99,"state":{}})).is_err());
        assert!(decode_native(json!([])).is_err());
    }

    #[test]
    fn normalize_retains_unavailable_references_and_clamps_controls() {
        let mut state = State {
            liked: vec!["unavailable".into(), "unavailable".into()],
            volume: f32::NAN,
            fade: 99.,
            eq: [100., -100., f32::INFINITY, 0., 2.],
            ..Default::default()
        };
        normalize(&mut state);
        assert_eq!(state.liked, vec!["unavailable"]);
        assert_eq!(state.volume, 0.68);
        assert_eq!(state.fade, 12.0);
        assert_eq!(state.eq, [12.0, -12.0, 0.0, 0.0, 2.0]);
    }
}

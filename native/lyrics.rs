//! Enhanced LRC parsing, conservative recording matching, and local lyric bindings.
use crate::{
    library::{self, State, Track},
    model::{Music, Panel},
    online,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    ops::Deref,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Preference {
    pub disabled: bool,
    pub manual: bool,
    pub file: Option<u64>,
    pub description: String,
    /// Milliseconds. A positive offset delays all cues.
    pub offset: i32,
}
#[derive(Clone, Default, Debug)]
pub struct Sheet {
    pub lines: Vec<(f32, String)>,
    /// Each entry holds explicit (playback second, UTF-8 byte position) cues.
    pub words: Vec<Vec<(f32, usize)>>,
    pub source: String,
    pub demo: bool,
}
impl Deref for Sheet {
    type Target = [(f32, String)];
    fn deref(&self) -> &Self::Target {
        &self.lines
    }
}
impl Sheet {
    pub fn clear(&mut self) {
        *self = Self::default()
    }
    pub fn current(&self, time: f32) -> Option<usize> {
        self.partition_point(|(s, _)| *s <= time).checked_sub(1)
    }
    pub fn sung(&self, index: usize, seconds: f32) -> Option<usize> {
        let (start, text) = self.lines.get(index)?;
        if let Some(points) = self.words.get(index).filter(|v| !v.is_empty()) {
            if seconds < points[0].0 {
                return Some(points[0].1);
            }
            return Some(
                points
                    .iter()
                    .find(|(at, _)| *at > seconds)
                    .map_or(text.len(), |p| p.1),
            );
        }
        if !self.demo {
            return None;
        }
        let until = self.get(index + 1).map_or(start + 6., |n| n.0);
        let fraction = ((seconds - start) / (until - start).max(0.05)).clamp(0., 1.);
        let n = (fraction * text.chars().count() as f32).ceil() as usize;
        Some(text.char_indices().nth(n).map_or(text.len(), |p| p.0))
    }
}

pub fn parse(raw: &str) -> Sheet {
    let raw = raw.trim_start_matches('\u{feff}');
    let offset = raw
        .lines()
        .filter_map(|line| {
            let lower = line.trim().to_ascii_lowercase();
            let ms = lower
                .strip_prefix("[offset:")?
                .strip_suffix(']')?
                .trim()
                .parse::<f32>()
                .ok()?;
            ms.is_finite().then(|| (ms / 1000.).clamp(-3600., 3600.))
        })
        .next_back()
        .unwrap_or_default();
    let mut rows = Vec::new();
    let mut bytes = 0;
    for line in raw.lines().filter(|l| l.len() <= 16_384) {
        if rows.len() >= 12000 || bytes >= 4 * 1024 * 1024 {
            break;
        }
        let mut rest = line.trim();
        let mut times = Vec::new();
        while let Some(s) = rest.strip_prefix('[') {
            let Some(end) = s.find(']') else { break };
            if let Some(t) = library::timestamp(&s[..end]) {
                if times.len() < 64 {
                    times.push(t)
                }
            }
            rest = &s[end + 1..];
        }
        let Some(&base) = times.first() else { continue };
        rest = rest.trim();
        let mut text = String::new();
        let mut cues: Vec<(f32, usize)> = Vec::new();
        while let Some(i) = rest.find('<') {
            text.push_str(&rest[..i]);
            let s = &rest[i + 1..];
            if let Some(end) = s.find('>').filter(|&n| n < 20) {
                if let Some(t) = library::timestamp(&s[..end]) {
                    if cues.last().is_none_or(|p| t >= p.0) {
                        cues.push((t, text.len()))
                    }
                    rest = &s[end + 1..];
                    continue;
                }
            }
            text.push('<');
            rest = s;
        }
        text.push_str(rest);
        if text.trim().is_empty() {
            continue;
        }
        for t in times {
            bytes += text.len() + cues.len() * 16;
            if bytes > 4 * 1024 * 1024 {
                break;
            }
            let words = cues
                .iter()
                .map(|(at, b)| ((at - base + t + offset).max(0.), *b))
                .collect::<Vec<_>>();
            rows.push(((t + offset).max(0.), text.clone(), words))
        }
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
    let mut sheet = Sheet::default();
    for (t, s, timing) in rows {
        sheet.lines.push((t, s));
        sheet.words.push(timing)
    }
    sheet
}

fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}
fn artists(s: &str) -> Vec<String> {
    s.split(['、', '/', ',', '，', '&', ';', '；', '+'])
        .map(normalize)
        .filter(|a| {
            !matches!(
                a.as_str(),
                "" | "未知" | "未知歌手" | "未知艺人" | "unknownartist" | "unknown"
            )
        })
        .collect()
}
fn version(s: &str) -> String {
    let n = normalize(s)
        .replace("现场", "live")
        .replace("翻唱", "cover")
        .replace("混音", "remix")
        .replace("纯音乐", "instrumental")
        .replace("伴奏", "instrumental")
        .replace("不插电", "acoustic")
        .replace("remastered", "重制")
        .replace("remaster", "重制");
    let mut tags = String::new();
    for tag in [
        "live",
        "instrumental",
        "cover",
        "remix",
        "重制",
        "加速",
        "慢速",
        "acoustic",
        "钢琴",
        "demo",
        "dj",
        "清唱",
        "片段",
        "合唱",
        "串烧",
        "翻录",
        "抖音",
        "粤语",
        "日语",
        "英文",
        "国语",
        "原声带",
        "演唱会",
        "儿童版",
        "试听",
        "铃声",
        "karaoke",
        "原唱",
        "清晰版",
        "加长版",
        "加速版",
        "降调",
        "升调",
    ] {
        if n.contains(tag) {
            tags.push_str(tag)
        }
    }
    tags
}
fn base_title(s: &str) -> String {
    let s = s.trim();
    let head = s.split(['(', '（', '[', '【']).next().unwrap_or(s);
    let head = head
        .split_once(" - ")
        .filter(|(_, suffix)| !version(suffix).is_empty())
        .map_or(head, |(name, _)| name);
    normalize(head)
}
pub fn recording_score(t: &Track, c: &Track) -> Option<i32> {
    let title = normalize(&t.title);
    let other = normalize(&c.title);
    if title.is_empty() || other.is_empty() || version(&t.title) != version(&c.title) {
        return None;
    }
    let same = title == other;
    if !same && (base_title(&t.title).is_empty() || base_title(&t.title) != base_title(&c.title)) {
        return None;
    }
    let a = artists(&t.artist);
    let b = artists(&c.artist);
    let artist_match = !a.is_empty() && a.iter().any(|name| b.contains(name));
    if !a.is_empty() && !artist_match {
        return None;
    }
    let known =
        t.duration > 0. && c.duration > 0. && t.duration.is_finite() && c.duration.is_finite();
    let gap = (t.duration - c.duration).abs();
    if known && gap > 6. {
        return None;
    }
    if !artist_match && (!known || gap > 1.5 || !same) {
        return None;
    }
    if !known && (!same || !artist_match) {
        return None;
    }
    let album_match =
        !t.album.is_empty() && t.album != "未知专辑" && normalize(&t.album) == normalize(&c.album);
    Some(
        100 * i32::from(same)
            + 60 * i32::from(artist_match)
            + 15 * i32::from(album_match)
            + 20 * i32::from(a == b)
            + if known {
                60 - (gap * 10.).round() as i32
            } else {
                0
            },
    )
}
pub fn query(t: &Track) -> String {
    let who = if artists(&t.artist).is_empty() {
        ""
    } else {
        t.artist
            .split(['、', '/', '&', '，'])
            .next()
            .unwrap_or_default()
            .trim()
    };
    format!("{} {who}", t.title.trim())
        .trim()
        .chars()
        .take(200)
        .collect()
}
pub fn candidates(t: &Track) -> Result<Vec<Track>, String> {
    let list = online::search(&query(t), 24)?;
    Ok(rank_candidates(t, list))
}
fn rank_candidates(t: &Track, list: Vec<Track>) -> Vec<Track> {
    let mut items: Vec<_> = list
        .into_iter()
        .filter_map(|candidate| Some((recording_score(t, &candidate)?, candidate)))
        .collect();
    items.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    // Don't guess among equally good vocalists for a title-only file.
    if artists(&t.artist).is_empty() {
        if let Some((top, best)) = items.first() {
            let who = artists(&best.artist);
            if who.is_empty()
                || items
                    .iter()
                    .skip(1)
                    .any(|(score, c)| top - score < 5 && artists(&c.artist) != who)
            {
                return vec![];
            }
            // Missing lyrics for the winning recording must not silently bind
            // an unrelated singer's lower-ranked recording.
            items.retain(|(_, c)| artists(&c.artist) == who);
        }
    }
    items.into_iter().map(|(_, t)| t).collect()
}

fn file_in(dir: &Path, key: u64) -> PathBuf {
    dir.join("lyrics").join(format!("{key:016x}.lrc"))
}
pub fn pref(state: &State, id: &str) -> Preference {
    state
        .lyrics_preferences
        .get(id)
        .cloned()
        .unwrap_or_default()
}
pub fn read(t: &Track, p: &Preference, root: Option<&Path>) -> Sheet {
    let cached = || {
        let path = file_in(root?, p.file?);
        let mut sheet = parse(&library::lyric_text(&path)?);
        sheet.source = p.description.clone();
        (!sheet.is_empty()).then_some(sheet)
    };
    if p.manual {
        if let Some(sheet) = cached() {
            return sheet;
        }
    }
    if let Some(text) = t.lyrics.as_deref().and_then(library::lyric_text) {
        let mut sheet = parse(&text);
        sheet.source = "本地 LRC".into();
        if !sheet.is_empty() {
            return sheet;
        }
    }
    if let Some(id) = t.demo {
        return Sheet {
            lines: online::demo_lyrics(id),
            demo: true,
            source: "内置演示歌词".into(),
            ..Default::default()
        };
    }
    cached().unwrap_or_default()
}
fn store(dir: &Path, text: &str) -> Result<u64, String> {
    if text.len() > 8 * 1024 * 1024 || parse(text).is_empty() {
        return Err("文件没有可用的时间轴".to_owned());
    }
    let key = library::fingerprint(text.as_bytes());
    let path = file_in(dir, key);
    if !path.is_file() || library::lyric_text(&path).as_deref() != Some(text) {
        library::atomic_write(&path, text.as_bytes())?
    }
    Ok(key)
}
pub fn eligible(t: &Track, settings: &State, has_lines: bool) -> bool {
    !t.missing
        && !has_lines
        && settings.auto_lyrics
        && !settings.private
        && !t.id.starts_with("cnr-")
        && t.demo.is_none()
        && !pref(settings, &t.id).disabled
        && !t.title.trim().is_empty()
        && (t.path.is_some() || online::online(t))
        && (online::song_id(t).is_some() || !artists(&t.artist).is_empty() || t.duration > 0.)
}

#[derive(Default)]
pub struct Service {
    attempts: HashMap<String, Instant>,
    auto: Option<Job>,
    manual: Option<Job>,
    pub view: Option<(String, Sheet)>,
    pub query: String,
    pub matches: Vec<Track>,
    pub message: String,
    pub searching: bool,
}
enum ResultData {
    List(Vec<Track>),
    Text(String, String),
}
struct Job {
    id: String,
    rx: Receiver<Result<ResultData, String>>,
}
impl Job {
    fn start(
        id: String,
        work: impl FnOnce() -> Result<ResultData, String> + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
        Self { id, rx }
    }
    fn poll(slot: &mut Option<Job>) -> Option<(String, Result<ResultData, String>)> {
        let job = slot.as_ref()?;
        let ret = match job.rx.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("歌词服务未完成请求".to_owned()),
            Ok(r) => r,
        };
        Some((slot.take()?.id, ret))
    }
}
fn fetch(track: &Track) -> Result<ResultData, String> {
    let id = online::song_id(track).ok_or("找不到歌曲编号")?;
    let text = online::lyric_text(id, track.duration)?;
    Ok(ResultData::Text(
        text,
        format!("网易云音乐 · {} · {}", track.artist, track.title),
    ))
}
impl Service {
    pub fn pending(&self, id: &str) -> bool {
        self.auto
            .iter()
            .chain(self.manual.iter())
            .any(|job| job.id == id)
    }
    fn cancel(&mut self, id: &str) {
        if self.auto.as_ref().is_some_and(|j| j.id == id) {
            self.auto = None
        }
        if self.manual.as_ref().is_some_and(|j| j.id == id) {
            self.manual = None
        }
    }
    pub fn edit_query(&mut self) {
        // Results (including in-flight selections) belong to a specific search.
        // Keep the current sheet active until a new version is actually selected.
        self.manual = None;
        self.matches.clear();
        self.message.clear();
    }
    fn reset_view(&mut self) {
        self.view = None;
        self.searching = false;
        self.query.clear();
        self.edit_query();
    }
}
impl Music {
    pub fn read_sheet(&self, t: &Track) -> Sheet {
        read(t, &pref(&self.s, &t.id), self.profile.as_deref())
    }
    pub fn read_lyrics(&mut self) {
        self.lyrics = self.read_sheet(self.current());
    }
    pub fn lyric_time(&self) -> f32 {
        self.position() - self.offset_seconds(&self.current().id)
    }
    pub fn offset_seconds(&self, id: &str) -> f32 {
        self.s
            .lyrics_preferences
            .get(id)
            .map_or(0., |p| p.offset as f32 / 1000.)
    }
    pub fn open_lyrics(&mut self, id: Option<String>) {
        self.lrc.reset_view();
        if let Some(t) = id
            .as_deref()
            .and_then(|id| self.track(id))
            .filter(|t| t.id != self.current().id)
        {
            self.lrc.view = Some((t.id.clone(), self.read_sheet(t)));
        }
        self.panel = Panel::Lyrics;
    }
    pub fn begin_lyrics(&mut self) {
        self.begin_lyrics_with(|track| {
            if online::song_id(&track).is_some() {
                return fetch(&track);
            }
            for candidate in candidates(&track)?.iter().take(3) {
                if let Ok(text) = fetch(candidate) {
                    return Ok(text);
                }
            }
            Err("未匹配到同一版本的同步歌词，可手动搜索".into())
        })
    }
    fn begin_lyrics_with(
        &mut self,
        lookup: impl FnOnce(Track) -> Result<ResultData, String> + Send + 'static,
    ) {
        // A superseded request has no receiver. Cool down only completed misses,
        // never suppress the next request for a track that was quickly skipped.
        if let Some(job) = self.lrc.auto.take() {
            self.lrc.attempts.remove(&job.id);
        }
        let track = self.current().clone();
        self.lrc
            .attempts
            .retain(|_, at| at.elapsed() < Duration::from_secs(120));
        if self.save_error.is_some()
            || self.profile.is_none()
            || !eligible(&track, &self.s, !self.lyrics.is_empty())
            || self.lrc.attempts.contains_key(&track.id)
            || self.lrc.pending(&track.id)
        {
            return;
        }
        self.lrc.attempts.insert(track.id.clone(), Instant::now());
        self.lrc.auto = Some(Job::start(track.id.clone(), move || lookup(track)))
    }
    pub fn set_private(&mut self, private: bool) {
        if self.s.private == private {
            return;
        }
        self.s.private = private;
        self.changed();
        if private {
            if let Some(job) = self.lrc.auto.take() {
                self.lrc.attempts.remove(&job.id);
            }
        } else if self.loaded {
            self.begin_lyrics()
        }
    }
    pub fn set_auto_lyrics(&mut self, enabled: bool) {
        self.s.auto_lyrics = enabled;
        self.changed();
        if enabled {
            self.lrc.attempts.remove(&self.current().id.clone());
            self.begin_lyrics()
        } else {
            self.lrc.auto = None
        }
    }
    pub fn find_lyrics(&mut self, id: &str) {
        let query = self.lrc.query.trim().to_owned();
        if query.is_empty() {
            self.lrc.message = "请先填写歌名或歌手".into();
            return;
        }
        self.lrc.cancel(id);
        self.lrc.attempts.remove(id);
        self.lrc.searching = true;
        self.lrc.matches.clear();
        self.lrc.message = "正在查询歌词版本…".into();
        self.lrc.manual = Some(Job::start(id.to_owned(), move || {
            online::search(&query, 12).map(ResultData::List)
        }));
    }
    pub fn select_lyrics(&mut self, id: &str, selected: Track) {
        self.lrc.cancel(id);
        self.lrc.message = "正在读取所选版本…".into();
        self.lrc.manual = Some(Job::start(id.to_owned(), move || fetch(&selected)));
    }
    pub fn attach_for(&mut self, id: &str, path: PathBuf) {
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("lrc"))
        {
            self.notify("请选择 .lrc 歌词");
            return;
        }
        let Some(text) = library::lyric_text(&path) else {
            self.notify("无法读取歌词文件");
            return;
        };
        self.apply_lyrics(id, &text, "手动导入 LRC".into(), true);
    }
    pub fn attach(&mut self, path: PathBuf) {
        let id = self.current().id.clone();
        self.open_lyrics(None);
        self.attach_for(&id, path);
    }
    fn refresh_lyrics(&mut self, id: &str) {
        if self.current().id == id {
            self.read_lyrics()
        }
        if self.lrc.view.as_ref().is_some_and(|(s, _)| s == id) {
            self.lrc.view = self.track(id).map(|t| (id.to_string(), self.read_sheet(t)));
        }
        self.discovery.invalidate();
        self.changed();
    }
    fn apply_lyrics(&mut self, id: &str, text: &str, source: String, manual: bool) {
        if self.track(id).is_none() {
            return;
        }
        if !manual
            && (self.s.private
                || !self.s.auto_lyrics
                || self.current().id != id
                || !self.lyrics.is_empty()
                || pref(&self.s, id).disabled)
        {
            return;
        }
        if self.save_error.is_some() {
            if manual {
                self.notify("当前存档已保护，无法修改歌词")
            }
            return;
        }
        let Some(dir) = &self.profile else {
            self.notify("无法确定歌词缓存目录");
            return;
        };
        match store(dir, text) {
            Ok(key) => {
                self.lrc.cancel(id);
                self.lrc.attempts.remove(id);
                let entry = self.s.lyrics_preferences.entry(id.into()).or_default();
                entry.file = Some(key);
                entry.description = source;
                entry.disabled = false;
                entry.manual = manual;
                entry.offset = 0;
                self.refresh_lyrics(id);
                if self.lrc.view.as_ref().is_none_or(|v| v.0 == id)
                    && (manual || !self.lrc.searching)
                {
                    self.lrc.searching = false;
                    self.lrc.message.clear();
                    self.lrc.matches.clear();
                }
                self.notify(if manual {
                    "已更新同步歌词"
                } else {
                    "已自动匹配同步歌词"
                })
            }
            Err(e) => {
                if manual {
                    self.notify(e)
                }
            }
        }
    }
    pub fn detach_lyrics(&mut self, id: &str) {
        self.lrc.cancel(id);
        let old = self.s.lyrics_preferences.remove(id).unwrap_or_default();
        if old.file.is_none() {
            if let Some(t) = self.s.tracks.iter_mut().find(|t| t.id == id) {
                t.lyrics = None
            }
        }
        self.s.lyrics_preferences.insert(
            id.into(),
            Preference {
                disabled: true,
                ..Default::default()
            },
        );
        self.refresh_lyrics(id);
        self.notify("已解除此关联，原文件保留");
    }
    pub fn retry_lyrics(&mut self) {
        let id = self.current().id.clone();
        self.s
            .lyrics_preferences
            .entry(id.clone())
            .or_default()
            .disabled = false;
        self.lrc.attempts.remove(&id);
        self.changed();
        if self.s.private || !self.s.auto_lyrics {
            self.notify("当前已暂停自动匹配，可手动搜索")
        } else {
            self.begin_lyrics()
        }
    }
    pub fn poll_lyrics(&mut self) {
        if self.s.private || !self.s.auto_lyrics {
            if let Some(job) = self.lrc.auto.take() {
                self.lrc.attempts.remove(&job.id);
            }
        }
        if let Some((id, result)) = Job::poll(&mut self.lrc.auto) {
            match result {
                Ok(ResultData::Text(text, description)) => {
                    self.apply_lyrics(&id, &text, description, false)
                }
                Err(e)
                    if self.current().id == id
                        && self.lrc.view.is_none()
                        && !self.lrc.searching =>
                {
                    self.lrc.message = e
                }
                _ => {}
            }
        }
        if let Some((id, r)) = Job::poll(&mut self.lrc.manual) {
            let viewed = self
                .lrc
                .view
                .as_ref()
                .map_or(self.current().id.as_str(), |(id, _)| id.as_str());
            if viewed != id {
                return;
            }
            match r {
                Ok(ResultData::List(list)) => {
                    self.lrc.matches = list;
                    self.lrc.message = "选择与录音一致的版本来加载同步歌词".into()
                }
                Ok(ResultData::Text(text, source)) => self.apply_lyrics(&id, &text, source, true),
                Err(e) => self.lrc.message = e,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(title: &str, artist: &str, duration: f32) -> Track {
        Track {
            title: title.into(),
            artist: artist.into(),
            duration,
            path: Some("test.wav".into()),
            id: "local".into(),
            ..Default::default()
        }
    }
    #[test]
    fn scoring_respects_versions_artists_and_duration() {
        let t = song("晨光", "甲 / 乙", 200.);
        assert!(recording_score(&t, &song("晨光", "丙", 200.)).is_none());
        assert!(recording_score(&t, &song("晨光", "甲", 207.)).is_none());
        for version in ["Live", "翻唱", "Remix", "伴奏", "现场"] {
            assert!(recording_score(&t, &song(&format!("晨光（{version}）"), "甲", 200.)).is_none())
        }
        assert!(
            recording_score(&t, &song("晨光", "甲、乙", 200.))
                > recording_score(&t, &song("晨光", "甲", 202.))
        );
        assert!(recording_score(&song("晨光", "未知歌手", 0.), &t).is_none());
        assert!(recording_score(&song("晨光", "未知歌手", 200.4), &t).is_some());
        assert!(recording_score(&song("晨光", "甲", 0.), &t).is_some());
    }
    #[test]
    fn rankings_handle_localized_editions_and_reject_ambiguous_title_only_files() {
        let t = song("测试曲（现场）", "甲", 100.);
        let picks = rank_candidates(
            &t,
            vec![
                song("测试曲", "甲", 100.),
                song("测试曲 (Live)", "甲", 101.),
            ],
        );
        assert_eq!(picks.len(), 1);
        let t = song("测试曲", "未知歌手", 150.);
        assert!(rank_candidates(
            &t,
            vec![song("测试曲", "甲", 150.), song("测试曲", "乙", 150.1)]
        )
        .is_empty());
        let t = song("测试曲", "甲 / 乙", 150.);
        assert_eq!(query(&t), "测试曲 甲");
    }
    #[test]
    fn automatic_worker_applies_once_and_ignores_superseded_tracks_and_private_sessions() {
        let dir =
            std::env::temp_dir().join(format!("shengyu-lrc-worker-{}", rand::random::<u64>()));
        let mut first = song("测试第一首", "甲", 100.);
        first.id = "test-1".into();
        let mut second = song("测试第二首", "乙", 100.);
        second.id = "test-2".into();
        let mut app = Music::from_state(
            State {
                tracks: vec![first, second],
                current: Some("test-1".into()),
                ..Default::default()
            },
            None,
        );
        app.profile = Some(dir.clone());
        let (tx, rx) = mpsc::channel();
        app.begin_lyrics_with(move |_| {
            let _ = rx.recv_timeout(Duration::from_secs(2));
            Ok(ResultData::Text("[00:00]第一首".into(), "test".into()))
        });
        assert!(app.lrc.pending("test-1"));
        app.s.current = Some("test-2".into());
        app.read_lyrics();
        app.begin_lyrics_with(|_| Ok(ResultData::Text("[00:10]第二首".into(), "test".into())));
        let _ = tx.send(());
        for _ in 0..250 {
            app.poll_lyrics();
            if !app.lrc.pending("test-2") {
                break;
            }
            std::thread::sleep(Duration::from_millis(4))
        }
        assert_eq!(app.lyrics[0].1, "第二首");
        assert!(pref(&app.s, "test-2").file.is_some());
        assert!(!app.s.lyrics_preferences.contains_key("test-1"));
        app.begin_lyrics_with(|_| panic!("a cached sheet must not be looked up"));
        assert!(!app.lrc.pending("test-2"));
        app.s.current = Some("test-1".into());
        app.read_lyrics();
        app.begin_lyrics_with(|_| Ok(ResultData::Text("[00:00]私密模式".into(), "test".into())));
        app.s.private = true;
        app.poll_lyrics();
        assert!(app.lyrics.is_empty());
        assert!(!app.s.lyrics_preferences.contains_key("test-1"));
        let key = pref(&app.s, "test-2").file.unwrap();
        std::fs::remove_file(file_in(&dir, key)).unwrap();
        std::fs::remove_dir(dir.join("lyrics")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn editing_version_query_discards_old_candidates_and_late_selection() {
        let mut app = Music::from_state(Default::default(), None);
        let id = app.current().id.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        app.lrc.searching = true;
        app.lrc.query = "新版".into();
        app.lrc.manual = Some(Job { id: id.clone(), rx });
        app.lrc.matches.push(song("旧版", "甲", 98.));
        app.lrc.message = "旧结果".into();
        app.lrc.edit_query();
        assert!(tx
            .send(Ok(ResultData::Text("[00:00]测试".into(), "旧版本".into())))
            .is_err());
        app.poll_lyrics();
        assert!(app.lrc.searching);
        assert_eq!(app.lrc.query, "新版");
        assert!(app.lrc.matches.is_empty());
        assert!(app.lrc.message.is_empty());
        assert!(!app.lrc.pending(&id));
        assert!(!app.s.lyrics_preferences.contains_key(&id));
    }
    #[test]
    fn automatic_result_never_closes_manual_search_for_a_different_song() {
        let dir =
            std::env::temp_dir().join(format!("shengyu-lyric-view-{}", rand::random::<u64>()));
        let track = song("甲歌", "甲", 100.);
        let mut app = Music::from_state(
            State {
                tracks: vec![track],
                current: Some("local".into()),
                ..Default::default()
            },
            None,
        );
        app.profile = Some(dir.clone());
        app.open_lyrics(Some("editor-2".into()));
        app.lrc.searching = true;
        app.lrc.message = "版本选择".into();
        app.apply_lyrics("local", "[00:01]测试", "auto".into(), false);
        assert_eq!(app.lyrics.len(), 1);
        assert!(app.lrc.searching);
        assert_eq!(app.lrc.message, "版本选择");
        assert_eq!(app.lrc.view.as_ref().unwrap().0, "editor-2");
        std::fs::remove_file(file_in(&dir, pref(&app.s, "local").file.unwrap())).unwrap();
        std::fs::remove_dir(dir.join("lyrics")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn title_only_ambiguity_checks_all_candidates_and_edition_suffixes() {
        let t = song("测试曲", "未知歌手", 150.);
        assert!(rank_candidates(
            &t,
            vec![
                song("测试曲", "甲", 150.),
                song("测试曲", "甲", 150.1),
                song("测试曲", "乙", 150.2)
            ]
        )
        .is_empty());
        let ranked = rank_candidates(
            &t,
            vec![song("测试曲", "乙", 151.1), song("测试曲", "甲", 150.)],
        );
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].artist, "甲");
        assert!(recording_score(
            &song("测试曲 - Live", "甲", 150.),
            &song("测试曲（现场）", "甲", 150.)
        )
        .is_some());
        assert!(recording_score(&t, &song("测试曲（演唱会）", "甲", 150.)).is_none());
        assert!(!eligible(
            &song("编号", "未知歌手", 0.),
            &State::default(),
            false
        ));
    }
    #[test]
    fn enhanced_lrc_preserves_utf8_boundaries_and_repeated_cues() {
        let sheet = parse("[offset:80]\n[00:01][00:07]<00:01>测试<00:02>文字<00:03>\n[00:05]abc");
        assert_eq!(sheet.len(), 3);
        assert_eq!(sheet.current(0.), None);
        assert_eq!(&sheet[0].1[..sheet.sung(0, 1.1).unwrap()], "测试");
        assert_eq!(sheet.sung(0, 2.1), Some(12));
        assert_eq!(sheet.sung(2, 7.2), Some(6));
        assert_eq!(sheet.sung(1, 6.), None);
    }
    #[test]
    fn cached_bindings_round_trip_and_never_clobber_sidecars() {
        let root = std::env::temp_dir().join(format!(
            "shengyu-lyrics-{}-{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap()
        ));
        std::fs::create_dir(&root).unwrap();
        let original = root.join("original.lrc");
        std::fs::write(&original, "[00:00]侧车").unwrap();
        let mut t = song("测试", "艺人", 10.);
        t.lyrics = Some(original.clone());
        let mut s = State::default();
        s.tracks.push(t.clone());
        s.current = Some(t.id.clone());
        let mut app = Music::from_state(s, None);
        app.profile = Some(root.clone());
        app.apply_lyrics("local", "[00:00]迟到的自动结果", "auto".into(), false);
        assert_eq!(app.lyrics[0].1, "侧车");
        app.apply_lyrics("local", "[00:00]手动选择", "manual".into(), true);
        assert_eq!(app.lyrics[0].1, "手动选择");
        app.apply_lyrics("local", "[00:00]迟到的自动结果", "auto".into(), false);
        assert_eq!(app.lyrics[0].1, "手动选择");
        let state: State = serde_json::from_slice(&serde_json::to_vec(&app.s).unwrap()).unwrap();
        let sheet = read(&t, &pref(&state, "local"), Some(&root));
        assert_eq!(sheet[0].1, "手动选择");
        app.detach_lyrics("local");
        assert_eq!(app.lyrics[0].1, "侧车");
        assert_eq!(std::fs::read_to_string(original).unwrap(), "[00:00]侧车");
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn auto_never_sends_radio_demo_private_or_bound_tracks() {
        let mut s = State::default();
        let t = song("标题", "艺人", 8.);
        assert!(eligible(&t, &s, false));
        assert!(!eligible(&t, &s, true));
        s.private = true;
        assert!(!eligible(&t, &s, false));
        s.private = false;
        assert!(!eligible(&online::demos()[0], &s, false));
        assert!(!eligible(
            &Track {
                id: "cnr-radio".into(),
                ..t.clone()
            },
            &s,
            false
        ));
        s.auto_lyrics = false;
        assert!(!eligible(&t, &s, false));
    }
}

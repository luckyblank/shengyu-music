//! Playback transitions. Only a successfully prepared source can replace the
//! current item, commit a queue, increment listening counts or trigger lyrics.
use crate::{
    broadcast,
    library::Track,
    model::{front, next_index, same_recording, Music, Page, Panel},
    online,
    streaming::{Clock, Job, Prepared},
};
use chrono::Local;
use rand::seq::SliceRandom;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};
struct Attempt {
    id: String,
    queue: Option<Vec<String>>,
    seek: f32,
    fade: f32,
    auto: bool,
}
struct Pending {
    attempt: Attempt,
    job: Job,
    started: Instant,
}
struct StationLoad {
    attempt: Attempt,
    stream: broadcast::BroadcastSource,
    started: Instant,
}
struct Preload {
    id: String,
    job: Job,
    ready: Option<Prepared>,
    failed: bool,
}
#[derive(Default)]
pub struct Playback {
    pub local: HashMap<String, String>,
    pub blocked: HashMap<String, Instant>,
    pub checked: HashMap<String, Instant>,
    pub failed: Option<(String, String)>,
    pub catalog_error: Option<String>,
    connecting: Option<StationLoad>,
    pending: Option<Pending>,
    preload: Option<Preload>,
    clock: Option<Clock>,
    skipped: HashSet<String>,
    covers: Vec<(String, Receiver<Option<PathBuf>>)>,
    fetched: HashSet<String>,
    next_up: Option<String>,
}
impl Playback {
    pub fn rebuild(&mut self, tracks: &[Track]) {
        self.local.clear();
        let mut titles: HashMap<String, Vec<&Track>> = HashMap::new();
        let norm = |s: &str| s.to_lowercase().replace(' ', "");
        for t in tracks.iter().filter(|t| t.path.is_some() && !t.missing) {
            titles.entry(norm(&t.title)).or_default().push(t)
        }
        for track in tracks.iter().filter(|t| online::online(t)) {
            let title = norm(&track.title);
            let artist = norm(&track.artist);
            let keys = [
                title.clone(),
                format!("{artist}-{title}"),
                format!("{title}-{artist}"),
            ];
            if let Some(local) = keys
                .iter()
                .filter_map(|k| titles.get(k))
                .flatten()
                .find(|local| {
                    same_recording(track, local)
                        && (track.duration <= 0.
                            || local.duration <= 0.
                            || (track.duration - local.duration).abs() <= 6.)
                })
            {
                self.local.insert(track.id.clone(), local.id.clone());
            }
        }
    }
    pub fn loading(&self) -> Option<&str> {
        self.pending
            .as_ref()
            .map(|p| p.attempt.id.as_str())
            .or_else(|| self.connecting.as_ref().map(|p| p.attempt.id.as_str()))
    }
    pub fn buffering(&self) -> bool {
        self.clock.as_ref().is_some_and(Clock::buffering)
    }
    pub fn blocked(&self, id: &str) -> bool {
        self.blocked
            .get(id)
            .is_some_and(|stamp| stamp.elapsed() < Duration::from_secs(480))
    }
    pub fn checked(&self, id: &str) -> bool {
        self.checked
            .get(id)
            .is_some_and(|stamp| stamp.elapsed() < Duration::from_secs(480))
    }
    fn mark_access(&mut self, id: &str, allowed: bool) {
        if allowed {
            self.blocked.remove(id);
            self.checked.insert(id.into(), Instant::now());
        } else {
            self.checked.remove(id);
            self.blocked.insert(id.into(), Instant::now());
        }
    }
    fn cancel(&mut self) {
        self.connecting = None;
        self.pending = None;
        self.preload = None;
    }
}
impl Music {
    pub fn playback_key(&self, id: &str) -> Option<String> {
        self.resolve(id).or_else(|| {
            let track = self.track(id)?;
            (online::online(track) && !self.playback.blocked(id)).then(|| id.to_owned())
        })
    }
    pub fn source_label(&self, t: &Track) -> &'static str {
        if t.missing {
            "文件暂不可用"
        } else if t.demo.is_some() {
            "内置试听"
        } else if t.id.starts_with("cnr-") {
            "电台直播"
        } else if t.path.is_some() {
            "本地音源"
        } else if self.playback.local.contains_key(&t.id) {
            "已匹配本地"
        } else if !online::online(t) || self.playback.blocked(&t.id) {
            "暂无音源"
        } else if self.playback.loading() == Some(&t.id) {
            "正在连接…"
        } else if self.playback.checked(&t.id) {
            "在线可播"
        } else {
            "在线 · 点击验证"
        }
    }
    pub fn position(&self) -> f32 {
        if !self.loaded {
            return self.s.position;
        }
        self.playback
            .clock
            .as_ref()
            .map_or_else(|| self.audio.position(), Clock::position)
    }
    pub fn seek(&mut self, to: f32) {
        if !to.is_finite() || self.current().id.starts_with("cnr-") {
            return;
        }
        let target = if self.current().duration > 0. {
            to.clamp(0., self.current().duration)
        } else {
            to.max(0.)
        };
        self.playback.cancel();
        if self.loaded {
            if let Err(e) = self.audio.seek(target) {
                self.notify(e);
                return;
            }
        }
        self.s.position = target;
        self.changed()
    }
    pub fn toggle(&mut self) {
        if self.playback.loading().is_some() {
            self.playback.cancel();
            self.notify("已取消加载");
            return;
        }
        if !self.loaded {
            let key = self.current().id.clone();
            self.start_attempt(Attempt {
                id: key,
                seek: self.s.position,
                queue: None,
                auto: false,
                fade: 0.,
            });
        } else if self.audio.playing() {
            self.playback.cancel();
            self.audio.pause();
            self.changed()
        } else {
            self.audio.resume()
        }
    }
    /// Explicit play-all requests may skip unavailable entries. A direct row
    /// click must only attempt that recording, never replace it with another.
    pub fn start_set(&mut self, ids: Vec<String>) {
        self.playback.cancel();
        self.playback.failed = None;
        self.playback.skipped.clear();
        let Some(id) = ids.first().cloned() else {
            self.notify("没有可播放的歌曲");
            return;
        };
        self.start_attempt(Attempt {
            id,
            seek: 0.,
            queue: Some(ids),
            auto: true,
            fade: 0.,
        });
    }
    pub fn list(&mut self, list: Vec<String>, at: usize) {
        self.list_at(list, at, 0.)
    }
    pub fn list_at(&mut self, list: Vec<String>, at: usize, seek: f32) {
        let Some(id) = list.get(at).cloned() else {
            self.notify("暂无歌曲，请先导入或搜索音乐");
            return;
        };
        let mut seen = HashSet::new();
        let ids = list
            .iter()
            .filter_map(|s| self.playback_key(s))
            .filter(|id| seen.insert(id.clone()))
            .collect::<Vec<_>>();
        self.start_attempt(Attempt {
            id,
            seek,
            queue: Some(ids),
            auto: false,
            fade: 0.,
        });
    }
    pub fn play(&mut self, id: &str, fade: f32) -> bool {
        self.start_attempt(Attempt {
            id: id.into(),
            seek: 0.,
            queue: None,
            auto: false,
            fade,
        })
    }
    pub fn retry_track(&mut self, id: &str) {
        self.playback.blocked.remove(id);
        self.playback.failed = None;
        self.panel = Panel::None;
        let seek = if !self.loaded && self.s.current.as_deref() == Some(id) {
            self.s.position
        } else {
            0.
        };
        self.start_attempt(Attempt {
            id: id.into(),
            seek,
            queue: None,
            auto: false,
            fade: 0.,
        });
    }
    fn start_attempt(&mut self, mut a: Attempt) -> bool {
        if !a.auto {
            self.playback.connecting = None;
            self.playback.pending = None;
            if !self.playback.preload.as_ref().is_some_and(|p| p.id == a.id) {
                self.playback.preload = None;
            }
            self.playback.skipped.clear();
            self.playback.failed = None;
        }
        let Some(key) = self.playback_key(&a.id) else {
            if !a.auto && self.track(&a.id).is_some() {
                self.target = a.id;
                self.panel = Panel::Metadata
            } else if !a.auto {
                self.notify("曲目记录已不可用")
            }
            return false;
        };
        a.id = key;
        let Some(t) = self.track(&a.id).cloned() else {
            return false;
        };
        let result = if let Some(i) = t.demo {
            self.audio.demo(i, t.duration, 0.)
        } else if let Some(code) = t.id.strip_prefix("cnr-") {
            match broadcast::open(code) {
                Ok(stream) => {
                    self.playback.connecting = Some(StationLoad {
                        attempt: a,
                        stream,
                        started: Instant::now(),
                    });
                    return true;
                }
                Err(error) => Err(error),
            }
        } else if t.path.is_some() || online::online(&t) {
            if let Some(warm) = self
                .playback
                .preload
                .take()
                .filter(|p| p.id == a.id && !p.failed)
            {
                if let Some(prepared) = warm.ready {
                    return self.start_prepared(a, prepared);
                }
                self.playback.pending = Some(Pending {
                    attempt: a,
                    job: warm.job,
                    started: Instant::now(),
                });
            } else {
                self.playback.pending = Some(Pending {
                    attempt: a,
                    job: Job::start(t),
                    started: Instant::now(),
                });
            }
            return true;
        } else {
            Err("未找到音频".to_owned())
        };
        if let Err(e) = result {
            self.failed_attempt(a, e);
            return false;
        }
        self.commit_play(a, None);
        true
    }
    fn start_prepared(&mut self, a: Attempt, ready: Prepared) -> bool {
        let clock = ready.stream.clock.clone();
        if let Err(e) = self.audio.buffered(ready.stream, a.fade) {
            self.failed_attempt(a, e);
            return false;
        }
        if let Some(id) = ready.id.filter(|&id| id != 0) {
            if let Some(t) = self.s.tracks.iter_mut().find(|t| t.id == a.id) {
                t.service_id = Some(id)
            }
            self.playback.mark_access(&a.id, true);
        }
        self.commit_play(a, Some(clock));
        true
    }
    fn commit_play(&mut self, a: Attempt, clock: Option<Clock>) {
        self.playback.cancel();
        self.playback.clock = clock;
        self.playback.failed = None;
        self.playback.skipped.clear();
        self.playback.next_up = None;
        if let Some(ids) = a.queue {
            self.s.queue = ids;
            self.shuffle.clear()
        }
        let key = a.id;
        self.s.current = Some(key.clone());
        self.loaded = true;
        self.s.position = 0.;
        if !self.s.queue.contains(&key) {
            self.s.queue.push(key.clone());
            self.shuffle.clear()
        }
        if !self.s.private {
            front(&mut self.s.recent, &key, 300);
            if !key.starts_with("cnr-") {
                self.s.log.push((Local::now().timestamp(), key.clone()));
                let extra = self.s.log.len().saturating_sub(80000);
                self.s.imported_stats.records = self.s.imported_stats.records.saturating_sub(extra);
                self.s.log.drain(0..extra);
            }
        }
        let d = self.audio.duration();
        if d > 0. {
            if let Some(t) = self.s.tracks.iter_mut().find(|t| t.id == key) {
                t.duration = d
            }
        }
        if a.seek > 0. && a.seek < self.current().duration {
            self.seek(a.seek)
        }
        if self.lrc.view.is_none() {
            self.lrc.edit_query();
            self.lrc.searching = false;
            self.lrc.query.clear()
        }
        self.read_lyrics();
        self.begin_lyrics();
        self.changed();
    }
    fn failed_attempt(&mut self, a: Attempt, e: String) {
        if e == online::RESTRICTED {
            self.playback.mark_access(&a.id, false);
        } else {
            self.playback.checked.remove(&a.id);
        }
        self.discovery.daily_cache = None;
        self.playback.failed = Some((a.id.clone(), e.clone()));
        self.notify(e);
        if a.auto {
            self.playback.skipped.insert(a.id);
            if let Some(mut remaining) = a.queue {
                remaining.retain(|id| {
                    !self.playback.skipped.contains(id) && self.playback_key(id).is_some()
                });
                // Cap consecutive retries and never replace the previous queue
                // or stop an existing song if the requested list cannot start.
                if self.playback.skipped.len() < 12 {
                    if let Some(id) = remaining.first().cloned() {
                        self.notify(format!(
                            "已跳过 {} 首暂不可用的歌曲",
                            self.playback.skipped.len()
                        ));
                        self.start_attempt(Attempt {
                            id,
                            seek: 0.,
                            queue: Some(remaining),
                            auto: true,
                            fade: 0.,
                        });
                        return;
                    }
                }
                self.playback.skipped.clear();
                return;
            }
            if self.playback.skipped.len() >= self.s.queue.len().min(12) || self.s.mode == 2 {
                self.stop();
            }
        }
    }
    fn next_key(&mut self, delta: i32, automatic: bool, consume: bool) -> Option<String> {
        let n = self.s.queue.len();
        if n == 0 {
            return None;
        }
        let current = self.s.current.as_deref();
        if delta > 0 {
            if let Some(next) = self.playback.next_up.as_ref().filter(|id| {
                self.s.queue.contains(id)
                    && !self.playback.skipped.contains(*id)
                    && self.playback_key(id).is_some()
            }) {
                return Some(next.clone());
            }
        }
        if self.s.mode == 3 && n > 1 {
            if self.shuffle.is_empty() {
                self.shuffle = self
                    .s
                    .queue
                    .iter()
                    .filter(|id| {
                        Some(id.as_str()) != current && !self.playback.skipped.contains(*id)
                    })
                    .cloned()
                    .collect();
                self.shuffle.shuffle(&mut rand::thread_rng());
            }
            while let Some(id) = self.shuffle.last() {
                if self.playback.skipped.contains(id) || self.playback_key(id).is_none() {
                    self.shuffle.pop();
                    continue;
                }
                return if consume {
                    self.shuffle.pop()
                } else {
                    Some(id.clone())
                };
            }
            return None;
        }
        let mut i = self
            .s
            .queue
            .iter()
            .position(|id| Some(id.as_str()) == current);
        for _ in 0..n {
            let j = if let Some(at) = i {
                next_index(at, n, self.s.mode, delta, automatic)?
            } else if delta > 0 {
                0
            } else {
                n - 1
            };
            let key = &self.s.queue[j];
            if !self.playback.skipped.contains(key) && self.playback_key(key).is_some() {
                return Some(key.clone());
            }
            i = Some(j);
        }
        None
    }
    pub fn advance(&mut self, delta: i32, auto: bool) {
        if !auto {
            self.playback.cancel();
            self.playback.skipped.clear()
        }
        let Some(id) = self.next_key(delta, auto, true) else {
            if auto {
                self.stop()
            }
            return;
        };
        let fade = if auto && !self.audio.finished() {
            self.s
                .fade
                .min((self.current().duration - self.position()).max(0.))
        } else {
            0.
        };
        self.start_attempt(Attempt {
            id,
            seek: 0.,
            fade,
            queue: None,
            auto,
        });
    }
    pub fn reset_queue(&mut self) {
        self.playback.cancel();
        self.playback.next_up = None;
        self.shuffle.clear();
        self.changed()
    }
    pub fn enqueue(&mut self, id: &str, next: bool) {
        let Some(id) = self.playback_key(id) else {
            self.target = id.into();
            self.panel = Panel::Metadata;
            return;
        };
        if self.s.current.as_ref() != Some(&id) {
            self.s.queue.retain(|s| *s != id);
            let index = if next {
                self.s
                    .queue
                    .iter()
                    .position(|s| Some(s) == self.s.current.as_ref())
                    .map_or(0, |i| i + 1)
            } else {
                self.s.queue.len()
            };
            self.s.queue.insert(index, id.clone());
            self.reset_queue();
            if next {
                self.playback.next_up = Some(id)
            }
            self.notify(if next {
                "已设为下一首"
            } else {
                "已加入播放队列"
            });
        }
        self.panel = Panel::None
    }
    pub fn stop(&mut self) {
        self.playback.cancel();
        self.playback.clock = None;
        self.audio.stop();
        self.loaded = false;
        self.s.position = 0.;
        self.changed()
    }
    fn background_next(&mut self) {
        if self.s.fade <= 0.
            || self.s.mode == 2
            || self.current().demo.is_some()
            || self.current().id.starts_with("cnr-")
            || self.current().duration < 2.
            || self.playback.buffering()
        {
            return;
        }
        let left = self.current().duration - self.position();
        let window = self.s.fade.min(self.current().duration / 2.);
        if left > window + 5. {
            return;
        }
        let Some(id) = self.next_key(1, true, false) else {
            return;
        };
        let Some(next) = self.playback_key(&id).and_then(|k| self.track(&k)).cloned() else {
            return;
        };
        if next.demo.is_some() || next.id.starts_with("cnr-") || next.id == self.current().id {
            return;
        }
        if next.path.is_some() || online::online(&next) {
            if self
                .playback
                .preload
                .as_ref()
                .is_none_or(|p| p.id != next.id)
            {
                self.playback.preload = Some(Preload {
                    id: next.id.clone(),
                    job: Job::start(next),
                    ready: None,
                    failed: false,
                });
            }
            if let Some(pre) = self.playback.preload.as_mut() {
                if pre.ready.is_none() && !pre.failed {
                    match pre.job.poll() {
                        Some(Ok(prepared)) => pre.ready = Some(prepared),
                        Some(Err(_)) => pre.failed = true,
                        None => {}
                    }
                }
                if pre.ready.is_none() {
                    return;
                }
            }
        }
        if left <= window {
            self.advance(1, true)
        }
    }
    pub fn tick_playback(&mut self) {
        self.audio.tick();
        let sleep_gain = self.sleep.map_or(1., |end| {
            (end.saturating_duration_since(Instant::now()).as_secs_f32() / 5.).min(1.)
        });
        self.audio.set_sleep_gain(sleep_gain);
        if self.sleep.is_some_and(|end| Instant::now() >= end) {
            self.sleep = None;
            self.playback.cancel();
            self.audio.pause();
            self.notify("睡眠定时结束，已暂停播放");
            return;
        }
        if let Some(mut radio) = self.playback.connecting.take() {
            let state = if radio.started.elapsed() > Duration::from_secs(30) {
                Err("电台连接超时，请重试".into())
            } else {
                radio.stream.try_prime()
            };
            match state {
                Ok(false) => self.playback.connecting = Some(radio),
                Ok(true) => match self.audio.stream(radio.stream) {
                    Ok(()) => self.commit_play(radio.attempt, None),
                    Err(e) => self.failed_attempt(radio.attempt, e),
                },
                Err(e) => self.failed_attempt(radio.attempt, e),
            }
            return;
        }
        if let Some(mut pending) = self.playback.pending.take() {
            let result = if pending.started.elapsed() > Duration::from_secs(30) {
                Some(Err("加载超时，请点击重试".into()))
            } else {
                pending.job.poll()
            };
            match result {
                None => self.playback.pending = Some(pending),
                Some(Ok(src)) => {
                    self.start_prepared(pending.attempt, src);
                }
                Some(Err(e)) => self.failed_attempt(pending.attempt, e),
            }
            return;
        }
        if !self.loaded {
            return;
        }
        if self.audio.finished() {
            if self.current().id.starts_with("cnr-") {
                let id = self.current().id.clone();
                self.playback.failed = Some((id, "电台直播已中断".into()));
                self.stop();
                self.notify("直播已中断，请重试")
            } else if let Some(e) = self.playback.clock.as_ref().and_then(Clock::error) {
                let id = self.current().id.clone();
                let resume = self.position();
                self.playback.failed = Some((id, e.clone()));
                self.stop();
                self.s.position = resume;
                self.notify(e)
            } else {
                self.advance(1, true)
            }
        } else if self.audio.playing() {
            self.background_next()
        }
    }
    pub fn restore_board(&mut self) {
        self.board = self
            .s
            .charts
            .get(&self.chart)
            .map(|b| {
                b.ids
                    .iter()
                    .filter(|id| self.track(id).is_some())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn request(&mut self, chart: Option<usize>) {
        self.request_catalog(chart, false)
    }
    pub fn request_catalog(&mut self, chart: Option<usize>, refresh: bool) {
        self.playback.catalog_error = None;
        if let Some(i) = chart {
            if i >= online::CHARTS.len() {
                return;
            }
            self.chart = i;
            self.restore_board();
            self.request = None;
            if !refresh
                && !self.board.is_empty()
                && self
                    .s
                    .charts
                    .get(&i)
                    .is_some_and(|b| b.fresh(Local::now().timestamp()))
            {
                return;
            }
        }
        let query = self.query.clone();
        let q = query.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(online::catalog(chart, &q));
        });
        self.request = Some((chart, query, rx));
    }
    fn take_catalog(&mut self, chart: Option<usize>, c: online::Catalog) {
        // A chart omits restricted rows. Revoke earlier confirmations for
        // these IDs as well, including editor cards mapped to the same recording.
        let mut access = HashMap::new();
        if c.checked {
            access.extend(
                c.tracks
                    .iter()
                    .filter_map(online::song_id)
                    .map(|n| (n, true)),
            );
            access.extend(c.restricted.iter().map(|&n| (n, false)));
        }
        let mut ids = Vec::new();
        for t in c.tracks {
            ids.push(t.id.clone());
            if let Some(old) = self.s.tracks.iter_mut().find(|old| old.id == t.id) {
                if !t.artwork.is_empty() {
                    old.artwork = t.artwork
                }
                old.popularity = t.popularity;
                if t.duration > 0. {
                    old.duration = t.duration
                }
                old.title = t.title;
                old.artist = t.artist;
                old.album = t.album;
            } else {
                self.s.tracks.push(t)
            }
        }
        if let Some(i) = chart {
            self.s.charts.entry(i).or_default().update(
                Local::now().timestamp(),
                ids.clone(),
                c.skipped,
                c.label,
            );
            if self.chart == i {
                self.board = ids
            }
        } else {
            self.web = ids
        }
        let mut used = self.web.clone();
        used.push(self.target.clone());
        if let Some(id) = self.playback.loading() {
            used.push(id.into())
        }
        self.s.prune_catalog(&used);
        self.reindex();
        self.playback.checked.retain(|id, stamp| {
            self.index.contains_key(id) && stamp.elapsed() < Duration::from_secs(480)
        });
        self.playback.blocked.retain(|id, stamp| {
            self.index.contains_key(id) && stamp.elapsed() < Duration::from_secs(480)
        });
        self.playback
            .fetched
            .retain(|id| self.index.contains_key(id));
        if !access.is_empty() {
            for t in self.s.tracks.iter().filter(|t| online::online(t)) {
                if let Some(&allowed) = online::song_id(t).and_then(|n| access.get(&n)) {
                    self.playback.mark_access(&t.id, allowed)
                }
            }
        }
        self.discovery.invalidate();
        self.offset = 0;
        self.changed();
    }
    pub fn set_library_membership(&mut self, ids: &[String], save: bool) {
        let now = Local::now().timestamp();
        let mut count = 0;
        for id in ids {
            let Some(&n) = self.index.get(id) else {
                continue;
            };
            let t = &mut self.s.tracks[n];
            if !online::online(t) || t.catalog_only != save {
                continue;
            }
            t.catalog_only = !save;
            if save {
                t.added = now
            }
            count += 1;
        }
        self.panel = Panel::None;
        if count == 0 {
            self.notify("曲目已在音乐库中");
            return;
        }
        self.discovery.invalidate();
        self.changed();
        self.notify(if save {
            format!("已加入音乐库 {count} 首，仅保存曲目信息")
        } else {
            "已从音乐库移除，收藏和歌单保留".into()
        });
    }
    pub fn poll_catalog(&mut self) {
        if let Some((chart, q, rx)) = self.request.take() {
            match rx.try_recv() {
                Ok(Ok(c)) if chart.is_some() || q == self.query => self.take_catalog(chart, c),
                Ok(Ok(_)) => {}
                Ok(Err(e)) if chart.is_some() || q == self.query => {
                    self.playback.catalog_error = Some(e.clone());
                    self.notify(e)
                }
                Ok(Err(_)) => {}
                Err(TryRecvError::Empty) => self.request = Some((chart, q, rx)),
                Err(_) => self.notify("音乐目录服务未响应"),
            }
        }
        if let Some(dir) = self.profile.clone().filter(|_| self.save_error.is_none()) {
            for i in (0..self.playback.covers.len()).rev() {
                match self.playback.covers[i].1.try_recv() {
                    Ok(result) => {
                        let (id, _) = self.playback.covers.swap_remove(i);
                        if let (Some(path), Some(t)) =
                            (result, self.s.tracks.iter_mut().find(|t| t.id == id))
                        {
                            t.cover = Some(path);
                            self.changed();
                        }
                    }
                    Err(TryRecvError::Disconnected) => {
                        self.playback.covers.swap_remove(i);
                    }
                    Err(TryRecvError::Empty) => {}
                }
            }
            if self.s.private {
                return;
            }
            let active = self.current().id.clone();
            let ids = std::iter::once(&active)
                .chain(
                    match self.page {
                        Page::Charts => self.board.as_slice(),
                        Page::Search => self.web.as_slice(),
                        _ => &[],
                    }
                    .iter()
                    .skip(self.offset)
                    .take(8),
                )
                .cloned()
                .collect::<Vec<_>>();
            for id in ids {
                if self.playback.covers.len() >= 3 {
                    break;
                }
                if self.playback.fetched.contains(&id) {
                    continue;
                }
                let Some(t) = self
                    .track(&id)
                    .filter(|t| {
                        t.cover.is_none() && online::song_id(t).is_some() && online::online(t)
                    })
                    .cloned()
                else {
                    continue;
                };
                if id == active && !self.loaded {
                    continue;
                }
                self.playback.fetched.insert(id.clone());
                let (tx, rx) = mpsc::channel();
                let home = dir.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(online::cover(&t, &home));
                });
                self.playback.covers.push((id, rx))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library::State, streaming::test_http};
    #[test]
    fn search_board_and_saved_library_have_distinct_lifetimes() {
        let mut app = Music::from_state(State::default(), None);
        let catalog = |n| online::Catalog {
            tracks: vec![Track {
                id: format!("netease-{n}"),
                title: "曲目".into(),
                artist: "歌手".into(),
                catalog_only: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        app.take_catalog(None, catalog(7));
        app.take_catalog(None, catalog(8));
        assert!(app.track("netease-7").is_none());
        let saved = app.web.clone();
        app.set_library_membership(&saved, true);
        app.take_catalog(Some(1), catalog(8));
        app.take_catalog(None, catalog(9));
        assert!(!app.track("netease-8").unwrap().catalog_only);
        app.like("netease-8");
        app.set_library_membership(&saved, false);
        app.take_catalog(Some(1), catalog(10));
        assert!(app.track("netease-8").unwrap().catalog_only);
        assert_eq!(app.s.liked, saved);
        assert_eq!(app.s.charts[&1].ids, ["netease-10"]);
    }
    #[test]
    fn refreshed_permissions_override_earlier_results_including_filtered_chart_rows() {
        let mut app = Music::from_state(State::default(), None);
        let editor = app.index["editor-0"];
        app.s.tracks[editor].service_id = Some(75);
        let results = |allowed| online::Catalog {
            tracks: vec![Track {
                id: "netease-75".into(),
                title: "测试".into(),
                catalog_only: true,
                ..Default::default()
            }],
            restricted: if allowed { vec![] } else { vec![75] },
            checked: true,
            ..Default::default()
        };
        app.take_catalog(None, results(true));
        assert!(app.playback.checked("netease-75"));
        assert!(app.playback.checked("editor-0"));
        app.take_catalog(
            Some(0),
            online::Catalog {
                restricted: vec![75],
                checked: true,
                ..Default::default()
            },
        );
        for id in ["netease-75", "editor-0"] {
            assert!(!app.playback.checked(id));
            assert!(app.playback.blocked(id));
            assert!(app.playback_key(id).is_none());
        }
        app.take_catalog(None, results(true));
        assert!(app.playback.checked("netease-75"));
        assert!(!app.playback.blocked("netease-75"));
        app.take_catalog(None, results(false));
        assert!(!app.playback.checked("netease-75"));
        assert!(app.playback.blocked("netease-75"));
    }
    #[test]
    fn blocked_song_is_visible_but_skipped_by_auto_advance() {
        let mut app = Music::from_state(State::default(), None);
        app.s.queue = vec!["1".into(), "editor-0".into(), "2".into()];
        app.playback
            .blocked
            .insert("editor-0".into(), Instant::now());
        assert!(app.playback_key("editor-0").is_none());
        assert_eq!(app.next_key(1, true, false), Some("2".into()));
        assert_eq!(app.source_label(app.track("editor-0").unwrap()), "暂无音源");
        app.s.mode = 3;
        app.enqueue("4", true);
        assert_eq!(app.next_key(1, true, false), Some("4".to_owned()))
    }
    #[test]
    fn exhausted_play_all_preserves_last_valid_queue() {
        let mut app = Music::from_state(State::default(), None);
        let old = app.s.queue.clone();
        let current = app.s.current.clone();
        let id = "editor-0".to_owned();
        app.failed_attempt(
            Attempt {
                id: id.clone(),
                queue: Some(vec![id.clone()]),
                auto: true,
                fade: 0.,
                seek: 0.,
            },
            online::RESTRICTED.into(),
        );
        assert!(app.playback.blocked(&id));
        assert!(app.playback.loading().is_none());
        assert_eq!(app.s.queue, old);
        assert_eq!(app.s.current, current);
        assert!(app.s.log.is_empty())
    }
    #[test]
    fn cancelled_pending_load_preserves_queue_and_history() {
        let s = test_http::serve("slow");
        let mut app = Music::from_state(State::default(), None);
        let old = app.s.queue.clone();
        app.playback.pending = Some(Pending {
            attempt: Attempt {
                id: "editor-0".into(),
                queue: Some(vec![]),
                auto: false,
                fade: 0.,
                seek: 0.,
            },
            job: Job::fixture(s.url.clone()),
            started: Instant::now(),
        });
        app.toggle();
        assert!(app.playback.loading().is_none());
        assert!(app.s.log.is_empty());
        assert_eq!(app.s.queue, old);
    }
    #[test]
    #[ignore = "uses the system device, HTTP server only returns a generated silent WAV"]
    fn local_http_to_actual_output_seeks_pauses_and_commits_once() {
        let server = test_http::serve("range");
        let mut app = Music::from_state(State::default(), None);
        let track = "editor-0".to_owned();
        let key = track.clone();
        app.playback.pending = Some(Pending {
            attempt: Attempt {
                id: track,
                queue: Some(vec![key.clone()]),
                auto: false,
                fade: 0.,
                seek: 92.,
            },
            job: Job::fixture(server.url.clone()),
            started: Instant::now(),
        });
        let deadline = Instant::now() + Duration::from_secs(12);
        while app.position() < 92.1 {
            app.tick_playback();
            assert!(app.playback.failed.is_none(), "{:?}", app.playback.failed);
            assert!(Instant::now() < deadline, "playback never advanced");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(app.current().id, key);
        assert_eq!(app.s.log.len(), 1);
        app.toggle();
        assert!(!app.audio.playing());
        app.toggle();
        assert!(app.audio.playing());
        app.stop();
        assert!(!app.loaded);
    }
}

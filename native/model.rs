use crate::{
    art::Art,
    audio::Audio,
    broadcast,
    library::{self, State, Track},
    online,
};
use chrono::{Local, NaiveDate};
use rand::{seq::SliceRandom, SeedableRng};
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver},
    time::{Duration, Instant},
};
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Home,
    Daily,
    Charts,
    Radio,
    Liked,
    Recent,
    Time,
    Library,
    Report,
    Playlist,
    Settings,
    Now,
    Artist,
    Search,
    Mv,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Panel {
    None,
    Search,
    Queue,
    Eq,
    Lyrics,
    New,
    Menu,
    Rename,
    Delete,
    Metadata,
    Clear,
}
type CatalogRequest = (Option<usize>, String, Receiver<Result<Vec<Track>, String>>);
pub struct Music {
    index: std::collections::HashMap<String, usize>,
    pub feature: usize,
    pub s: State,
    pub audio: Audio,
    pub page: Page,
    pub panel: Panel,
    pub query: String,
    pub filter: usize,
    pub search_focus: bool,
    pub artist: String,
    pub playlist: usize,
    pub editing: String,
    pub target: String,
    pub history: Vec<Page>,
    pub future: Vec<Page>,
    pub chart: usize,
    pub board: Vec<String>,
    pub web: Vec<String>,
    pub day: NaiveDate,
    pub range: usize,
    pub offset: usize,
    pub scene: usize,
    pub seed: u64,
    pub lyrics: Vec<(f32, String)>,
    pub floating: bool,
    pub sleep: Option<Instant>,
    pub toast: Option<(Instant, String)>,
    pub muted: bool,
    pub scan: Option<Receiver<Vec<Track>>>,
    pub request: Option<CatalogRequest>,
    pub loaded: bool,
    pub save_error: Option<String>,
    last_save: Instant,
    dirty: bool,
    shuffle: Vec<String>,
}
impl Music {
    pub fn new() -> Self {
        let (s, err) = match library::load() {
            Ok(s) => (s, None),
            Err(e) => (State::default(), Some(e)),
        };
        Self::from_state(s, err)
    }
    pub fn from_state(mut s: State, err: Option<String>) -> Self {
        for t in online::demos().into_iter().chain(online::featured()) {
            if !s.tracks.iter().any(|old| old.id == t.id) {
                s.tracks.push(t)
            }
        }
        for (n, &(code, name, kind)) in broadcast::STATIONS.iter().enumerate() {
            let id = format!("cnr-{code}");
            if !s.tracks.iter().any(|t| t.id == id) {
                s.tracks.push(Track {
                    id,
                    title: name.into(),
                    artist: "中央广播电视总台".into(),
                    album: kind.into(),
                    art: [18, 19, 12, 13, 10, 15, 7][n],
                    ..Track::default()
                });
            }
        }
        let mut audio = Audio::new();
        audio.set_volume(s.volume);
        audio.set_eq(s.eq);
        let mut this = Self {
            index: Default::default(),
            feature: 0,
            s,
            audio,
            page: Page::Home,
            panel: Panel::None,
            query: String::new(),
            filter: 0,
            search_focus: false,
            artist: String::new(),
            playlist: 0,
            editing: String::new(),
            target: String::new(),
            history: vec![],
            future: vec![],
            chart: 0,
            board: vec![],
            web: vec![],
            day: Local::now().date_naive(),
            range: 0,
            offset: 0,
            scene: 0,
            seed: 0,
            lyrics: vec![],
            floating: false,
            sleep: None,
            toast: None,
            muted: false,
            scan: None,
            request: None,
            loaded: false,
            save_error: err,
            last_save: Instant::now(),
            dirty: false,
            shuffle: vec![],
        };
        this.reindex();
        if this.s.queue.is_empty() {
            this.s.queue = this.playables()
        }
        if this
            .s
            .current
            .as_ref()
            .and_then(|id| this.track(id))
            .is_none()
        {
            this.s.current = this
                .s
                .queue
                .iter()
                .find(|id| this.track(id).is_some())
                .cloned()
                .or(Some("1".into()));
            this.s.position = 0.;
        }
        this.read_lyrics();
        this
    }
    pub fn reindex(&mut self) {
        self.index = self
            .s
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id.clone(), i))
            .collect()
    }
    pub fn track(&self, id: &str) -> Option<&Track> {
        self.index.get(id).and_then(|&i| self.s.tracks.get(i))
    }
    pub fn current(&self) -> &Track {
        self.s
            .current
            .as_deref()
            .and_then(|id| self.track(id))
            .unwrap_or(&self.s.tracks[0])
    }
    pub fn playables(&self) -> Vec<String> {
        self.s
            .tracks
            .iter()
            .filter(|t| t.path.is_some() || t.demo.is_some())
            .map(|t| t.id.clone())
            .collect()
    }
    pub fn daily(&self) -> Vec<String> {
        let mut list = self.playables();
        let mut rng = rand::rngs::StdRng::seed_from_u64(
            Local::now()
                .date_naive()
                .signed_duration_since(NaiveDate::MIN)
                .num_days() as u64
                + self.scene as u64 * 100
                + self.seed,
        );
        list.shuffle(&mut rng);
        let liked: std::collections::HashSet<_> = self.s.liked.iter().collect();
        let artists: std::collections::HashSet<_> = self
            .s
            .liked
            .iter()
            .filter_map(|id| self.track(id))
            .map(|t| &t.artist)
            .collect();
        list.sort_by_key(|id| {
            if liked.contains(id) {
                0
            } else if self.track(id).is_some_and(|t| artists.contains(&t.artist)) {
                1
            } else {
                2
            }
        });
        list.truncate(20);
        list
    }
    pub fn changed(&mut self) {
        self.dirty = true
    }
    pub fn notify(&mut self, s: impl Into<String>) {
        self.toast = Some((Instant::now(), s.into()))
    }
    pub fn go(&mut self, p: Page) {
        if self.page != p {
            self.history.push(self.page);
            self.future.clear();
            self.page = p;
        }
        self.panel = Panel::None;
        self.offset = 0;
        self.filter = 0;
    }
    pub fn back(&mut self) {
        if let Some(p) = self.history.pop() {
            self.future.push(self.page);
            self.page = p
        } else {
            self.page = Page::Home
        }
        self.panel = Panel::None;
        self.offset = 0;
        self.filter = 0;
    }
    pub fn forward(&mut self) {
        if let Some(p) = self.future.pop() {
            self.history.push(self.page);
            self.page = p;
        }
        self.panel = Panel::None;
        self.offset = 0;
        self.filter = 0;
    }
    pub fn show(&mut self, p: Panel) {
        self.panel = if self.panel == p { Panel::None } else { p }
    }
    pub fn open_search(&mut self) {
        self.panel = Panel::Search;
        self.search_focus = true;
    }
    pub fn search(&mut self) {
        self.query = self.query.trim().to_string();
        self.web.clear();
        if !self.query.is_empty() && !self.s.private {
            front(&mut self.s.searches, &self.query, 16);
            self.changed()
        }
        self.go(Page::Search)
    }
    pub fn request(&mut self, chart: Option<usize>) {
        if self.request.is_some() {
            self.notify("正在获取目录");
            return;
        }
        let query = self.query.clone();
        let q = query.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(online::metadata(chart, &q));
        });
        self.request = Some((chart, query, rx));
    }
    pub fn import(&mut self, paths: Vec<PathBuf>) {
        if self.scan.is_some() {
            self.notify("正在读取曲库，请稍候");
            return;
        }
        if paths.len() == 1
            && paths[0]
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("lrc"))
        {
            self.attach(paths[0].clone());
            return;
        }
        let (tx, rx) = channel();
        self.scan = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(library::import(paths));
        });
    }
    pub fn pick(&mut self, folder: bool) {
        let dlg = rfd::FileDialog::new();
        let list = if folder {
            dlg.pick_folder().map(|f| vec![f])
        } else {
            dlg.add_filter(
                "音乐文件",
                &[
                    "flac", "mp3", "ogg", "wav", "opus", "m4a", "aac", "aiff", "mp4",
                ],
            )
            .pick_files()
        };
        if let Some(files) = list {
            self.import(files)
        }
    }
    pub fn read_lyrics(&mut self) {
        self.lyrics = self
            .current()
            .lyrics
            .as_ref()
            .map(|p| library::read_lrc(p))
            .unwrap_or_default();
        // Preserve manually attached LRC files, including migrated lyrics.
        if self.lyrics.is_empty() {
            if let Some(id) = self.current().demo {
                self.lyrics = online::demo_lyrics(id);
            }
        }
    }
    pub fn attach(&mut self, p: PathBuf) {
        let lines = library::read_lrc(&p);
        if lines.is_empty() {
            self.notify("歌词为空或不是有效的 LRC 文件");
            return;
        }
        if let Some(t) = self
            .s
            .tracks
            .iter_mut()
            .find(|t| Some(&t.id) == self.s.current.as_ref())
        {
            t.lyrics = Some(p);
        }
        self.lyrics = lines;
        self.changed();
        self.panel = Panel::Lyrics;
    }
    pub fn like(&mut self, id: &str) {
        if self.s.liked.iter().any(|s| s == id) {
            self.s.liked.retain(|s| s != id)
        } else {
            self.s.liked.insert(0, id.into())
        }
        self.changed()
    }
    pub fn volume(&mut self, v: f32) {
        self.s.volume = v.clamp(0., 1.);
        self.muted = false;
        self.audio.set_volume(self.s.volume);
        self.changed()
    }
    pub fn mute(&mut self) {
        self.muted = !self.muted;
        self.audio
            .set_volume(if self.muted { 0. } else { self.s.volume })
    }
    pub fn position(&self) -> f32 {
        if self.loaded {
            self.audio.position()
        } else {
            self.s.position
        }
    }
    pub fn seek(&mut self, to: f32) {
        if self.loaded {
            if let Err(e) = self.audio.seek(to) {
                self.notify(e);
                return;
            }
        }
        self.s.position = to.max(0.);
        self.changed()
    }
    pub fn resolve(&self, id: &str) -> Option<String> {
        let t = self.track(id)?;
        if t.demo.is_some() || t.path.is_some() || id.starts_with("cnr-") {
            return Some(id.to_string());
        }
        self.s
            .tracks
            .iter()
            .find(|other| other.path.is_some() && same_recording(t, other))
            .map(|other| other.id.clone())
    }
    pub fn toggle(&mut self) {
        if !self.loaded {
            let id = self.current().id.clone();
            let position = self.s.position;
            if self.play(&id, 0.) && position > 0. && position < self.current().duration {
                self.seek(position)
            }
        } else if self.audio.playing() {
            self.audio.pause()
        } else {
            self.audio.resume()
        }
    }
    pub fn list(&mut self, list: Vec<String>, at: usize) {
        let Some(id) = list.get(at) else {
            self.notify("暂无歌曲，请导入本地音乐");
            return;
        };
        let mut seen = std::collections::HashSet::new();
        let ids = list
            .iter()
            .filter_map(|s| self.resolve(s))
            .filter(|id| seen.insert(id.clone()))
            .collect::<Vec<_>>();
        if self.play(id, 0.) {
            self.s.queue = ids;
            self.shuffle.clear()
        }
    }
    pub fn play(&mut self, id: &str, fade: f32) -> bool {
        let Some(key) = self.resolve(id) else {
            if self.track(id).is_some() {
                self.target = id.into();
                self.panel = Panel::Metadata
            } else {
                self.notify("记录中的歌曲不可用")
            }
            return false;
        };
        let t = self.track(&key).unwrap().clone();
        let live = key.starts_with("cnr-");
        let result = if let Some(path) = &t.path {
            self.audio.play(path, fade)
        } else if let Some(i) = t.demo {
            self.audio.demo(i, t.duration, fade)
        } else if let Some(code) = key.strip_prefix("cnr-") {
            broadcast::open(code).and_then(|src| self.audio.stream(src))
        } else {
            Err("找不到可播放文件".into())
        };
        if let Err(err) = result {
            self.notify(err);
            return false;
        }
        self.s.current = Some(key.clone());
        self.s.position = 0.;
        self.loaded = true;
        if !self.s.queue.contains(&key) {
            self.s.queue.push(key.clone())
        }
        if !self.s.private {
            front(&mut self.s.recent, &key, 300);
            if !live {
                self.s.log.push((Local::now().timestamp(), key.clone()));
                let extra = self.s.log.len().saturating_sub(80000);
                self.s.log.drain(0..extra);
            }
        }
        let duration = self.audio.duration();
        if duration > 0. {
            if let Some(t) = self.s.tracks.iter_mut().find(|t| t.id == key) {
                t.duration = duration
            }
        }
        self.read_lyrics();
        self.changed();
        true
    }
    pub fn advance(&mut self, delta: i32, auto: bool) {
        let index = self
            .s
            .queue
            .iter()
            .position(|id| Some(id) == self.s.current.as_ref())
            .unwrap_or(0);
        let n = self.s.queue.len();
        if n == 0 {
            if auto {
                self.stop()
            }
            return;
        }
        let id = if !self.s.queue.contains(&self.current().id) {
            self.s.queue[if delta < 0 { n - 1 } else { 0 }].clone()
        } else if self.s.mode == 3 && n > 1 {
            if self.shuffle.is_empty() {
                self.shuffle = self
                    .s
                    .queue
                    .iter()
                    .filter(|id| Some(*id) != self.s.current.as_ref())
                    .cloned()
                    .collect();
                self.shuffle.shuffle(&mut rand::thread_rng());
            }
            self.shuffle
                .pop()
                .unwrap_or_else(|| self.current().id.clone())
        } else {
            let Some(next) = next_index(index, n, self.s.mode, delta, auto) else {
                self.stop();
                return;
            };
            self.s.queue[next].clone()
        };
        let overlap = if auto && !self.audio.finished() {
            self.s.fade
        } else {
            0.
        };
        if !self.play(&id, overlap) && auto {
            self.stop()
        }
    }
    pub fn reset_queue(&mut self) {
        self.shuffle.clear();
        self.changed()
    }
    pub fn stop(&mut self) {
        self.audio.stop();
        self.loaded = false;
        self.s.position = 0.;
        self.changed()
    }
    pub fn persist(&mut self) {
        if self.save_error.is_some() {
            return;
        }
        self.s.position = self.position();
        if let Err(e) = library::save(&self.s) {
            self.notify(e)
        } else {
            self.dirty = false
        }
        self.last_save = Instant::now()
    }
    pub fn tick(&mut self, ctx: &eframe::egui::Context, art: &mut Art) {
        self.audio.tick();
        if self.sleep.is_some_and(|t| Instant::now() >= t) {
            self.sleep = None;
            self.audio.pause();
            self.notify("已到睡眠定时，播放暂停")
        }
        if self.loaded {
            let d = self.current().duration;
            let overlap = self.s.fade.min(d / 2.);
            let last = self.s.queue.last() == self.s.current.as_ref() && self.s.mode == 0;
            if self.audio.finished() {
                if self.current().id.starts_with("cnr-") {
                    self.notify("直播已中断，请重试");
                    self.stop()
                } else {
                    self.advance(1, true)
                }
            } else if !last
                && self.audio.playing()
                && !self.current().id.starts_with("cnr-")
                && d > 0.
                && overlap > 0.
                && d - self.audio.position() <= overlap
            {
                self.advance(1, true)
            }
        }
        if let Some(rx) = self.scan.take() {
            match rx.try_recv() {
                Ok(ts) => {
                    let mut imported = ts
                        .into_iter()
                        .filter(|t| !self.index.contains_key(&t.id))
                        .collect::<Vec<_>>();
                    let added = imported.len();
                    art.hydrate(ctx, &imported);
                    imported.append(&mut self.s.tracks);
                    self.s.tracks = imported;
                    self.reindex();
                    self.notify(format!("已添加 {added} 首，重复或不支持的文件已跳过"));
                    self.changed();
                    self.go(Page::Library)
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => self.scan = Some(rx),
                Err(_) => self.notify("曲库扫描未能完成"),
            }
        }
        if let Some((c, q, rx)) = self.request.take() {
            match rx.try_recv() {
                Ok(Ok(ts)) => {
                    let mut ids = vec![];
                    for t in ts {
                        ids.push(t.id.clone());
                        if !self.index.contains_key(&t.id) {
                            self.index.insert(t.id.clone(), self.s.tracks.len());
                            self.s.tracks.push(t)
                        }
                    }
                    if let Some(i) = c {
                        if self.chart == i {
                            self.board = ids
                        }
                    } else if self.query == q {
                        self.web = ids
                    }
                    self.offset = 0;
                    self.changed();
                }
                Ok(Err(e)) => self.notify(e),
                Err(std::sync::mpsc::TryRecvError::Empty) => self.request = Some((c, q, rx)),
                Err(_) => self.notify("在线目录不可用"),
            }
        }
        if (self.dirty && self.last_save.elapsed() > Duration::from_secs(2))
            || (self.audio.playing() && self.last_save.elapsed() > Duration::from_secs(15))
        {
            self.persist()
        }
    }
}
fn same_recording(a: &Track, b: &Track) -> bool {
    let norm = |s: &str| s.trim().to_lowercase().replace(' ', "");
    let t = norm(&a.title);
    let u = norm(&b.title);
    let artist = norm(&a.artist);
    !artist.is_empty()
        && !t.is_empty()
        && ((t == u && artist == norm(&b.artist))
            || u == format!("{artist}-{t}")
            || u == format!("{t}-{artist}"))
}
pub fn front(list: &mut Vec<String>, id: &str, limit: usize) {
    list.retain(|x| x != id);
    list.insert(0, id.into());
    list.truncate(limit);
}
fn next_index(i: usize, n: usize, mode: usize, step: i32, auto: bool) -> Option<usize> {
    if n == 0 || auto && mode == 0 && i + 1 >= n {
        return None;
    }
    if auto && mode == 2 {
        return Some(i);
    }
    Some((i as i32 + step).rem_euclid(n as i32) as usize)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modes() {
        assert_eq!(next_index(1, 2, 0, 1, true), None);
        assert_eq!(next_index(1, 2, 1, 1, true), Some(0));
        assert_eq!(next_index(0, 2, 2, 1, true), Some(0));
        assert_eq!(next_index(0, 2, 2, -1, false), Some(1));
    }
    #[test]
    fn distinct_history() {
        let mut list = vec![];
        for id in ["a", "b", "c", "b"] {
            front(&mut list, id, 2)
        }
        assert_eq!(list, ["b", "c"])
    }
    #[test]
    fn no_false_match() {
        let mut a = online::featured()[0].clone();
        let mut b = a.clone();
        b.artist = "无关歌手".into();
        assert!(!same_recording(&a, &b));
        b.title = format!("{} - {}", a.artist, a.title);
        assert!(same_recording(&a, &b));
        a.title.clear();
        assert!(!same_recording(&a, &b))
    }
}

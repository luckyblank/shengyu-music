use crate::{
    audio::Audio,
    discovery,
    library::{self, State, Track},
    lyrics, online, playback,
};
use chrono::{Local, NaiveDate};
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
    Album,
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
    Poster,
    New,
    Menu,
    Rename,
    Delete,
    Metadata,
    Clear,
}
type CatalogRequest = (
    Option<usize>,
    String,
    Receiver<Result<online::Catalog, String>>,
);
pub struct Music {
    pub(crate) index: std::collections::HashMap<String, usize>,
    pub checks: Option<crate::availability::CheckJob>,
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
    pub lyrics: lyrics::Sheet,
    pub lrc: lyrics::Service,
    pub poster: crate::poster::Poster,
    pub playback: playback::Playback,
    pub discovery: discovery::Discovery,
    pub profile: Option<PathBuf>,
    pub floating: bool,
    pub sleep: Option<Instant>,
    pub toast: Option<(Instant, String)>,
    pub scan: Option<Receiver<Vec<Track>>>,
    pub request: Option<CatalogRequest>,
    pub loaded: bool,
    pub save_error: Option<String>,
    last_save: Instant,
    dirty: bool,
    pub(crate) shuffle: Vec<String>,
}
impl Music {
    pub fn new() -> Self {
        let (s, err) = match library::load() {
            Ok(s) => (s, None),
            Err(e) => (State::default(), Some(e)),
        };
        let mut app = Self::from_state(s, err);
        app.profile = library::profile().ok().map(|(dir, _)| dir);
        app.read_lyrics();
        app.verify_files();
        app
    }
    pub fn from_state(mut s: State, err: Option<String>) -> Self {
        for t in online::demos().into_iter().chain(online::featured()) {
            if let Some(old) = s.tracks.iter_mut().find(|old| old.id == t.id) {
                if t.demo.is_some()
                    && old.demo == t.demo
                    && old.path.is_none()
                    && (old.duration <= 0. || old.artist.trim().is_empty())
                {
                    old.title = t.title;
                    old.artist = t.artist;
                    old.album = t.album;
                    old.duration = t.duration;
                    old.art = t.art
                }
            } else {
                s.tracks.push(t)
            }
        }
        for (n, &(code, name, kind)) in crate::broadcast::STATIONS.iter().enumerate() {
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
        audio.set_volume(if s.muted { 0. } else { s.volume });
        audio.set_eq(if s.eq_enabled { s.eq } else { [0.; 5] });
        audio.set_effect(s.effect);
        let mut this = Self {
            index: Default::default(),
            checks: None,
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
            lyrics: Default::default(),
            poster: Default::default(),
            lrc: Default::default(),
            playback: Default::default(),
            discovery: Default::default(),
            profile: None,
            floating: false,
            sleep: None,
            toast: None,
            scan: None,
            request: None,
            loaded: false,
            save_error: err,
            last_save: Instant::now(),
            dirty: false,
            shuffle: vec![],
        };
        this.reindex();
        this.restore_board();
        if this.s.queue.is_empty() && !this.s.queue_initialized {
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
        this.s.queue_initialized = true;
        this.read_lyrics();
        this
    }
    pub fn reindex(&mut self) {
        self.discovery.daily_cache = None;
        self.index = self
            .s
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id.clone(), i))
            .collect();
        self.playback.rebuild(&self.s.tracks);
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
            .filter(|t| !t.missing && (t.path.is_some() || t.demo.is_some()))
            .map(|t| t.id.clone())
            .collect()
    }
    pub fn changed(&mut self) {
        self.dirty = true
    }
    pub fn notify(&mut self, s: impl Into<String>) {
        self.toast = Some((Instant::now(), s.into()))
    }
    pub fn go(&mut self, p: Page) {
        if self.page != p {
            self.discovery.cards = 0;
            if p == Page::Home {
                self.scene = 5;
                self.discovery.hero_page = 0
            }
            if self.page == Page::Daily {
                self.discovery.basis = false;
                self.discovery.more_moods = false
            }
        }
        self.discovery.sort = 0;
        self.discovery.descending = false;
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
        if p == Panel::Lyrics && self.panel != p {
            self.open_lyrics(None);
            return;
        }
        self.panel = if self.panel == p { Panel::None } else { p }
    }
    pub fn open_search(&mut self) {
        self.panel = Panel::Search;
        self.discovery.overlay_tab = 0;
        self.discovery.source = 0;
        self.discovery.liked_only = false;
        self.search_focus = true;
    }
    pub fn clear_network_search(&mut self) {
        self.web.clear();
        if matches!(self.request, Some((None, _, _))) {
            self.request = None;
        }
        self.playback.catalog_error = None;
    }
    pub fn search(&mut self) {
        self.query = self.query.trim().to_string();
        self.clear_network_search();
        self.discovery.reset_query();
        self.discovery.source = 0;
        if self.page != Page::Search {
            self.discovery.tab = 0;
        }
        self.discovery.liked_only = false;
        if !self.query.is_empty() && !self.s.private {
            front(&mut self.s.searches, &self.query, 16);
            self.changed()
        }
        self.go(Page::Search)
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
                    "flac", "mp3", "ogg", "wav", "wave", "oga", "opus", "m4a", "aac", "aiff",
                    "aif", "mp4", "wma", "webm", "ape", "wv",
                ],
            )
            .pick_files()
        };
        if let Some(files) = list {
            self.import(files)
        }
    }
    pub fn like(&mut self, id: &str) {
        self.discovery.daily_cache = None;
        if self.s.liked.iter().any(|s| s == id) {
            self.s.liked.retain(|s| s != id)
        } else {
            self.s.liked.insert(0, id.into())
        }
        self.changed()
    }
    pub fn volume(&mut self, v: f32) {
        self.s.volume = v.clamp(0., 1.);
        self.s.muted = false;
        self.audio.set_volume(self.s.volume);
        self.changed()
    }
    pub fn mute(&mut self) {
        self.s.muted = !self.s.muted;
        self.changed();
        self.audio
            .set_volume(if self.s.muted { 0. } else { self.s.volume })
    }
    pub fn resolve(&self, id: &str) -> Option<String> {
        let t = self.track(id)?;
        if t.missing {
            return None;
        }
        if t.demo.is_some() || t.path.is_some() || id.starts_with("cnr-") {
            return Some(id.to_string());
        }
        self.playback.local.get(&t.id).cloned()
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
    pub fn tick(&mut self) {
        self.tick_playback();
        self.poll_lyrics();
        self.poll_catalog();
        self.poll_discovery();
        self.poll_files();
        if let Some(rx) = self.scan.take() {
            match rx.try_recv() {
                Ok(ts) => {
                    let mut imported = ts
                        .into_iter()
                        .filter(|t| !self.index.contains_key(&t.id))
                        .collect::<Vec<_>>();
                    let added = imported.len();
                    imported.append(&mut self.s.tracks);
                    self.s.tracks = imported;
                    self.reindex();
                    self.discovery.invalidate();
                    self.verify_files();
                    self.notify(format!("已添加 {added} 首，重复或不支持的文件已跳过"));
                    self.changed();
                    self.go(Page::Library)
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => self.scan = Some(rx),
                Err(_) => self.notify("曲库扫描未能完成"),
            }
        }
        if (self.dirty && self.last_save.elapsed() > Duration::from_secs(2))
            || (self.audio.playing() && self.last_save.elapsed() > Duration::from_secs(15))
        {
            self.persist()
        }
    }
}
pub(crate) fn same_recording(a: &Track, b: &Track) -> bool {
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
pub(crate) fn next_index(i: usize, n: usize, mode: usize, step: i32, auto: bool) -> Option<usize> {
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

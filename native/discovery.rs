//! Local search, lazy lyric indexing, and charts computed from the user's real history.
use crate::{
    library::Track,
    lyrics,
    model::{Music, Page},
    online,
};
use std::{
    collections::{HashMap, HashSet},
    sync::mpsc::{self, Receiver},
};

#[derive(Default, Debug)]
pub struct Discovery {
    pub tab: usize,
    pub overlay_tab: usize,
    pub sort: usize,
    pub descending: bool,
    pub source: u8,
    pub liked_only: bool,
    pub local_chart: usize,
    pub daily_tab: usize,
    pub more_moods: bool,
    pub daily_cache: Option<((chrono::NaiveDate, usize, u64), Vec<String>)>,
    pub hero_page: usize,
    pub cards: usize,
    pub queue_tab: usize,
    pub radio_tab: usize,
    pub report_tab: usize,
    pub mv_scene: usize,
    pub playing_tab: usize,
    pub sleeve_mode: bool,
    pub guesses: usize,
    pub album: String,
    pub basis: bool,
    index: Option<Receiver<Vec<Doc>>>,
    docs: Vec<Doc>,
    indexed: bool,
    pub overflow: usize,
}
#[derive(Debug)]
struct Doc {
    id: String,
    lines: Vec<(f32, String)>,
}
#[derive(Clone, Debug)]
pub struct Group {
    pub title: String,
    pub ids: Vec<String>,
}
#[derive(Default)]
pub struct Results {
    pub songs: Vec<String>,
    pub artists: Vec<Group>,
    pub albums: Vec<Group>,
    pub playlists: Vec<usize>,
    pub radio: Vec<String>,
    pub lines: Vec<(String, f32, String)>,
}
impl Results {
    pub fn counts(&self) -> [usize; 7] {
        [
            0,
            self.songs.len(),
            self.artists.len(),
            self.albums.len(),
            self.playlists.len(),
            self.lines.len(),
            self.radio.len(),
        ]
    }
}
pub fn origin(t: &Track) -> u8 {
    if t.demo.is_some() {
        4
    } else if t.id.starts_with("cnr-") {
        8
    } else if t.path.is_some() {
        1
    } else {
        2
    }
}
impl Discovery {
    pub fn invalidate(&mut self) {
        self.daily_cache = None;
        self.docs.clear();
        self.index = None;
        self.indexed = false;
        self.overflow = 0
    }
    pub fn reset_query(&mut self) {
        self.album.clear();
        self.sort = 0;
        self.descending = false;
    }
    pub fn indexing(&self) -> bool {
        !self.indexed
    }
    pub fn coverage(&self) -> String {
        let mut s = if self.index.is_some() {
            "正在读取本地歌词…".to_owned()
        } else {
            format!("已索引 {} 首", self.docs.len())
        };
        if self.overflow > 0 {
            s.push_str(&format!(" · 另有 {} 首超出读取上限", self.overflow))
        }
        s
    }
}
fn group(list: &mut Vec<Group>, lookup: &mut HashMap<String, usize>, title: &str, id: &str) {
    if title.trim().is_empty() {
        return;
    }
    let index = *lookup.entry(title.to_lowercase()).or_insert_with(|| {
        list.push(Group {
            title: title.to_owned(),
            ids: vec![],
        });
        list.len() - 1
    });
    list[index].ids.push(id.to_owned());
}
impl Music {
    pub fn ensure_index(&mut self) {
        if self.discovery.indexed || self.discovery.index.is_some() {
            return;
        }
        let mut candidates = vec![];
        let mut files = 0;
        for track in &self.s.tracks {
            let p = lyrics::pref(&self.s, &track.id);
            if track.demo.is_none() && track.lyrics.is_none() && p.file.is_none() {
                continue;
            }
            if track.demo.is_none() {
                files += 1;
                if files > 120 {
                    self.discovery.overflow += 1;
                    continue;
                }
            }
            candidates.push((track.clone(), p))
        }
        let root = self.profile.clone();
        let (tx, rx) = mpsc::channel();
        self.discovery.index = Some(rx);
        std::thread::spawn(move || {
            let mut batch = vec![];
            let mut size = 0;
            for (t, p) in candidates {
                let sheet = lyrics::read(&t, &p, root.as_deref());
                if sheet.is_empty() {
                    continue;
                }
                let lines = sheet
                    .lines
                    .into_iter()
                    .take(2000)
                    .map(|(at, s)| {
                        size += s.len();
                        ((at + p.offset as f32 / 1000.).max(0.), s)
                    })
                    .collect();
                if size > 16 * 1024 * 1024 {
                    break;
                }
                batch.push(Doc { id: t.id, lines });
                if batch.len() == 6 && tx.send(std::mem::take(&mut batch)).is_err() {
                    return;
                }
            }
            let _ = tx.send(batch);
        });
    }
    pub fn poll_discovery(&mut self) {
        if (self.page == Page::Search || self.panel == crate::model::Panel::Search)
            && !self.query.trim().is_empty()
        {
            self.ensure_index()
        }
        if let Some(rx) = self.discovery.index.as_ref() {
            loop {
                match rx.try_recv() {
                    Ok(batch) => self.discovery.docs.extend(batch),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(_) => {
                        self.discovery.index = None;
                        self.discovery.indexed = true;
                        break;
                    }
                }
            }
        }
    }
    pub fn sort_list(&self, ids: &mut [String]) {
        let d = &self.discovery;
        if d.sort == 0 {
            return;
        }
        ids.sort_by_cached_key(|id| {
            self.track(id).map(|t| match d.sort {
                1 => (0, t.title.to_lowercase()),
                2 => (0, t.artist.to_lowercase()),
                3 => ((t.duration * 100.) as i64, String::new()),
                4 => (t.added.saturating_neg(), String::new()),
                5 => (-i64::from(t.popularity), String::new()),
                _ => (0, t.album.to_lowercase()),
            })
        });
        if d.descending {
            ids.reverse()
        }
    }
    pub fn local_chart(&self, n: usize) -> Vec<String> {
        let mut list = match n {
            1 => {
                let mut counts: HashMap<&String, usize> = HashMap::new();
                for (_, id) in &self.s.log {
                    *counts.entry(id).or_default() += 1
                }
                let mut rows: Vec<_> = counts
                    .into_iter()
                    .filter(|(id, _)| self.track(id).is_some())
                    .collect();
                rows.sort_by_key(|&(id, count)| (std::cmp::Reverse(count), id));
                rows.into_iter().map(|(id, _)| id.clone()).collect()
            }
            2 => self.s.liked.clone(),
            _ => {
                let mut tracks: Vec<_> =
                    self.s.tracks.iter().filter(|t| t.path.is_some()).collect();
                tracks.sort_by_key(|t| std::cmp::Reverse(t.added));
                tracks.into_iter().map(|t| t.id.clone()).collect()
            }
        };
        list.retain(|id| self.track(id).is_some());
        list
    }
    pub fn results(&self) -> Results {
        let q = self.query.trim().to_lowercase();
        let mut out = Results::default();
        if q.is_empty() {
            return out;
        }
        let mut artists = HashMap::new();
        let mut albums = HashMap::new();
        let d = &self.discovery;
        let liked: HashSet<&String> = self.s.liked.iter().collect();
        // Keep a fresh provider search distinct from previously viewed songs
        // and editor cards, without losing source and favorite filters.
        let remote: HashMap<_, _> = self.web.iter().enumerate().map(|(i, id)| (id, i)).collect();
        let querying = matches!(self.request, Some((None, _, _)));
        let eligible = |t: &Track| {
            let source = origin(t);
            (d.source == 0 || d.source & source != 0)
                && (!d.liked_only || liked.contains(&t.id))
                && (source != 2 || (remote.is_empty() && !querying) || remote.contains_key(&t.id))
        };
        let mut rank = HashMap::new();
        for t in &self.s.tracks {
            if !eligible(t) {
                continue;
            }
            let title = t.title.to_lowercase();
            let artist = t.artist.to_lowercase();
            let album = t.album.to_lowercase();
            if ![&title, &artist, &album].iter().any(|s| s.contains(&q))
                && !remote.contains_key(&t.id)
            {
                continue;
            }
            if t.id.starts_with("cnr-") {
                out.radio.push(t.id.clone());
                continue;
            }
            // Group the same filtered song set shown by the result cards. A
            // search by artist should also expose the matching albums and vice versa.
            if t.artist.trim() != "未知歌手" {
                group(&mut out.artists, &mut artists, &t.artist, &t.id)
            }
            if t.album.trim() != "未知专辑" {
                group(&mut out.albums, &mut albums, &t.album, &t.id)
            }
            let score = if title == q {
                0
            } else if title.starts_with(&q) {
                1
            } else if artist == q {
                2
            } else if title.contains(&q) {
                3
            } else {
                4
            };
            rank.insert(
                t.id.clone(),
                (
                    score,
                    t.path.is_none(),
                    remote.get(&t.id).copied().unwrap_or(usize::MAX),
                    std::cmp::Reverse(t.popularity),
                ),
            );
            out.songs.push(t.id.clone());
        }
        if d.sort == 0 {
            out.songs.sort_by_key(|id| rank[id])
        } else {
            self.sort_list(&mut out.songs)
        }
        for (i, pl) in self.s.playlists.iter().enumerate() {
            if pl.name.to_lowercase().contains(&q)
                && ((!d.liked_only && d.source == 0)
                    || pl.ids.iter().any(|id| self.track(id).is_some_and(eligible)))
            {
                out.playlists.push(i)
            }
        }
        for doc in &d.docs {
            if !self.track(&doc.id).is_some_and(eligible) {
                continue;
            }
            for (time, line) in doc
                .lines
                .iter()
                .filter(|(_, s)| s.to_lowercase().contains(&q))
                .take(2)
            {
                out.lines.push((doc.id.clone(), *time, line.clone()));
                if out.lines.len() >= 30 {
                    break;
                }
            }
            if out.lines.len() >= 30 {
                break;
            }
        }
        out
    }
    pub fn trending_chart(&self) -> Option<&online::Snapshot> {
        self.s
            .charts
            .get(&0)
            .filter(|b| !b.ids.is_empty())
            .or_else(|| {
                self.s
                    .charts
                    .values()
                    .filter(|b| !b.ids.is_empty())
                    .max_by_key(|s| s.at)
            })
    }
    pub fn hot_tracks(&self) -> Vec<String> {
        if let Some(board) = self.trending_chart() {
            return board.ids.iter().take(10).cloned().collect();
        }
        let mut tracks: Vec<_> = self.s.tracks.iter().filter(|t| online::online(t)).collect();
        tracks.sort_by_key(|t| std::cmp::Reverse(t.popularity));
        tracks.into_iter().take(10).map(|t| t.id.clone()).collect()
    }
}

impl Music {
    pub fn toggle_sort(&mut self, key: usize) {
        if self.discovery.sort == key {
            self.discovery.descending = !self.discovery.descending
        } else {
            self.discovery.sort = key;
            self.discovery.descending = false
        }
        self.offset = 0;
    }
}

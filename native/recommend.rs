//! Personal recommendations, chart moods and stories calculated on the device.
use crate::{
    art::*,
    broadcast,
    model::{Music, Page, Panel},
    online,
    views::{key, View, MIX, PICKS, SCENES},
};
use chrono::{Datelike, Local, Timelike};
use eframe::egui::*;
use rand::{seq::SliceRandom, SeedableRng};
use std::collections::{HashMap, HashSet};
const MOODS: [&str; 12] = [
    "全部", "放松", "治愈", "专注", "通勤", "夜晚", "运动", "国风", "摇滚", "电子", "古典", "说唱",
];
const BOARDS: [usize; 12] = [0, 2, 3, 9, 1, 6, 5, 6, 8, 5, 9, 4];
const FAMILIES: [usize; 12] = [0, 1, 2, 3, 4, 5, 6, 2, 6, 4, 3, 5];

impl Music {
    fn ranked_recommendations(&self, today: chrono::NaiveDate) -> Vec<String> {
        let mut rng = rand::rngs::StdRng::seed_from_u64(
            (today.num_days_from_ce() as u64)
                .wrapping_mul(1837)
                .wrapping_add(self.scene as u64 * 107)
                .wrapping_add(self.seed),
        );
        let mut seen = HashSet::new();
        let mut candidates = Vec::new();
        let liked: HashSet<_> = self.s.liked.iter().collect();
        let heard: HashSet<_> = self.s.recent.iter().take(40).collect();
        let artists: HashSet<_> = self
            .s
            .liked
            .iter()
            .chain(self.s.recent.iter().take(30))
            .filter_map(|id| self.track(id))
            .map(|t| &t.artist)
            .collect();
        let charts = self.s.charts.get(&BOARDS[self.scene % 12]);
        let board: HashSet<_> = charts.into_iter().flat_map(|b| &b.ids).collect();
        let target = SCENES[FAMILIES[self.scene % 12]].map(|n| PICKS[n].0);
        // A matching local track is the same recording as its catalog entry.
        for t in &self.s.tracks {
            if t.id.starts_with("cnr-") {
                continue;
            }
            let Some(id) = self.playback_key(&t.id) else {
                continue;
            };
            if !seen.insert(id.clone()) {
                continue;
            }
            let weight = if liked.contains(&id) {
                0
            } else if self.scene != 0 && board.contains(&id) {
                1
            } else if artists.contains(&t.artist) {
                2
            } else if t.path.is_some() || board.contains(&id) || heard.contains(&id) {
                3
            } else if t.demo.is_none() && target.contains(&t.art) {
                4
            } else if t.demo.is_none() {
                5
            } else {
                6
            };
            candidates.push((weight, id));
        }
        candidates.shuffle(&mut rng);
        candidates.sort_by_key(|x| x.0);
        let mut recordings = HashSet::new();
        candidates
            .into_iter()
            .filter_map(|(_, id)| {
                let t = self.track(&id)?;
                let signature = (t.title.to_lowercase(), t.artist.to_lowercase());
                recordings.insert(signature).then_some(id)
            })
            .take(20)
            .collect()
    }
    pub fn daily(&mut self) -> Vec<String> {
        let today = Local::now().date_naive();
        let key = (today, self.scene, self.seed);
        if let Some((cache, ids)) = &self.discovery.daily_cache {
            if key == *cache && ids.iter().all(|id| self.playback_key(id).is_some()) {
                return ids.clone();
            }
        }
        let ids = self.ranked_recommendations(today);
        self.discovery.daily_cache = Some((key, ids.clone()));
        ids
    }
    fn latest(&self) -> Vec<String> {
        let mut output = Vec::new();
        if let Some(chart) = self.s.charts.get(&1) {
            output.extend(chart.ids.iter().cloned())
        }
        let mut local = self
            .s
            .tracks
            .iter()
            .filter(|t| t.path.is_some() && !t.missing)
            .collect::<Vec<_>>();
        local.sort_by_key(|t| std::cmp::Reverse(t.added));
        output.extend(local.into_iter().map(|t| t.id.clone()));
        if output.is_empty() {
            output.extend((0..16).map(key))
        }
        let mut seen = HashSet::new();
        output.retain(|id| self.track(id).is_some() && seen.insert(id.clone()));
        output
    }
    fn stories(&self) -> Vec<(&'static str, String, Vec<String>)> {
        let mut output = Vec::new();
        let mut late = vec![];
        let mut counts = HashMap::<&str, usize>::new();
        let mut week = HashMap::<&String, usize>::new();
        let now = Local::now();
        for (event, (stamp, id)) in self.s.log.iter().enumerate().rev() {
            let Some(track) = self.track(id) else {
                continue;
            };
            let Some(time) =
                chrono::DateTime::from_timestamp(*stamp, 0).map(|t| t.with_timezone(&Local))
            else {
                continue;
            };
            *counts.entry(&track.artist).or_default() += 1;
            if (0..=6).contains(&(now.date_naive() - time.date_naive()).num_days()) {
                *week.entry(id).or_default() += 1
            }
            if !self.s.imported_stats.unknown_time(event)
                && (time.hour() >= 23 || time.hour() < 5)
                && late.len() < 50
                && !late.contains(id)
            {
                late.push(id.clone())
            }
        }
        if let Some((artist, count)) = counts.into_iter().max_by_key(|(a, c)| (*c, *a)) {
            let songs = self
                .s
                .tracks
                .iter()
                .filter(|t| t.artist == artist)
                .map(|t| t.id.clone())
                .collect();
            output.push(("常听音乐人", format!("{artist}  ·  {count} 次"), songs))
        }
        if !late.is_empty() {
            output.push(("深夜回声", format!("深夜听过的 {} 首歌", late.len()), late))
        }
        let likes = self
            .s
            .liked
            .iter()
            .filter(|id| self.track(id).is_some())
            .cloned()
            .collect::<Vec<_>>();
        if !likes.is_empty() {
            output.push(("收藏回响", format!("留住了 {} 首喜欢", likes.len()), likes))
        }
        if !week.is_empty() {
            let mut rows = week.into_iter().collect::<Vec<_>>();
            rows.sort_by_key(|(id, n)| (std::cmp::Reverse(*n), *id));
            let count: usize = rows.iter().map(|(_, n)| n).sum();
            output.push((
                "近七天常听",
                format!("共播放 {count} 次"),
                rows.into_iter().map(|(id, _)| id.clone()).collect(),
            ))
        }
        output
    }
    pub fn play_set(&mut self, songs: Vec<String>) {
        if songs.iter().any(|id| self.playback_key(id).is_some()) {
            let mut seen = HashSet::new();
            let playable = songs
                .iter()
                .filter_map(|id| self.playback_key(id))
                .filter(|id| seen.insert(id.clone()))
                .collect::<Vec<_>>();
            if self.s.queue == playable
                && self
                    .s
                    .current
                    .as_ref()
                    .is_some_and(|id| playable.contains(id))
            {
                self.toggle()
            } else {
                self.start_set(playable)
            }
        } else {
            self.notify("暂无可用音源，可搜索其他版本或导入本地音乐")
        }
    }
}
impl View<'_> {
    pub(crate) fn mood_tags(&mut self, x: f32, y: f32, daily: bool) {
        let p = self.p;
        let ui = &*self.ui;
        let n = if self.app.discovery.more_moods && daily {
            12
        } else {
            7
        };
        for (i, name) in MOODS.iter().take(n).enumerate() {
            let active = self.app.scene == i;
            let r = area(x + i as f32 * 62., y - 16., 56., 32.);
            if pill(
                ui,
                r,
                name,
                if active {
                    Color32::from_rgba_unmultiplied(255, 103, 78, 30)
                } else {
                    Color32::TRANSPARENT
                },
                if active { ACC } else { p.faint },
            ) {
                let scene = if active { 0 } else { i };
                self.app.scene = scene;
                self.app.offset = 0;
                self.app.discovery.cards = 0;
                if !self.app.s.private && self.app.profile.is_some() {
                    self.app.request(Some(BOARDS[scene]))
                }
            }
        }
        if daily
            && pill(
                ui,
                area(x + n as f32 * 62., y - 15., 49., 30.),
                if n > 7 { "收起" } else { "•••" },
                p.raised,
                p.grey,
            )
        {
            self.app.discovery.more_moods = n == 7;
            if n > 7 && self.app.scene >= 7 {
                self.app.scene = 0
            }
        }
    }
    pub(crate) fn shelf(&mut self, y: f32, compact: bool) {
        let ui = &*self.ui;
        let p = self.p;
        let first = SCENES[FAMILIES[self.app.scene % 12]];
        let mut order = first.to_vec();
        order.extend((0..MIX.len()).filter(|n| !first.contains(n)));
        order.rotate_left(self.app.seed as usize % MIX.len());
        let start = self.app.discovery.cards * 6;
        for (i, &j) in order.iter().skip(start).take(6).enumerate() {
            let (n, title, artist) = PICKS[j];
            let x = 258. + i as f32 * 193.6;
            let h = if compact { 132. } else { 174. };
            let cover = area(x, y, 174., h);
            let row = area(x, y, 174., h + 59.);
            let hovered = ui.rect_contains_pointer(row);
            let songs = MIX[j].iter().copied().map(key).collect::<Vec<_>>();
            let active = self.app.s.queue.first().is_some_and(|id| {
                songs
                    .iter()
                    .any(|k| self.app.playback_key(k).as_ref() == Some(id))
            }) && self.app.s.queue.len() > 1
                && self.app.audio.playing();
            let uv = area(0., (1. - h / 174.) / 2., 1., h / 174.);
            crop(ui, &self.art.sleeves[n], cover, uv, 11);
            if hovered || active {
                rect(ui, cover, 11, Color32::from_black_alpha(32))
            }
            let badge = area(x + 112., y + 10., 52., 22.);
            rect(ui, badge, 11, Color32::from_black_alpha(116));
            middle(ui, badge, &format!("{} 首", songs.len()), 12., WHITE);
            bold(
                ui,
                x,
                y + h + 22.,
                title,
                16.,
                if active || hovered { ACC } else { p.ink },
            );
            label(ui, x, y + h + 46., artist, 13., p.faint);
            let btn = area(x + 125., y + h - 49., 40., 40.);
            if hovered || active || compact {
                ui.painter().circle_filled(
                    btn.center(),
                    if ui.rect_contains_pointer(btn) {
                        20.
                    } else {
                        18.
                    },
                    if active || ui.rect_contains_pointer(btn) {
                        ACC
                    } else {
                        Color32::from_black_alpha(144)
                    },
                );
                self.art.icon(
                    ui,
                    if active { "pause" } else { "play" },
                    btn.center().x,
                    btn.center().y,
                    18.,
                    WHITE,
                );
            }
            if hit(ui, row).clicked() {
                if ui.rect_contains_pointer(btn) {
                    self.app.play_set(songs)
                } else {
                    self.app.playlist = usize::MAX - j;
                    self.app.go(Page::Playlist)
                }
            }
        }
    }
    pub(crate) fn discover_home(&mut self) {
        let p = self.p;
        let ui = &*self.ui;
        for (i, name) in ["热门歌单", "最新音乐"].iter().enumerate() {
            let x = 258. + i as f32 * 131.;
            let selected = self.app.discovery.hero_page == i;
            let b = hit(ui, area(x - 4., 566., 118., 43.));
            bold(
                ui,
                x,
                587.,
                name,
                if selected { 23. } else { 19. },
                if selected {
                    p.ink
                } else if b.hovered() {
                    ACC
                } else {
                    p.faint
                },
            );
            if b.clicked() {
                self.app.discovery.hero_page = i;
                self.app.discovery.cards = 0;
                if i == 1 && !self.app.s.private && self.app.profile.is_some() {
                    self.app.request(Some(1))
                }
            }
        }
        let lists = self.app.discovery.hero_page == 0;
        let tracks = if lists { vec![] } else { self.app.latest() };
        let pages = if lists {
            MIX.len() / 6
        } else {
            tracks.len().div_ceil(6).max(1)
        };
        let d = &mut self.app.discovery;
        d.cards = d.cards.min(pages - 1);
        label(
            ui,
            1309.,
            587.,
            format!("{} / {}", d.cards + 1, pages),
            13.,
            p.grey,
        );
        if self
            .art
            .ib(ui, "chevron-left", (1277., 587.), 19., p.grey, "上一页")
        {
            d.cards = (d.cards + pages - 1) % pages
        }
        if self
            .art
            .ib(ui, "chevron-right", (1384., 587.), 19., p.grey, "下一页")
        {
            d.cards = (d.cards + 1) % pages
        }
        if lists {
            self.mood_tags(536., 587., false);
            self.shelf(618., false);
        } else {
            let text = if self.app.request.is_some() {
                "正在查询新歌榜…"
            } else if self.app.s.charts.contains_key(&1) {
                "网易云新歌榜  /  最近导入"
            } else if self.app.s.tracks.iter().any(|t| t.path.is_some()) {
                "最近导入"
            } else {
                "华语精选 · 连接新歌榜后更新"
            };
            label(ui, 540., 587., text, 14., p.faint);
            self.small_rows(&tracks, 6 * self.app.discovery.cards, 620., 3);
        }
    }
    fn small_rows(&mut self, ids: &[String], start: usize, top: f32, rows: usize) {
        let p = self.p;
        let ui = &*self.ui;
        for (i, id) in ids.iter().enumerate().skip(start).take(rows * 2) {
            let n = i - start;
            let col = n / rows;
            let row = n % rows;
            let x = 258. + col as f32 * 582.;
            let y = top + row as f32 * 75.;
            let Some(t) = self.app.track(id).cloned() else {
                continue;
            };
            let current = self.app.s.current.as_ref() == Some(id);
            let a = area(x - 4., y - 5., 561., 66.);
            if current || ui.rect_contains_pointer(a) {
                rect(ui, a, 9, p.panel)
            }
            photo(ui, self.art.texture(&t), area(x + 3., y, 54., 54.), 7);
            bold(
                ui,
                x + 73.,
                y + 14.,
                shorten(&t.title, 18),
                16.,
                if current { ACC } else { p.ink },
            );
            label(
                ui,
                x + 73.,
                y + 40.,
                shorten(&format!("{}   /   {}", t.artist, t.album), 23),
                13.,
                p.faint,
            );
            label(ui, x + 385., y + 27., timestamp(t.duration), 13., p.faint);
            if hit(ui, area(x, y, 444., 55.)).clicked() {
                if current {
                    self.app.toggle()
                } else {
                    self.app.list(ids.to_vec(), i)
                }
            }
            if self.art.ib(
                ui,
                "heart",
                (x + 476., y + 27.),
                18.,
                if self.app.s.liked.contains(id) {
                    ACC
                } else {
                    p.faint
                },
                "喜欢",
            ) {
                self.app.like(id)
            }
            if self
                .art
                .ib(ui, "more", (x + 527., y + 27.), 18., p.grey, "歌曲菜单")
            {
                self.app.target = id.clone();
                self.app.show(Panel::Menu)
            }
        }
    }
    pub(crate) fn daily(&mut self) {
        let ui = &*self.ui;
        let a = self.art;
        let p = self.p;
        let today = Local::now();
        let variant = (today.ordinal0() as usize) % 3;
        bold(ui, 258., 105., "每日推荐", 30., p.ink);
        if pill(
            ui,
            area(1124., 85., 136., 37.),
            if self.app.discovery.basis {
                "收起推荐依据"
            } else {
                "推荐依据"
            },
            p.raised,
            p.ink,
        ) {
            self.app.discovery.basis = !self.app.discovery.basis
        }
        if pill(ui, area(1277., 85., 123., 37.), "换一换", p.raised, p.ink) {
            self.app.seed = self.app.seed.wrapping_add(1);
            self.app.offset = 0;
        }
        let ids = self.app.daily();
        let liked = ids
            .iter()
            .filter(|id| self.app.s.liked.contains(*id))
            .count();
        let heard = ids
            .iter()
            .filter(|id| self.app.s.recent.contains(*id))
            .count();
        let fresh = ids
            .iter()
            .filter(|id| !self.app.s.recent.contains(*id) && !self.app.s.liked.contains(*id))
            .count();
        let hero = area(258., 140., 1142., 225.);
        crop(
            ui,
            &a.cinema,
            hero,
            area(0., variant as f32 / 3. + 0.026, 1., 0.236),
            16,
        );
        rect(ui, hero, 16, Color32::from_black_alpha(56));
        label(
            ui,
            297.,
            175.,
            format!("声屿日签      ──      {}", today.format("%m / %d")),
            14.,
            rgb(0xffca9f),
        );
        font(
            ui,
            296.,
            226.,
            ["日落时，听见你", "沿着晚风去旅行", "此刻，留给自己"][variant],
            39.,
            WHITE,
            "serif",
        );
        label(
            ui,
            297.,
            267.,
            format!(
                "{} 首精选      /      收藏 {liked} 首  ·  听过 {heard} 首  ·  新面孔 {fresh} 首",
                ids.len()
            ),
            14.,
            WHITE,
        );
        let active = self.app.s.queue == ids && self.app.audio.playing();
        if pill(
            ui,
            area(296., 299., 124., 39.),
            if active {
                "暂停播放"
            } else {
                "播放全部"
            },
            ACC,
            WHITE,
        ) {
            self.app.play_set(ids.clone())
        }
        if pill(
            ui,
            area(432., 299., 142., 39.),
            "查看今日歌单",
            Color32::from_black_alpha(108),
            WHITE,
        ) {
            self.app.discovery.daily_tab = 5;
            self.app.offset = 0
        }
        if self.app.discovery.basis {
            rect(
                ui,
                area(887., 165., 474., 170.),
                13,
                Color32::from_black_alpha(170),
            );
            bold(ui, 914., 200., "今天的选择", 19., WHITE);
            label(
                ui,
                915.,
                241.,
                "综合收藏、常听歌手、近期收听和当前风格排序。",
                15.,
                WHITE,
            );
            label(
                ui,
                915.,
                273.,
                "优先使用本地录音，其他曲目由平台验证播放权限。",
                15.,
                WHITE,
            );
            label(
                ui,
                915.,
                305.,
                "私密收听不参与推荐计算。",
                14.,
                rgb(0xffca9f),
            );
        }
        self.mood_tags(258., 394., true);
        let ui = &*self.ui;
        let stories = if self.app.s.log.is_empty() && self.app.s.liked.is_empty() {
            vec![]
        } else {
            self.app.stories()
        };
        let latest = self.app.latest();
        let counts = [
            MIX.len(),
            online::CHARTS.len(),
            broadcast::STATIONS.len(),
            latest.len(),
            stories.len(),
            ids.len(),
        ];
        if self.app.discovery.daily_tab == 4 && stories.is_empty() {
            self.app.discovery.daily_tab = 0
        }
        let mut x = 258.;
        for (i, name) in [
            "热门歌单",
            "排行榜",
            "电台",
            "新歌推荐",
            "音乐故事",
            "今日歌曲",
        ]
        .iter()
        .enumerate()
        {
            if i == 4 && stories.is_empty() {
                continue;
            }
            let active = self.app.discovery.daily_tab == i;
            let r = area(x, 427., 141., 38.);
            if pill(
                ui,
                r,
                &format!("{name}   {}", counts[i]),
                if active { p.raised } else { p.bg },
                if active { ACC } else { p.grey },
            ) {
                self.app.discovery.daily_tab = i;
                self.app.offset = 0;
                self.app.discovery.cards = 0;
                if i == 3 && !self.app.s.private && self.app.profile.is_some() {
                    self.app.request(Some(1))
                }
            }
            x += 146.;
        }
        if self.app.request.is_some() {
            label(ui, 1215., 395., "正在更新在线曲目…", 13., p.faint)
        } else if let Some(err) = &self.app.playback.catalog_error {
            label(ui, 1067., 395., shorten(err, 23), 13., ACC)
        }
        let section = self.app.discovery.daily_tab;
        match section {
            0 => {
                self.app.discovery.cards = self.app.discovery.cards.min(1);
                if pill(
                    ui,
                    area(1257., 429., 140., 34.),
                    &format!("换页    {} / 2", self.app.discovery.cards + 1),
                    p.panel,
                    p.grey,
                ) {
                    self.app.discovery.cards ^= 1
                }
                self.shelf(484., true);
                let ui = &*self.ui;
                bold(ui, 258., 706., "今日歌曲", 20., p.ink);
                if pill(
                    ui,
                    area(1257., 688., 140., 34.),
                    "查看全部  ›",
                    p.panel,
                    p.grey,
                ) {
                    self.app.discovery.daily_tab = 5;
                    self.app.offset = 0
                }
                for (i, id) in ids.iter().take(6).enumerate() {
                    let x = 258. + (i % 3) as f32 * 388.;
                    let y = 736. + (i / 3) as f32 * 61.;
                    if let Some(t) = self.app.track(id) {
                        photo(ui, a.texture(t), area(x, y, 47., 47.), 7);
                        bold(ui, x + 62., y + 12., shorten(&t.title, 14), 15., p.ink);
                        label(ui, x + 62., y + 37., shorten(&t.artist, 17), 13., p.faint);
                        label(ui, x + 287., y + 24., timestamp(t.duration), 13., p.faint);
                    }
                    let button = hit(ui, area(x, y, 350., 47.));
                    if button.clicked() {
                        self.app.list(ids.clone(), i)
                    }
                    if button.secondary_clicked() {
                        self.app.target = id.clone();
                        self.app.show(Panel::Menu)
                    }
                }
            }
            1 | 2 | 4 => {
                let data = if section == 1 {
                    online::CHARTS
                        .iter()
                        .enumerate()
                        .map(|(i, (name, _))| {
                            (
                                *name,
                                self.app
                                    .s
                                    .charts
                                    .get(&i)
                                    .map_or("打开榜单".to_owned(), |b| {
                                        format!("{} 首可播", b.ids.len())
                                    }),
                            )
                        })
                        .collect::<Vec<_>>()
                } else if section == 2 {
                    broadcast::STATIONS
                        .iter()
                        .map(|(_, name, category)| (*name, format!("央广  ·  {category}")))
                        .collect()
                } else {
                    stories
                        .iter()
                        .map(|(name, caption, _)| (*name, caption.clone()))
                        .collect()
                };
                let columns = if data.len() > 8 { 5 } else { 4 };
                let w = 1156. / columns as f32;
                for (i, (name, subtitle)) in data.iter().enumerate() {
                    let x = 258. + (i % columns) as f32 * w;
                    let y = 486. + (i / columns) as f32 * 183.;
                    let r = area(x, y, w - 16., 166.);
                    let btn = hit(ui, r);
                    crop(
                        ui,
                        &a.sleeves[(3 * i + section * 2) % 20],
                        r,
                        area(0., 0.19, 1., 0.62),
                        12,
                    );
                    rect(
                        ui,
                        r,
                        12,
                        Color32::from_black_alpha(if btn.hovered() { 79 } else { 124 }),
                    );
                    bold(ui, x + 18., y + 93., name, 21., WHITE);
                    label(ui, x + 18., y + 132., shorten(subtitle, 15), 14., WHITE);
                    if btn.clicked() {
                        if section == 1 {
                            self.app.discovery.local_chart = 0;
                            self.app.request(Some(i));
                            self.app.go(Page::Charts)
                        } else if section == 2 {
                            self.app
                                .play(&format!("cnr-{}", broadcast::STATIONS[i].0), 0.);
                        } else {
                            self.app.play_set(stories[i].2.clone())
                        }
                    }
                }
            }
            _ => {
                let mut list = if section == 3 { latest } else { ids };
                self.app.sort_list(&mut list);
                self.song_table(list, 495., 5);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::State;
    #[test]
    fn deterministic_daily_is_distinct_and_filters_unavailable_sources() {
        let mut app = Music::from_state(State::default(), None);
        app.like("editor-0");
        let a = app.daily();
        assert_eq!(a.len(), 20);
        assert_eq!(a, app.daily());
        assert_eq!(a[0], "editor-0");
        assert_eq!(a.iter().collect::<HashSet<_>>().len(), a.len());
        app.seed += 1;
        assert_ne!(app.daily(), a);
        app.playback
            .blocked
            .insert("editor-0".into(), std::time::Instant::now());
        assert!(!app.daily().iter().any(|s| s == "editor-0"));
        let no_streams = app
            .s
            .tracks
            .iter()
            .filter(|t| online::online(t))
            .map(|t| (t.id.clone(), std::time::Instant::now()))
            .collect();
        app.playback.blocked = no_streams;
        assert_eq!(app.daily().len(), 6);
    }
    #[test]
    fn stories_only_use_recorded_history_and_likes() {
        let mut app = Music::from_state(State::default(), None);
        assert!(app.stories().is_empty());
        app.like("2");
        assert_eq!(app.stories().len(), 1);
        app.s.log.push((Local::now().timestamp(), "3".into()));
        assert!(app.stories().len() >= 3)
    }
}

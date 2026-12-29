//! Native global search, sharing the same playback and menu behavior as the library.
use crate::{
    art::*,
    discovery::{Group, Results},
    model::{Music, Page, Panel},
    views::View,
};
const TABS: [&str; 7] = ["综合", "单曲", "歌手", "专辑", "歌单", "歌词", "电台"];
impl Music {
    pub(crate) fn open_group(&mut self, name: String, artist: bool) {
        if artist {
            self.artist = name;
            self.go(Page::Artist)
        } else {
            self.discovery.album = name;
            self.go(Page::Album)
        }
    }
    pub fn network_search(&mut self) {
        if self.query.trim().is_empty() {
            self.open_search();
            return;
        }
        self.search();
        self.discovery.tab = 1;
        self.discovery.source = 2;
        self.discovery.liked_only = false;
        self.request(None)
    }
}
impl View<'_> {
    pub fn search_page(&mut self) {
        let ui = &*self.ui;
        let p = self.p;
        let app = &mut *self.app;
        let found = app.results();
        let counts = found.counts();
        bold(
            ui,
            257.,
            109.,
            format!("搜索  “{}”", shorten(&app.query, 17)),
            27.,
            p.ink,
        );
        let status = if app.request.is_some() {
            "正在验证在线音源…".to_owned()
        } else if let Some(error) = &app.playback.catalog_error {
            shorten(error, 45)
        } else if !app.web.is_empty() {
            let playable = app
                .web
                .iter()
                .filter(|id| app.playback.checked(id) || app.resolve(id).is_some())
                .count();
            let unknown = app
                .web
                .iter()
                .filter(|id| {
                    !app.playback.checked(id)
                        && !app.playback.blocked(id)
                        && app.resolve(id).is_none()
                })
                .count();
            let mut text = format!(
                "在线返回 {} 首   ·   已确认可播 {} 首",
                app.web.len(),
                playable
            );
            if unknown > 0 {
                text.push_str(&format!("   ·   {unknown} 首待验证"));
            }
            text
        } else {
            format!(
                "{} 首歌曲   ·   {} 位歌手   ·   {} 张专辑   ·   {} 个歌单",
                counts[1], counts[2], counts[3], counts[4]
            )
        };
        label(ui, 258., 147., status, 14., p.faint);
        if pill(
            ui,
            area(1010., 93., 115., 39.),
            "修改关键词",
            p.raised,
            p.ink,
        ) {
            app.open_search()
        }
        if pill(ui, area(1140., 93., 120., 39.), "搜索网易云", ACC, WHITE) {
            app.network_search()
        }
        let sort = match app.discovery.sort {
            5 => "最热",
            1 => "歌曲名",
            _ => "最相关",
        };
        if pill(
            ui,
            area(1276., 93., 122., 39.),
            &format!("排序 · {sort}"),
            p.raised,
            p.ink,
        ) {
            app.discovery.sort = match app.discovery.sort {
                0 => 5,
                5 => 1,
                _ => 0,
            };
            app.discovery.descending = false;
            app.offset = 0;
        }
        for (i, tab) in TABS.iter().enumerate() {
            let r = area(253. + 146. * i as f32, 172., 132., 43.);
            let active = app.discovery.tab == i;
            let title = if i == 0 {
                tab.to_string()
            } else {
                format!("{tab}  {}", counts[i])
            };
            if pill(
                ui,
                r,
                &title,
                if active { p.raised } else { p.bg },
                if active { ACC } else { p.grey },
            ) {
                app.discovery.tab = i;
                app.offset = 0;
            }
        }
        line(ui, 257., 225., 1143., p.line);
        label(ui, 259., 256., "来源", 13., p.faint);
        for (i, name) in ["本地", "在线", "试听", "电台"].iter().enumerate() {
            let flag = 1u8 << i;
            let on = app.discovery.source & flag != 0;
            if pill(
                ui,
                area(312. + i as f32 * 85., 240., 77., 32.),
                name,
                p.raised,
                if on { ACC } else { p.grey },
            ) {
                app.discovery.source ^= flag;
                app.offset = 0
            }
        }
        if pill(
            ui,
            area(668., 240., 102., 32.),
            "只看收藏",
            p.raised,
            if app.discovery.liked_only {
                ACC
            } else {
                p.grey
            },
        ) {
            app.discovery.liked_only = !app.discovery.liked_only;
            app.offset = 0;
        }
        if pill(ui, area(787., 240., 89., 32.), "重置筛选", p.bg, p.faint) {
            app.discovery.source = 0;
            app.discovery.liked_only = false;
            app.discovery.reset_query();
            app.offset = 0;
        }
        if app.discovery.tab == 5 {
            label(ui, 943., 256., app.discovery.coverage(), 13., p.faint)
        } else if !found.songs.is_empty()
            && pill(ui, area(1272., 238., 123., 35.), "播放全部", ACC, WHITE)
        {
            app.play_set(found.songs.clone())
        }
        let tab = app.discovery.tab;
        match tab {
            0 => self.summary(&found),
            1 => self.song_table(found.songs, 302., 8),
            6 => self.song_table(found.radio, 302., 8),
            5 => self.lyric_results(&found),
            _ => self.groups(&found, tab),
        }
    }
    fn page_controls(&mut self, count: usize, per_page: usize, y: f32) -> usize {
        let ui = &*self.ui;
        let a = self.art;
        let p = self.p;
        let app = &mut *self.app;
        let last = count.saturating_sub(1) / per_page;
        app.offset = app.offset.min(last);
        if last > 0 {
            label(
                ui,
                1237.,
                y,
                format!("{} / {}", app.offset + 1, last + 1),
                13.,
                p.faint,
            );
            let d = if ui.rect_contains_pointer(area(255., y, 1130., 857. - y)) {
                ui.input(|i| i.raw_scroll_delta.y)
            } else {
                0.
            };
            if a.ib(ui, "chevron-left", (1345., y), 18., p.grey, "上一页") || d > 0. {
                app.offset = app.offset.saturating_sub(1)
            }
            if a.ib(ui, "chevron-right", (1384., y), 18., p.grey, "下一页") || d < 0. {
                app.offset = (app.offset + 1).min(last)
            }
        }
        app.offset * per_page
    }
    fn groups(&mut self, results: &Results, tab: usize) {
        let rows = match tab {
            2 => results.artists.clone(),
            3 => results.albums.clone(),
            _ => results
                .playlists
                .iter()
                .filter_map(|&i| {
                    self.app.s.playlists.get(i).map(|p| Group {
                        title: p.name.clone(),
                        ids: p.ids.clone(),
                    })
                })
                .collect(),
        };
        let start = self.page_controls(rows.len(), 12, 305.);
        let ui = &*self.ui;
        let a = self.art;
        let p = self.p;
        if rows.is_empty() {
            middle(
                ui,
                area(260., 510., 1138., 56.),
                "没有找到相关内容",
                17.,
                p.grey,
            )
        }
        for (i, row) in rows.iter().skip(start).take(12).enumerate() {
            let x = 258. + (i % 3) as f32 * 387.;
            let y = 342. + (i / 3) as f32 * 125.;
            let r = area(x, y, 364., 108.);
            let b = hit(ui, r);
            rect(ui, r, 12, if b.hovered() { p.raised } else { p.panel });
            let cover = area(x + 14., y + 14., 80., 80.);
            if let Some(t) = row.ids.first().and_then(|id| self.app.track(id)) {
                photo(ui, a.texture(t), cover, if tab == 2 { 40 } else { 8 })
            } else {
                a.tile(ui, i, cover)
            }
            bold(ui, x + 113., y + 37., shorten(&row.title, 13), 16., p.ink);
            label(
                ui,
                x + 113.,
                y + 72.,
                format!("{}   ·   {} 首", TABS[tab], row.ids.len()),
                14.,
                p.faint,
            );
            if b.clicked() {
                if tab == 4 {
                    self.app.playlist = results.playlists[start + i];
                    self.app.go(Page::Playlist)
                } else {
                    self.app.open_group(row.title.clone(), tab == 2)
                }
                return;
            }
        }
    }
    fn lyric_results(&mut self, found: &Results) {
        let start = self.page_controls(found.lines.len(), 6, 303.);
        let ui = &*self.ui;
        let a = self.art;
        let p = self.p;
        let app = &mut *self.app;
        if found.lines.is_empty() {
            middle(
                ui,
                area(258., 480., 1140., 90.),
                if app.discovery.indexing() {
                    "正在读取本地歌词，找到匹配的句子后会在这里显示"
                } else {
                    "没有找到对应的歌词，可在歌曲菜单中导入 LRC"
                },
                16.,
                p.grey,
            )
        }
        for (i, (id, at, text)) in found.lines.iter().skip(start).take(6).enumerate() {
            let Some(t) = app.track(id).cloned() else {
                continue;
            };
            let y = 335. + i as f32 * 87.;
            let r = area(258., y, 1140., 77.);
            let b = hit(ui, area(258., y, 984., 77.));
            rect(ui, r, 11, if b.hovered() { p.raised } else { p.panel });
            photo(ui, a.texture(&t), area(270., y + 10., 56., 56.), 7);
            bold(ui, 350., y + 24., shorten(text, 47), 17., p.ink);
            label(
                ui,
                350.,
                y + 53.,
                format!(
                    "{}    ·    {}",
                    shorten(&t.title, 20),
                    shorten(&t.artist, 18)
                ),
                13.,
                p.faint,
            );
            label(ui, 1194., y + 38., timestamp(*at), 15., ACC);
            if b.clicked() {
                if app.current().id == *id && app.loaded {
                    app.seek(*at);
                    if !app.audio.playing() {
                        app.toggle()
                    }
                } else {
                    app.list_at(vec![id.clone()], 0, *at)
                }
            }
            if pill(
                ui,
                area(1282., y + 20., 93., 36.),
                "查看歌词",
                p.raised,
                p.grey,
            ) {
                app.open_lyrics(Some(id.clone()))
            }
        }
    }
    fn summary(&mut self, found: &Results) {
        let ui = &*self.ui;
        let a = self.art;
        let p = self.p;
        let app = &mut *self.app;
        bold(ui, 258., 307., "最佳匹配", 19., p.ink);
        if let Some(t) = found
            .songs
            .first()
            .or(found.radio.first())
            .and_then(|id| app.track(id))
            .cloned()
        {
            let hero = area(258., 337., 683., 144.);
            rect(ui, hero, 14, p.panel);
            photo(ui, a.texture(&t), area(275., 353., 112., 112.), 9);
            bold(ui, 410., 375., shorten(&t.title, 20), 21., p.ink);
            label(
                ui,
                410.,
                408.,
                format!("{}   /   {}", shorten(&t.artist, 12), shorten(&t.album, 13)),
                14.,
                p.grey,
            );
            label(ui, 410., 444., app.source_label(&t), 13., ACC);
            if pill(ui, area(803., 420., 112., 38.), "播放", ACC, WHITE) {
                app.play(&t.id, 0.);
            }
            if hit(ui, area(258., 337., 533., 144.)).clicked() {
                app.target = t.id;
                app.panel = Panel::Menu
            }
        } else {
            label(
                ui,
                258.,
                395.,
                "没有本地命中，试试「搜索网易云」或切换分类",
                16.,
                p.grey,
            )
        }
        for (i, (name, len)) in [
            ("歌手", found.artists.len()),
            ("专辑", found.albums.len()),
            ("歌单", found.playlists.len()),
            ("歌词", found.lines.len()),
        ]
        .iter()
        .enumerate()
        {
            let x = 965. + (i % 2) as f32 * 224.;
            let y = 337. + (i / 2) as f32 * 78.;
            let r = area(x, y, 211., 66.);
            rect(ui, r, 11, p.panel);
            label(ui, x + 20., y + 32., name, 15., p.grey);
            bold(ui, x + 150., y + 32., len.to_string(), 20., p.ink);
            if hit(ui, r).clicked() {
                app.discovery.tab = i + 2;
                app.offset = 0
            }
        }
        bold(ui, 258., 518., "单曲", 19., p.ink);
        if pill(ui, area(808., 501., 128., 34.), "查看全部", p.panel, p.grey) {
            app.discovery.tab = 1;
            app.offset = 0
        }
        for (i, id) in found.songs.iter().take(5).enumerate() {
            let Some(t) = app.track(id).cloned() else {
                continue;
            };
            let y = 547. + i as f32 * 61.;
            let title = hit(ui, area(258., y, 538., 56.));
            if title.hovered() {
                rect(ui, title.rect, 8, p.raised)
            }
            photo(ui, a.texture(&t), area(263., y + 4., 46., 46.), 6);
            bold(ui, 326., y + 15., shorten(&t.title, 21), 15., p.ink);
            label(ui, 326., y + 39., shorten(&t.artist, 20), 13., p.faint);
            label(ui, 718., y + 27., timestamp(t.duration), 13., p.faint);
            if title.clicked() {
                app.list(found.songs.clone(), i)
            }
            if a.ib(
                ui,
                "heart",
                (851., y + 26.),
                18.,
                if app.s.liked.contains(id) {
                    ACC
                } else {
                    p.grey
                },
                "喜欢",
            ) {
                app.like(id)
            }
            if a.ib(ui, "more", (918., y + 26.), 20., p.grey, "更多") {
                app.target = id.clone();
                app.panel = Panel::Menu
            }
        }
        let mut relevant: Vec<String> = vec![];
        for t in found.songs.iter().take(12).filter_map(|id| app.track(id)) {
            for name in [&t.artist, &t.album] {
                if !name.is_empty() && name != &app.query && !relevant.contains(name) {
                    relevant.push(name.clone())
                }
            }
        }
        if !relevant.is_empty() {
            bold(ui, 966., 518., "相关搜索", 18., p.ink);
            for (i, term) in relevant.iter().take(4).enumerate() {
                let x = 966. + i as f32 % 2. * 219.;
                let y = 551. + (i / 2) as f32 * 50.;
                if pill(
                    ui,
                    area(x, y, 205., 38.),
                    &shorten(term, 12),
                    p.raised,
                    p.grey,
                ) {
                    app.query = term.clone();
                    app.search();
                    return;
                }
            }
        }
        if let Some((id, at, line_text)) = found.lines.first() {
            bold(ui, 966., 682., "歌词片段", 18., p.ink);
            rect(ui, area(966., 714., 430., 105.), 11, p.panel);
            label(ui, 981., 746., shorten(line_text, 23), 15., p.ink);
            if let Some(t) = app.track(id) {
                label(
                    ui,
                    981.,
                    784.,
                    format!("{}   ·   {}", shorten(&t.title, 15), timestamp(*at)),
                    14.,
                    ACC,
                )
            }
            if hit(ui, area(966., 714., 430., 105.)).clicked() {
                app.list_at(vec![id.clone()], 0, *at)
            }
        } else {
            let related = app
                .s
                .liked
                .iter()
                .filter_map(|id| app.track(id))
                .filter(|t| !found.songs.contains(&t.id))
                .take(3)
                .cloned()
                .collect::<Vec<_>>();
            if !related.is_empty() {
                bold(ui, 966., 682., "从你的收藏发现", 18., p.ink)
            }
            for (i, t) in related.iter().enumerate() {
                let y = 720. + i as f32 * 46.;
                label(
                    ui,
                    966.,
                    y,
                    format!(
                        "{}    ·    {}",
                        shorten(&t.title, 12),
                        shorten(&t.artist, 10)
                    ),
                    14.,
                    p.grey,
                );
                if hit(ui, area(966., y - 20., 432., 40.)).clicked() {
                    app.play(&t.id, 0.);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filtering_counts_and_metadata_are_local_until_requested() {
        let mut app = Music::from_state(Default::default(), None);
        app.query = "郭顶".into();
        let found = app.results();
        assert_eq!(found.artists.len(), 1);
        assert!(found.songs.len() >= 4);
        app.discovery.source = 1;
        assert!(app.results().songs.is_empty());
        app.discovery.source = 2;
        app.discovery.liked_only = true;
        app.like("editor-0");
        assert_eq!(app.results().songs, ["editor-0"]);
        assert!(app.request.is_none())
    }
    #[test]
    fn provider_results_exclude_stale_cards_and_local_submit_drops_previous_request() {
        let mut app = Music::from_state(Default::default(), None);
        app.query = "郭顶".into();
        app.discovery.source = 2;
        let mut track = app.track("editor-0").unwrap().clone();
        track.id = "netease-100".into();
        app.s.tracks.push(track);
        app.reindex();
        app.web.push("netease-100".to_owned());
        assert_eq!(app.results().songs, ["netease-100"]);
        let (tx, rx) = std::sync::mpsc::channel();
        app.request = Some((None, app.query.clone(), rx));
        app.search();
        assert!(tx.send(Ok(Default::default())).is_err());
        assert!(app.web.is_empty());
        assert!(app.results().songs.contains(&"editor-0".to_owned()));
        let (_, rx) = std::sync::mpsc::channel();
        app.request = Some((Some(0), String::new(), rx));
        app.search();
        assert!(
            app.request.is_some(),
            "a separate chart refresh should continue"
        );
    }
    #[test]
    fn categories_follow_filtered_songs_and_stay_selected_during_search() {
        let mut app = Music::from_state(Default::default(), None);
        app.query = "郭顶".into();
        app.search();
        let found = app.results();
        assert_eq!(found.albums.len(), 2);
        assert_eq!(
            found.albums.iter().map(|g| g.ids.len()).sum::<usize>(),
            found.songs.len()
        );
        app.discovery.tab = 3;
        app.query = "飞行器的执行周期".into();
        app.search();
        assert_eq!(app.discovery.tab, 3);
        assert_eq!(app.results().artists[0].title, "郭顶");
        app.discovery.liked_only = true;
        assert!(app.results().albums.is_empty());
        app.like("editor-0");
        assert_eq!(app.results().albums[0].ids, ["editor-0"]);
        app.go(Page::Home);
        app.search();
        assert_eq!(app.discovery.tab, 0);
    }
    #[test]
    fn lyric_search_finds_a_timestamp_and_respects_source_filters() {
        let mut app = Music::from_state(Default::default(), None);
        app.query = "夜航西飞".into();
        app.ensure_index();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while app.results().lines.is_empty() && std::time::Instant::now() < deadline {
            app.poll_discovery();
            std::thread::sleep(std::time::Duration::from_millis(2))
        }
        let found = app.results();
        assert_eq!(found.lines[0].0, "1");
        assert_eq!(found.lines[0].1, 0.);
        app.discovery.source = 1;
        assert!(app.results().lines.is_empty())
    }
}

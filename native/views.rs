use crate::{art::*, broadcast, effects, model::*, online, preferences, stats};
use eframe::egui::*;

pub struct View<'a> {
    pub ui: &'a mut Ui,
    pub app: &'a mut Music,
    pub art: &'a Art,
    pub p: Palette,
}
pub(crate) const DOUYIN_LIST: usize = usize::MAX - 100;
pub(super) const PLAYER_HEIGHT: f32 = 88.;
pub(super) const SEEK_MARGIN: f32 = 10.;
pub(crate) fn key(i: usize) -> String {
    format!("editor-{i}")
}
pub(crate) const PICKS: [(usize, &str, &str); 12] = [
    (1, "落日收藏家", "陈粒 · 莫文蔚"),
    (0, "追浪的人", "许巍 · 朴树"),
    (6, "把周末还给自己", "陈粒 · 房东的猫"),
    (2, "沿海公路电台", "赵雷 · 伍佰"),
    (8, "午夜蓝调俱乐部", "郭顶 · 深夜独听"),
    (10, "山野来信", "朴树 · 许巍"),
    (12, "夜班列车", "郭顶 · 毛不易"),
    (15, "雨中的霓虹", "伍佰 · 赵雷"),
    (3, "花开半夏", "周杰伦 · 房东的猫"),
    (5, "逆风奔跑", "Beyond · 许巍"),
    (11, "旧日放映厅", "莫文蔚 · 郭顶"),
    (7, "一个人的午后", "陈粒 · 毛不易"),
];
pub(crate) const MIX: [[usize; 4]; 12] = [
    [7, 10, 2, 4],
    [3, 1, 11, 6],
    [2, 4, 5, 8],
    [6, 9, 1, 3],
    [12, 13, 15, 0],
    [1, 3, 6, 5],
    [0, 5, 13, 15],
    [9, 6, 12, 7],
    [8, 4, 2, 14],
    [11, 3, 1, 12],
    [10, 14, 13, 7],
    [2, 5, 7, 4],
];
// Each scene highlights a different set of six hand-picked lists.
pub(crate) const SCENES: [[usize; 6]; 7] = [
    [0, 1, 2, 3, 4, 5],
    [2, 0, 8, 11, 10, 3],
    [8, 11, 5, 0, 2, 10],
    [5, 6, 4, 11, 1, 2],
    [3, 7, 9, 1, 6, 5],
    [6, 4, 7, 10, 0, 11],
    [9, 1, 3, 7, 8, 5],
];
fn toggle_maximized(ui: &Ui) {
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    ui.ctx()
        .send_viewport_cmd(ViewportCommand::Maximized(!maximized))
}

/// The rectangles are in the same coordinates as the painted controls. Never
/// put a grip underneath a button: egui can give a press to both a click
/// widget and a different drag widget behind it.
pub(super) fn window_grip(ui: &Ui, r: Rect, title: bool) {
    if !r.is_positive() || ui.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
        return;
    }
    let id = ui
        .id()
        .with(("window-grip", r.min.x.to_bits(), r.min.y.to_bits()));
    let grip = ui.interact(r, id, Sense::click_and_drag());
    let drag = grip.drag_started_by(PointerButton::Primary);
    let maximize = title && grip.double_clicked_by(PointerButton::Primary);
    if drag || maximize {
        // egui may snap a press just outside a widget to its nearest edge.
        // Check the original press in layer coordinates, even after movement.
        let bounds = ui
            .ctx()
            .layer_transform_to_global(ui.layer_id())
            .map_or(r, |t| t * r);
        let start = ui
            .input(|i| i.pointer.press_origin())
            .or_else(|| ui.input(|i| i.pointer.interact_pos()));
        if start.is_some_and(|pos| bounds.contains(pos)) {
            if drag {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag)
            } else {
                toggle_maximized(ui)
            }
        }
    }
}

pub(super) fn window_buttons(ui: &Ui, art: &Art, y: f32, col: Color32) {
    let right = ui.max_rect().right();
    if art.ib(ui, "minimize", (right - 124., y), 17., col, "最小化") {
        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true))
    }
    if !ui.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        let (icon, tip) = if maximized {
            ("restore", "还原")
        } else {
            ("maximize", "最大化")
        };
        if art.ib(ui, icon, (right - 84., y), 17., col, tip) {
            toggle_maximized(ui)
        }
    }
    if art.ib(ui, "close", (right - 44., y), 19., col, "退出") {
        ui.ctx().send_viewport_cmd(ViewportCommand::Close)
    }
}

impl View<'_> {
    pub fn draw(&mut self, hide: &mut bool, controls_opacity: f32) {
        let p = self.p;
        match self.app.page {
            Page::Mv => {
                let id = self.app.current().id.clone();
                let pos = self.app.position();
                let scene = self.app.discovery.mv_scene;
                effects::visual(
                    self.ui,
                    self.art,
                    self.app.current(),
                    self.app.audio.spectrum(),
                    pos,
                    scene,
                );
                let ui = &*self.ui;
                let bounds = ui.max_rect();
                let width = bounds.width();
                let height = bounds.height();
                let dx = (width - 1440.) * 0.5;
                let dy = (height - 960.) * 0.5;
                let at = self.app.lyric_time();
                if let Some(n) = self.app.lyrics.current(at) {
                    let lyric = &self.app.lyrics[n].1;
                    let r = area(220. + dx, 761. + dy, 1000., 64.);
                    middle(ui, r, &shorten(lyric, 40), 25., p.ink);
                    if hit(ui, r).clicked() {
                        self.app.show(Panel::Lyrics)
                    }
                }
                if controls_opacity <= 0. {
                    return;
                }
                self.ui.multiply_opacity(controls_opacity);
                let ui = &*self.ui;
                window_grip(ui, area(660., 17., width - 811., 53.), true);
                for (i, title) in effects::SCENES.iter().enumerate() {
                    let active = scene == i;
                    if pill(
                        ui,
                        area(50. + i as f32 * 121., 34., 112., 37.),
                        title,
                        if active && p.light {
                            p.panel.gamma_multiply(0.92)
                        } else {
                            p.wash(if active { 0.2 } else { 0.065 })
                        },
                        if active { p.ink } else { p.grey },
                    ) {
                        self.app.discovery.mv_scene = i;
                    }
                }
                if self.art.ib(
                    ui,
                    "heart",
                    (854. + dx, 612. + dy),
                    23.,
                    if self.app.s.liked.contains(&id) {
                        ACC
                    } else {
                        p.ink
                    },
                    "喜欢",
                ) {
                    self.app.like(&id)
                }
                if self
                    .art
                    .ib(ui, "lyrics", (911. + dx, 612. + dy), 23., p.ink, "同步歌词")
                {
                    self.app.show(Panel::Lyrics)
                }
                if self
                    .art
                    .ib(ui, "more", (968. + dx, 612. + dy), 23., p.ink, "歌曲操作")
                {
                    self.app.target = id;
                    self.app.show(Panel::Menu)
                }
                crate::now_playing::fullscreen_button(ui, self.art, pos2(width - 103., 47.), p);
                if self
                    .art
                    .ib(ui, "close", (width - 50., 47.), 24., p.ink, "返回")
                {
                    self.app.back()
                }
            }
            Page::Now => self.now(controls_opacity),
            _ => {
                self.sidebar();
                match self.app.page {
                    Page::Home => self.home(),
                    Page::Daily => self.daily(),
                    Page::Radio => self.radio(),
                    Page::Search => self.search_page(),
                    Page::Time => {
                        if let Some(ids) = stats::time_machine(
                            self.ui,
                            self.art,
                            p,
                            &self.app.s,
                            &mut self.app.day,
                        ) {
                            self.app.play_set(ids)
                        }
                    }
                    Page::Report => {
                        match stats::report(
                            self.ui,
                            self.art,
                            p,
                            &self.app.s,
                            &mut self.app.range,
                            &mut self.app.discovery.report_tab,
                        ) {
                            Some(stats::ReportAction::Play(ids)) => self.app.play_set(ids),
                            Some(stats::ReportAction::Artist(name)) => {
                                self.app.open_group(name, true)
                            }
                            None => {}
                        }
                    }
                    Page::Settings => preferences::settings(self.ui, self.art, p, self.app),
                    _ => self.list_page(),
                }
                self.header(hide);
            }
        }
    }
    fn sidebar(&mut self) {
        let ui = &*self.ui;
        let p = self.p;
        let a = self.art;
        rect(ui, area(0., 0., 218., 873.), 0, p.side);
        photo(ui, &a.logo, area(28., 22., 35., 35.), 9);
        bold(ui, 74., 39., "声屿音乐", 21., p.ink);
        if hit(ui, area(15., 12., 174., 54.)).clicked() {
            self.app.go(Page::Home)
        }
        for (y, t) in [(102., "在线音乐"), (340., "我的音乐"), (631., "我的歌单")] {
            label(ui, 28., y, t, 13., p.faint)
        }
        for y in [312., 604.] {
            line(ui, 18., y, 182., p.line)
        }
        for (pg, k, t, y) in [
            (Page::Home, "compass", "发现音乐", 143.),
            (Page::Daily, "stars", "推荐", 188.),
            (Page::Charts, "chart", "排行榜", 233.),
            (Page::Radio, "broadcast", "电台", 278.),
            (Page::Liked, "heart", "我喜欢", 387.),
            (Page::Recent, "clock", "最近播放", 432.),
            (Page::Time, "rewind", "时光机", 477.),
            (Page::Library, "folder", "音乐库", 522.),
            (Page::Report, "equalizer", "听歌报告", 567.),
            (Page::Settings, "settings", "设置", 836.),
        ] {
            let r = area(16., y - 21., 186., 43.);
            let b = hit(ui, r);
            let active = self.app.page == pg;
            let col = if active { WHITE } else { p.grey };
            if active || b.hovered() {
                rect(ui, r, 10, if active { rgb(0xf6543a) } else { p.raised })
            }
            a.icon(ui, k, 39., y, 20., col);
            font(
                ui,
                63.,
                y,
                t,
                15.,
                col,
                if active { "bold" } else { "text" },
            );
            let n = match pg {
                Page::Liked => self.app.s.liked.len(),
                Page::Library => self
                    .app
                    .s
                    .tracks
                    .iter()
                    .filter(|t| t.path.is_some() && !t.missing)
                    .count(),
                _ => 0,
            };
            if n > 0 {
                middle(
                    ui,
                    area(150., y - 12., 42., 24.),
                    &n.to_string(),
                    12.,
                    if active { WHITE } else { p.faint },
                )
            }
            if b.clicked() {
                self.app.go(pg);
                if pg == Page::Charts && self.app.discovery.local_chart == 0 {
                    self.app.request(Some(self.app.chart))
                }
            }
        }
        if a.ib(ui, "plus", (182., 631.), 18., p.grey, "创建歌单") {
            self.app.target.clear();
            self.app.editing.clear();
            self.app.show(Panel::New)
        }
        let count = self.app.s.playlists.len();
        let mut first = ui
            .data(|d| d.get_temp::<usize>(Id::new("pl-scroll")).unwrap_or(0))
            .min(count.saturating_sub(3));
        let zone = area(10., 650., 194., 152.);
        if ui.rect_contains_pointer(zone) {
            let d = ui.input(|i| i.raw_scroll_delta.y);
            if d != 0. {
                first = (first as i32 - d.signum() as i32).clamp(0, count.saturating_sub(3) as i32)
                    as usize;
                ui.data_mut(|d| d.insert_temp(Id::new("pl-scroll"), first));
            }
        }
        if count == 0
            && pill(
                ui,
                area(24., 663., 167., 37.),
                "＋  创建我的歌单",
                p.raised,
                p.grey,
            )
        {
            self.app.target.clear();
            self.app.editing.clear();
            self.app.show(Panel::New)
        }
        for i in first..(first + 3).min(count) {
            let row = &self.app.s.playlists[i];
            let y = 677. + (i - first) as f32 * 46.;
            let r = area(16., y - 21., 186., 42.);
            let b = hit(ui, r);
            let on = self.app.page == Page::Playlist && self.app.playlist == i;
            if on || b.hovered() {
                rect(ui, r, 9, p.raised)
            }
            let id = row
                .ids
                .first()
                .and_then(|id| self.app.track(id))
                .map(|t| t.art)
                .unwrap_or(i);
            a.tile(ui, id, area(27., y - 14., 28., 28.));
            label(
                ui,
                65.,
                y,
                shorten(&row.name, 9),
                14.,
                if on { ACC } else { p.grey },
            );
            if b.hovered() && !row.ids.is_empty() {
                let play = area(166., y - 15., 30., 30.);
                a.icon(ui, "play", 181., y, 16., ACC);
                if b.clicked() && ui.rect_contains_pointer(play) {
                    self.app.play_set(row.ids.clone());
                    continue;
                }
            }
            if b.clicked() {
                self.app.playlist = i;
                self.app.go(Page::Playlist)
            }
        }
    }
    fn header(&mut self, hide: &mut bool) {
        let ui = &mut *self.ui;
        let art = self.art;
        let p = self.p;
        let col = if self.app.page == Page::Home && !p.light {
            rgb(0xe4e7ee)
        } else {
            p.grey
        };
        if art.ib(ui, "chevron-left", (268., 38.), 20., col, "返回") {
            self.app.back()
        }
        if art.ib(ui, "chevron-right", (307., 38.), 20., col, "前进") {
            self.app.forward()
        }
        let opened = self.app.panel == Panel::Search;
        let expansion =
            ui.ctx()
                .animate_bool_with_time(Id::new("header-search-motion"), opened, 0.2);
        let bar = area(345., 18., 392. + 128. * expansion, 40.);
        if opened {
            ui.painter().rect_stroke(
                bar.expand(3.),
                23,
                Stroke::new(4f32, ACC.gamma_multiply(0.22)),
                StrokeKind::Inside,
            );
            ui.painter()
                .rect_stroke(bar, 20, Stroke::new(1f32, ACC), StrokeKind::Inside);
        }
        rect(
            ui,
            bar,
            20,
            if self.app.page == Page::Home && !p.light {
                Color32::from_white_alpha(22)
            } else {
                p.raised
            },
        );
        art.icon(ui, "search", 372., 38., 19., col);
        if opened {
            let edit = area(390., 22., bar.width() - 110., 32.);
            self.app.query_input(ui, Some((edit, col)));
            let esc = area(bar.right() - 58., 25., 44., 26.);
            let dismiss = ui
                .interact(esc, ui.id().with("search-dismiss"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            rect(
                ui,
                esc,
                9,
                p.wash(if dismiss.hovered() { 0.16 } else { 0.08 }),
            );
            middle(ui, esc, "Esc", 13., col);
            if dismiss.on_hover_text("关闭搜索").clicked() {
                self.app.panel = Panel::None
            }
        } else {
            label(
                ui,
                391.,
                38.,
                if self.app.page == Page::Search && !self.app.query.is_empty() {
                    shorten(&self.app.query, 17)
                } else {
                    "搜索歌曲、歌手、专辑或歌单".into()
                },
                14.,
                col,
            );
            label(ui, bar.right() - 61., 38., "Ctrl K", 12., col);
            // Preserve pointer capture while the search field changes width.
            if ui
                .interact(bar, ui.id().with("search-open"), Sense::click())
                .on_hover_cursor(CursorIcon::Text)
                .clicked()
            {
                self.app.open_search()
            }
        }
        window_grip(
            ui,
            area(bar.right() + 8., 0., 1056. - bar.right(), 72.),
            true,
        );
        window_grip(ui, area(196., 0., 47., 72.), true);
        photo(ui, &art.sleeves[13], area(1066., 22., 32., 32.), 16);
        label(
            ui,
            1109.,
            38.,
            if self.app.s.private {
                "私密收听"
            } else {
                "聆听者"
            },
            14.,
            col,
        );
        if art.ib(
            ui,
            "eye-off",
            (1193., 38.),
            18.,
            if self.app.s.private { ACC } else { col },
            "私密收听",
        ) {
            self.app.set_private(!self.app.s.private)
        }
        if art.ib(
            ui,
            if self.app.s.light { "moon" } else { "sun" },
            (1233., 38.),
            20.,
            col,
            "切换亮暗主题",
        ) {
            self.app.s.light = !self.app.s.light;
            self.app.changed()
        }
        if art.ib(ui, "chevron-down", (1276., 38.), 18., col, "隐藏到托盘") {
            *hide = true
        }
        window_buttons(ui, art, 38., col);
    }
    pub(super) fn player(&mut self, mini: &mut bool) {
        let ui = &*self.ui;
        let p = self.p;
        let art = self.art;
        let screen = ui.ctx().screen_rect();
        let w = screen.width();
        let right = w - 1440.;
        let center = right / 2.;
        let bottom = screen.bottom() - 960.;
        let top = screen.bottom() - PLAYER_HEIGHT;
        rect(ui, area(0., top, w, PLAYER_HEIGHT), 0, p.panel);
        let t = self.app.current().clone();
        let live = t.id.starts_with("cnr-");
        if live || !t.duration.is_finite() || t.duration <= 0. {
            line(ui, 0., top, w, p.line);
        } else if let Some(seconds) = seek_bar(ui, self.app, p, &t, top) {
            self.app.seek(seconds);
        }
        art.record(
            ui,
            art.texture(&t),
            59.,
            916. + bottom,
            30.,
            self.app.position(),
        );
        let (_, long_title) = fitted_text(
            ui,
            pos2(104., 903. + bottom),
            171.,
            &t.title,
            FontId::new(16., FontFamily::Name("bold".into())),
            p.ink,
        );
        let (_, long_artist) = fitted_text(
            ui,
            pos2(104., 929. + bottom),
            171.,
            &t.artist,
            FontId::proportional(13.),
            p.faint,
        );
        let song = hit(ui, area(20., top + 11., 265., 66.));
        let song = if long_title || long_artist {
            song.on_hover_text(format!("{}\n{}", t.title, t.artist))
        } else {
            song
        };
        if song.clicked() {
            if self.app.page == Page::Now {
                self.app.back()
            } else {
                self.app.go(Page::Now)
            }
        }
        if art.ib(
            ui,
            "heart",
            (301., 916. + bottom),
            21.,
            if self.app.s.liked.contains(&t.id) {
                ACC
            } else {
                p.grey
            },
            "喜欢",
        ) {
            self.app.like(&t.id)
        }
        if art.ib(ui, "more", (342., 916. + bottom), 22., p.grey, "歌曲菜单") {
            self.app.target = t.id.clone();
            self.app.show(Panel::Menu)
        }
        if let Some(id) = self.app.playback.loading() {
            if let Some(next) = self.app.track(id) {
                label(
                    ui,
                    375.,
                    905. + bottom,
                    format!("加载中 · {}", shorten(&next.title, 8)),
                    13.,
                    ACC,
                )
            }
            if pill(
                ui,
                area(373., 919. + bottom, 64., 24.),
                "取消",
                p.raised,
                p.grey,
            ) {
                self.app.toggle()
            }
        } else if let Some((id, error)) = self.app.playback.failed.clone() {
            let r = area(381., 893. + bottom, 103., 31.);
            rect(ui, r, 14, p.raised);
            middle(ui, r, "播放失败 · 重试", 12., ACC);
            if hit(ui, r).on_hover_text(error).clicked() {
                self.app.retry_track(&id)
            }
        } else if self.app.playback.buffering() {
            label(ui, 383., 906. + bottom, "正在缓冲…", 13., p.grey)
        } else if self.app.audio.playing() {
            for (i, v) in self.app.audio.spectrum().iter().step_by(2).enumerate() {
                let h = (*v * 29.).clamp(2., 28.);
                rect(
                    ui,
                    area(395. + i as f32 * 4., 917. + bottom - h / 2., 2., h),
                    1,
                    ACC,
                );
            }
        }
        let mode = self.app.s.mode;
        let controls_y = top + if live { 34. } else { PLAYER_HEIGHT * 0.5 };
        let modes = ["顺序播放", "列表循环", "单曲循环", "随机播放"];
        if art.ib(
            ui,
            ["arrow", "repeat", "repeat-one", "shuffle"][mode],
            (605. + center, controls_y),
            20.,
            p.grey,
            modes[mode],
        ) {
            self.app.s.mode = (mode + 1) % 4;
            self.app.notify(modes[self.app.s.mode]);
            self.app.reset_queue()
        }
        self.transport(720. + center, controls_y);
        let ui = &*self.ui;
        if art.ib(
            ui,
            "equalizer",
            (835. + center, controls_y),
            19.,
            if self.app.page == Page::Mv {
                ACC
            } else {
                p.grey
            },
            "全屏频谱",
        ) {
            if self.app.page == Page::Mv {
                self.app.back()
            } else {
                self.app.go(Page::Mv)
            }
        }
        if live {
            middle(
                ui,
                area(520. + center, 931. + bottom, 400., 17.),
                if self.app.audio.playing() {
                    "LIVE   ·   正在收听电台"
                } else {
                    "LIVE   ·   直播已暂停"
                },
                12.,
                ACC,
            )
        }
        if art.ib(
            ui,
            if self.app.s.muted {
                "volume-mute"
            } else {
                "volume"
            },
            (1111. + right, 916. + bottom),
            20.,
            p.grey,
            "静音",
        ) {
            self.app.mute()
        }
        if let Some(v) = slider(
            ui,
            1133. + right,
            916. + bottom,
            85.,
            if self.app.s.muted {
                0.
            } else {
                self.app.s.volume
            },
            p.line,
            p.grey,
        ) {
            self.app.volume(v)
        }
        if ui.rect_contains_pointer(area(1090. + right, 887. + bottom, 145., 58.)) {
            let d = ui.input(|i| i.raw_scroll_delta.y);
            if d != 0. {
                self.app.volume(self.app.s.volume + d.signum() * 0.05)
            }
        }
        if art.ib(
            ui,
            "sliders",
            (1255. + right, 916. + bottom),
            20.,
            p.grey,
            "均衡器",
        ) {
            self.app.show(Panel::Eq)
        }
        let word = area(1283. + right, 899. + bottom, 35., 34.);
        middle(ui, word, "词", 17., p.grey);
        if hit(ui, word).clicked() {
            self.app.show(Panel::Lyrics)
        }
        if art.ib(
            ui,
            "mini",
            (1347. + right, 916. + bottom),
            19.,
            p.grey,
            "迷你播放窗",
        ) {
            *mini = true
        }
        if art.ib(
            ui,
            "queue",
            (1391. + right, 916. + bottom),
            24.,
            p.grey,
            "播放队列",
        ) {
            self.app.show(Panel::Queue)
        }
        let badge = area(1398. + right, 896. + bottom, 25., 16.);
        rect(ui, badge, 8, ACC);
        middle(
            ui,
            badge,
            &self.app.s.queue.len().min(999).to_string(),
            11.,
            WHITE,
        );
    }
    fn transport(&mut self, x: f32, y: f32) {
        let ui = &*self.ui;
        if self
            .art
            .ib(ui, "previous", (x - 62., y), 23., self.p.ink, "上一首")
        {
            self.app.advance(-1, false)
        }
        let b = hit(ui, area(x - 22., y - 22., 44., 44.));
        ui.painter().circle_filled(
            pos2(x, y),
            if b.hovered() { 23. } else { 21. },
            rgb(0xf95439),
        );
        self.art.icon(
            ui,
            if self.app.playback.loading().is_some() {
                "close"
            } else if self.app.audio.playing() {
                "pause"
            } else {
                "play"
            },
            x,
            y,
            22.,
            WHITE,
        );
        let ripple = Id::new("player-ripple");
        let now = ui.input(|i| i.time);
        if b.clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(ripple, now));
            self.app.toggle()
        }
        if let Some(start) = ui.ctx().data(|d| d.get_temp::<f64>(ripple)) {
            let t = ((now - start) / 0.42) as f32;
            if (0.0..=1.0).contains(&t) {
                ui.painter().circle_stroke(
                    pos2(x, y),
                    22. + t * 13.,
                    Stroke::new(1.5f32, ACC.gamma_multiply(1. - t)),
                );
                ui.ctx().request_repaint()
            }
        }
        if self
            .art
            .ib(ui, "next", (x + 62., y), 23., self.p.ink, "下一首")
        {
            self.app.advance(1, false)
        }
    }
    pub fn mini(&mut self, show: &mut bool) {
        let ui = &*self.ui;
        let t = self.app.current().clone();
        window_grip(ui, area(0., 0., 327., 101.), false);
        window_grip(ui, area(327., 0., 164., 42.), false);
        window_grip(ui, area(0., 101., 132., 49.), false);
        self.art
            .record(ui, self.art.texture(&t), 69., 75., 54., self.app.position());
        fitted_text(
            ui,
            pos2(148., 47.),
            178.,
            &t.title,
            FontId::new(20., FontFamily::Name("bold".into())),
            self.p.ink,
        );
        fitted_text(
            ui,
            pos2(148., 80.),
            178.,
            &t.artist,
            FontId::proportional(14.),
            self.p.grey,
        );
        if self
            .art
            .ib(ui, "restore", (510., 26.), 21., self.p.ink, "返回主窗口")
        {
            *show = true
        }
        self.transport(415., 72.);
        let ui = &*self.ui;
        if let Some(v) = slider(
            ui,
            148.,
            117.,
            347.,
            self.app.position() / t.duration.max(1.),
            self.p.line,
            ACC,
        ) {
            self.app.seek(v * t.duration)
        }
    }
}
/// An edge-to-edge timeline. Preview with the pointer, then seek exactly once
/// on release. A new track gets a new interaction id, cancelling a stale drag.
fn seek_bar(ui: &Ui, app: &Music, p: Palette, t: &crate::library::Track, top: f32) -> Option<f32> {
    let w = ui.ctx().screen_rect().width();
    let hit_area = area(0., top - SEEK_MARGIN, w, SEEK_MARGIN * 2.);
    let id = ui.id().with(("song-timeline", &t.id));
    let mut pointer = None;
    let mut commit = false;
    let mut pressed = false;
    if app.panel == Panel::None && app.playback.loading().is_none() {
        let response = ui
            .interact(hit_area, id, Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::PointingHand);
        pressed =
            response.is_pointer_button_down_on() || response.dragged_by(PointerButton::Primary);
        commit = response.clicked_by(PointerButton::Primary)
            || response.drag_stopped_by(PointerButton::Primary);
        if response.hovered() || pressed || commit {
            pointer = ui
                .input(|i| i.pointer.latest_pos())
                .map(|pos| pos.x.clamp(0., w));
        }
    }
    let painter = ui.painter();
    let current = (app.position() / t.duration).clamp(0., 1.) * w;
    let expansion = ui
        .ctx()
        .animate_bool_with_time(id.with("hover"), pointer.is_some(), 0.10);
    let height = lerp(3.0..=8.0, expansion);
    let track = area(0., top - height * 0.5, w, height);
    let base = if p.light {
        rgb(0xe5e7ea)
    } else {
        rgb(0x3c4047)
    };
    painter.rect_filled(track, 0, base);
    let played = pointer.filter(|_| pressed || commit).unwrap_or(current);
    if played > 0. {
        painter.rect_filled(area(0., track.top(), played, height), 0, ACC);
    }
    let x = pointer?;
    let seconds = (x / w) * t.duration;
    let shadow = epaint::Shadow {
        offset: [0, 2],
        blur: 8,
        spread: 0,
        color: Color32::from_black_alpha(if p.light { 32 } else { 78 }),
    };
    let handle = Rect::from_center_size(pos2(played.clamp(8., w - 8.), top), Vec2::splat(16.));
    painter.add(shadow.as_shape(handle, 8));
    painter.circle_filled(handle.center(), 8., WHITE);
    painter.circle_stroke(
        handle.center(),
        8.,
        Stroke::new(1f32, Color32::from_black_alpha(22)),
    );

    let text = format!("{} / {}", timestamp(seconds), timestamp(t.duration));
    let job = painter.layout_no_wrap(
        text,
        FontId::new(13., FontFamily::Name("bold".into())),
        p.ink,
    );
    let width = (job.size().x + 28.).max(110.);
    let left = (x - width * 0.5).clamp(8., w - width - 8.);
    let bubble = area(left, top - 46., width, 30.);
    painter.add(shadow.as_shape(bubble, 15));
    painter.rect_filled(bubble, 15, p.dialog());
    painter.galley(bubble.center() - job.size() * 0.5, job, p.ink);
    commit.then_some(seconds)
}

fn slider(
    ui: &Ui,
    x: f32,
    y: f32,
    width: f32,
    ratio: f32,
    base: Color32,
    tint: Color32,
) -> Option<f32> {
    let r = area(x, y - 9., width, 18.);
    let resp = ui
        .interact(r, Id::new(("seek", x as i32)), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::PointingHand);
    let v = ratio.clamp(0., 1.) * width;
    rect(ui, area(x, y - 2., width, 4.), 2, base);
    rect(ui, area(x, y - 2., v, 4.), 2, tint);
    ui.painter()
        .circle_filled(pos2(x + v, y), if resp.hovered() { 6. } else { 4. }, tint);
    resp.interact_pointer_pos()
        .map(|pos| ((pos.x - x) / width).clamp(0., 1.))
}

impl View<'_> {
    fn home(&mut self) {
        let ui = &*self.ui;
        let a = self.art;
        let p = self.p;
        let feature = self.app.feature;
        let (idx, name, subtitle) = [
            (0, "水 星 记", "Mercury"),
            (9, "夏夜晚风", "Summer"),
            (7, "小 半", "Half"),
            (1, "平凡之路", "On the road"),
        ][feature];
        let hero = area(218., 0., 1222., 463.);
        if feature == 0 {
            let uv = if p.light {
                area(0., 0.21, 1., 0.675)
            } else {
                area(0., 0.035, 1., 0.945)
            };
            crop(ui, a.backdrop(ui.ctx(), p.light), hero, uv, 0)
        } else {
            crop(
                ui,
                &a.cinema,
                hero,
                area(0., (feature - 1) as f32 / 3. + 0.01, 1., 0.311),
                0,
            );
        }
        if p.light {
            let mut veil = Mesh::default();
            for (point, alpha) in [
                (hero.left_top(), 0.86),
                (hero.right_top(), 0.65),
                (hero.left_bottom(), 0.76),
                (hero.right_bottom(), 0.14),
            ] {
                veil.colored_vertex(point, p.bg.gamma_multiply(alpha));
            }
            veil.add_triangle(0, 1, 2);
            veil.add_triangle(2, 1, 3);
            ui.painter().add(veil);
        } else if feature != 0 {
            for i in 0..310 {
                rect(
                    ui,
                    area(218. + i as f32 * 4., 0., 4.3, 463.),
                    0,
                    Color32::from_black_alpha((158. - i as f32 * 0.65).max(20.) as u8),
                )
            }
        }
        for i in 0..78 {
            let c = p.bg.gamma_multiply(i as f32 / 78.);
            rect(ui, area(218., 385. + i as f32, 1222., 1.2), 0, c)
        }
        a.icon(
            ui,
            "wave",
            292.,
            138.,
            17.,
            if p.light { p.accent() } else { rgb(0xff9772) },
        );
        bold(
            ui,
            312.,
            138.,
            "声屿精选    ───    VOL. 06",
            13.,
            if p.light { p.accent() } else { rgb(0xff9875) },
        );
        font(
            ui,
            276.,
            212.,
            name,
            78.,
            if p.light { p.ink } else { rgb(0xfffbef) },
            "serif",
        );
        font(
            ui,
            [570., 611., 500., 611.][feature],
            230.,
            subtitle,
            61.,
            if p.light { p.accent() } else { rgb(0xff845e) },
            "script",
        );
        let track = key(idx);
        let available = self.app.playback_key(&track).is_some();
        let loading = self.app.playback.loading() == Some(&track);
        let selected =
            available && self.app.s.current.as_ref() == self.app.playback_key(&track).as_ref();
        let playing = selected && self.app.audio.playing();
        let Some(song) = self.app.track(&track).cloned() else {
            return;
        };
        if hit(ui, area(278., 265., 231., 45.)).clicked() {
            self.app.artist = song.artist.clone();
            self.app.go(Page::Artist)
        }
        label(
            ui,
            282.,
            288.,
            format!("{}    ·    {}", song.artist, song.album),
            17.,
            p.grey,
        );
        let r = area(282., 332., 143., 44.);
        if pill(
            ui,
            r,
            if loading {
                "      取消加载"
            } else if playing {
                "      暂停播放"
            } else if available {
                "      立即播放"
            } else {
                "      查看歌曲"
            },
            rgb(0xf65439),
            WHITE,
        ) {
            if loading || selected {
                self.app.toggle()
            } else {
                self.app.list(vec![track.clone()], 0)
            }
        }
        a.icon(
            ui,
            if loading {
                "close"
            } else if playing {
                "pause"
            } else if available {
                "play"
            } else {
                "disc"
            },
            311.,
            354.,
            17.,
            WHITE,
        );
        for (i, k) in ["heart", "more"].iter().enumerate() {
            let x = 462. + 60. * i as f32;
            ui.painter().circle_filled(
                pos2(x, 354.),
                22.,
                if p.light {
                    p.panel.gamma_multiply(0.86)
                } else {
                    Color32::from_white_alpha(27)
                },
            );
            if a.ib(
                ui,
                k,
                (x, 354.),
                22.,
                if i == 0 && self.app.s.liked.contains(&track) {
                    ACC
                } else {
                    p.ink
                },
                if i == 0 { "喜欢" } else { "歌曲菜单" },
            ) {
                if i == 0 {
                    self.app.like(&track)
                } else {
                    self.app.target = track.clone();
                    self.app.show(Panel::Menu)
                }
            }
        }
        if a.ib(ui, "chevron-left", (1213., 399.), 22., p.ink, "上一张") {
            self.app.feature = (feature + 3) % 4
        }
        label(
            ui,
            1253.,
            399.,
            format!("0{}    ━     04", feature + 1),
            14.,
            p.ink,
        );
        if a.ib(ui, "chevron-right", (1380., 399.), 22., p.ink, "下一张") {
            self.app.feature = (feature + 1) % 4
        }
        for (i, (n, t, sub)) in [
            (2, "每日推荐", "今天的歌单"),
            (6, "抖音热歌", "中文精选"),
            (4, "私人雷达", "按收藏推荐"),
            (14, "收藏回听", "喜欢的旋律"),
            (13, "心情歌单", "随此刻心情"),
            (12, "新歌速递", "发现新声音"),
        ]
        .iter()
        .enumerate()
        {
            let x = 258. + i as f32 * 194.;
            let button = hit(ui, area(x, 458., 182., 82.));
            a.disc(ui, &a.sleeves[*n], x + 31., 498., 31.);
            bold(
                ui,
                x + 77.,
                485.,
                t,
                17.,
                if button.hovered() { ACC } else { p.ink },
            );
            label(ui, x + 77., 512., sub, 13., p.faint);
            if button.clicked() {
                match i {
                    0 => self.app.go(Page::Daily),
                    1 => {
                        self.app.playlist = DOUYIN_LIST;
                        self.app.go(Page::Playlist)
                    }
                    2 => {
                        self.app.seed += 1;
                        self.app.go(Page::Daily)
                    }
                    3 => self.app.go(Page::Liked),
                    4 => {
                        self.app.scene = 1;
                        self.app.go(Page::Daily)
                    }
                    _ => {
                        self.app.discovery.local_chart = 0;
                        self.app.request(Some(1));
                        self.app.go(Page::Charts)
                    }
                }
            }
        }
        line(ui, 258., 546., 1142., p.line);
        self.discover_home();
    }
    fn radio(&mut self) {
        let ui = &*self.ui;
        let p = self.p;
        let art = self.art;
        bold(ui, 258., 106., "电台", 30., p.ink);
        label(ui, 345., 110., "央广 · 7 个直播频道", 14., p.faint);
        for (i, name) in ["全部", "音乐", "生活", "乡土"].iter().enumerate() {
            if pill(
                ui,
                area(1070. + 84. * i as f32, 88., 74., 35.),
                name,
                p.raised,
                if self.app.filter == i { ACC } else { p.grey },
            ) {
                self.app.filter = i
            }
        }
        crop(
            ui,
            &art.cinema,
            area(258., 142., 1142., 310.),
            area(0., 0.36, 1., 0.28),
            16,
        );
        use chrono::Timelike;
        let hour = chrono::Local::now().hour() as usize;
        let featured = [0usize, 2, 5, 1, 0, 6, 3, 4, 2, 1, 0, 5][hour / 2];
        let (code, name, _) = broadcast::STATIONS[featured];
        let current = format!("cnr-{code}");
        let active = self.app.s.current.as_ref() == Some(&current);
        let loading = self.app.playback.loading() == Some(&current);
        let caption = match hour {
            5..=9 => "清晨第一声",
            10..=13 => "午间留白",
            14..=17 => "午后慢调",
            18..=21 => "晚高峰之后",
            _ => "城市夜航",
        };
        font(ui, 297., 256., caption, 48., WHITE, "serif");
        label(
            ui,
            299.,
            196.,
            "声屿 FM      ──      ON AIR",
            14.,
            rgb(0xffae8c),
        );
        label(
            ui,
            298.,
            308.,
            format!("{name}  ·  中央广播电视总台"),
            16.,
            rgb(0xd4cfd1),
        );
        let stations: Vec<_> = broadcast::STATIONS
            .iter()
            .filter(|(_, _, g)| {
                self.app.filter == 0 || *g == ["", "音乐", "生活", "乡土"][self.app.filter.min(3)]
            })
            .map(|(id, _, _)| format!("cnr-{id}"))
            .collect();
        let action = if loading {
            "取消连接"
        } else if active && self.app.audio.playing() {
            "暂停收听"
        } else {
            "立即收听"
        };
        if pill(ui, area(298., 353., 130., 40.), action, ACC, WHITE) {
            if active || loading {
                self.app.toggle()
            } else {
                self.app.play(&current, 0.);
            }
        }
        let liked = self.app.s.liked.contains(&current);
        if art.ib(
            ui,
            "heart",
            (465., 374.),
            23.,
            if liked { ACC } else { WHITE },
            "收藏频道",
        ) {
            self.app.like(&current)
        }
        let preview = area(935., 174., 420., 244.);
        rect(ui, preview, 15, Color32::from_black_alpha(125));
        bold(ui, 963., 203., "分时推荐", 18., WHITE);
        label(ui, 1175., 204., "按本地时间推荐频道", 13., rgb(0xd6d3d8));
        for i in 0..3 {
            let index = (hour / 2 + i) % 12;
            let (code, name, genre) =
                broadcast::STATIONS[[0, 2, 5, 1, 0, 6, 3, 4, 2, 1, 0, 5][index]];
            let y = 256. + i as f32 * 58.;
            let row = area(950., y - 23., 385., 46.);
            let btn = hit(ui, row);
            if btn.hovered() || i == 0 {
                rect(ui, row, 10, Color32::from_white_alpha(24))
            }
            label(
                ui,
                968.,
                y,
                format!("{:02}:00", 2 * index),
                15.,
                if i == 0 { rgb(0xffaa88) } else { WHITE },
            );
            bold(ui, 1040., y, name, 16., WHITE);
            label(ui, 1198., y, genre, 14., rgb(0xd3d2d2));
            let id = format!("cnr-{code}");
            let active = self.app.s.current.as_ref() == Some(&id);
            art.icon(
                ui,
                if active && self.app.audio.playing() {
                    "pause"
                } else {
                    "play"
                },
                1304.,
                y,
                17.,
                WHITE,
            );
            if btn.clicked() {
                if active {
                    self.app.toggle()
                } else {
                    self.app.play(&id, 0.);
                }
            }
        }
        bold(ui, 258., 494., "直播频道", 22., p.ink);
        for (i, name) in ["全部频道", "我的收藏", "最近收听"].iter().enumerate() {
            let active = self.app.discovery.radio_tab == i;
            if pill(
                ui,
                area(377. + i as f32 * 111., 477., 103., 34.),
                name,
                if active { p.raised } else { p.bg },
                if active { ACC } else { p.grey },
            ) {
                self.app.discovery.radio_tab = i
            }
        }
        let stations = match self.app.discovery.radio_tab {
            1 => self
                .app
                .s
                .liked
                .iter()
                .filter(|id| stations.contains(*id))
                .cloned()
                .collect(),
            2 => self
                .app
                .s
                .recent
                .iter()
                .filter(|id| stations.contains(*id))
                .cloned()
                .collect(),
            _ => stations,
        };
        label(ui, 1136., 495., "直播内容以频道实际播出为准", 14., p.faint);
        if stations.is_empty() {
            middle(
                ui,
                area(258., 600., 1142., 105.),
                "这里还没有频道，试试全部频道",
                18.,
                p.grey,
            )
        }
        for (i, id) in stations.iter().enumerate() {
            let x = 258. + (i % 4) as f32 * 290.;
            let y = 531. + (i / 4) as f32 * 164.;
            let r = area(x, y, 272., 112.);
            let b = hit(ui, area(x, y, 272., 152.));
            if let Some(t) = self.app.track(id) {
                crop(ui, art.texture(t), r, area(0., 0.23, 1., 0.42), 12);
                bold(
                    ui,
                    x,
                    y + 135.,
                    &t.title,
                    16.,
                    if b.hovered() { ACC } else { p.ink },
                );
                label(ui, x + 226., y + 135., &t.album, 13., p.faint);
            }
            let loading = self.app.playback.loading() == Some(id);
            let active = self.app.s.current.as_ref() == Some(id);
            let flag = if loading {
                "连接中"
            } else if active && self.app.audio.playing() {
                "收听中"
            } else {
                "LIVE"
            };
            let badge = area(x + 10., y + 10., 60., 24.);
            rect(
                ui,
                badge,
                7,
                if loading {
                    rgb(0xb27f23)
                } else {
                    rgb(0xef513d)
                },
            );
            middle(ui, badge, flag, 12., WHITE);
            let heart = area(x + 225., y + 7., 40., 40.);
            ui.painter()
                .circle_filled(heart.center(), 17., Color32::from_black_alpha(145));
            art.icon(
                ui,
                "heart",
                heart.center().x,
                heart.center().y,
                18.,
                if self.app.s.liked.contains(id) {
                    ACC
                } else {
                    WHITE
                },
            );
            if b.clicked() {
                if ui.rect_contains_pointer(heart) {
                    self.app.like(id)
                } else if loading || active {
                    self.app.toggle()
                } else {
                    self.app.list(stations.clone(), i)
                }
            }
            if b.secondary_clicked() {
                self.app.target = id.clone();
                self.app.show(Panel::Menu)
            }
        }
    }
    fn list_page(&mut self) {
        let ui = &*self.ui;
        let a = self.art;
        let p = self.p;
        let app = &mut *self.app;
        let pg = app.page;
        let custom = pg == Page::Playlist && app.playlist < app.s.playlists.len();
        let mix = usize::MAX - app.playlist;
        let local = app.discovery.local_chart;
        let (title, mut ids): (String, Vec<String>) = match pg {
            Page::Charts if local > 0 => (
                ["", "本地热播榜", "红心收藏榜", "最近加入榜"][local].into(),
                app.local_chart(local),
            ),
            Page::Album => (
                app.discovery.album.clone(),
                app.s
                    .tracks
                    .iter()
                    .filter(|t| t.album == app.discovery.album)
                    .map(|t| t.id.clone())
                    .collect(),
            ),
            Page::Charts => (
                (if app.board.is_empty() {
                    "排行榜"
                } else {
                    online::CHARTS[app.chart].0
                })
                .into(),
                if app.board.is_empty() {
                    (0..16).map(key).collect()
                } else {
                    app.board.clone()
                },
            ),
            Page::Liked => ("我喜欢".into(), app.s.liked.clone()),
            Page::Recent => ("最近播放".into(), app.s.recent.clone()),
            Page::Playlist if custom => {
                let pl = &app.s.playlists[app.playlist];
                (pl.name.clone(), pl.ids.clone())
            }
            Page::Playlist if app.playlist == DOUYIN_LIST => {
                ("抖音热歌 · 中文精选".into(), online::douyin_ids())
            }
            Page::Playlist if mix < MIX.len() => (
                PICKS[mix].1.into(),
                MIX[mix].iter().copied().map(key).collect(),
            ),
            Page::Artist => (
                app.artist.clone(),
                app.s
                    .tracks
                    .iter()
                    .filter(|t| t.artist == app.artist)
                    .map(|t| t.id.clone())
                    .collect(),
            ),
            Page::Library => (
                "音乐库".into(),
                app.s
                    .tracks
                    .iter()
                    .filter(|t| {
                        !t.catalog_only
                            && match app.filter {
                                1 => t.path.is_some() && !t.missing,
                                2 => online::online(t),
                                3 => t.demo.is_some(),
                                4 => t.missing,
                                _ => !t.missing && !t.id.starts_with("cnr-"),
                            }
                    })
                    .map(|t| t.id.clone())
                    .collect(),
            ),
            _ => ("歌单".into(), vec![]),
        };
        ids.retain(|id| app.track(id).is_some());
        if pg == Page::Charts && local > 0 {
            let now = chrono::Local::now();
            let chart = app.s.local_charts.entry(local).or_default();
            let day = chrono::DateTime::from_timestamp(chart.at, 0)
                .map(|d| d.with_timezone(&chrono::Local).date_naive());
            let snapshot: Vec<_> = ids.iter().take(200).cloned().collect();
            if day != Some(now.date_naive()) || chart.ids != snapshot {
                chart.update(now.timestamp(), snapshot, 0, title.clone());
                app.changed()
            }
        }
        app.sort_list(&mut ids);
        let cover = area(258., 95., 142., 142.);
        if pg == Page::Liked {
            a.tile(ui, 1, cover);
            rect(ui, cover, 12, Color32::from_black_alpha(70));
            a.icon(ui, "heart", 329., 166., 58., WHITE);
        } else if pg == Page::Playlist && mix < MIX.len() {
            a.tile(ui, PICKS[mix].0, cover)
        } else if let Some(t) = ids.first().and_then(|id| app.track(id)) {
            photo(ui, a.texture(t), cover, 13)
        } else {
            a.tile(ui, if pg == Page::Search { 12 } else { 5 }, cover)
        }
        let sub = match pg {
            Page::Charts if local > 0 => "来自你的曲库",
            Page::Charts if app.board.is_empty() => "华语精选 · 离线目录",
            Page::Album => "专辑",
            Page::Charts => "网易云音乐 · 可播榜单",
            Page::Liked => "收藏",
            Page::Recent => "最近收听",
            Page::Artist => "歌手",
            Page::Playlist if custom => "我的歌单",
            Page::Playlist if app.playlist == DOUYIN_LIST => "抖音与 QQ 音乐热歌选辑   ·   2026.12",
            Page::Playlist => "编辑精选",
            Page::Search if app.filter == 1 => "在线目录",
            Page::Search => "曲库和目录",
            Page::Library if app.filter == 2 => "在线曲目 · 仅保存曲目信息",
            _ => "本机曲库 · 可拖入文件或文件夹",
        };
        label(
            ui,
            427.,
            108.,
            format!("{sub}     /     {} 首", ids.len()),
            14.,
            p.grey,
        );
        bold(ui, 425., 153., shorten(&title, 20), 32., p.ink);
        if pg == Page::Artist {
            let ids_set: std::collections::HashSet<_> = ids.iter().collect();
            let total = app
                .s
                .log
                .iter()
                .filter(|(_, s)| ids_set.contains(s))
                .count();
            let liked = app.s.liked.iter().filter(|s| ids_set.contains(*s)).count();
            label(
                ui,
                612.,
                215.,
                format!("播放 {total} 次     ·     收藏 {liked} 首"),
                15.,
                p.grey,
            );
        }
        let first = ids.iter().position(|id| app.playback_key(id).is_some());
        if pill(
            ui,
            area(427., 195., 129., 40.),
            if first.is_none() {
                "导入音乐"
            } else {
                "播放全部"
            },
            ACC,
            WHITE,
        ) {
            if first.is_some() {
                app.play_set(ids.clone())
            } else {
                app.pick(false)
            }
        }
        match pg {
            Page::Library => {
                if first.is_some()
                    && pill(ui, area(568., 195., 116., 40.), "添加歌曲", p.raised, p.ink)
                {
                    app.pick(false)
                }
                if pill(
                    ui,
                    area(if first.is_some() { 695. } else { 568. }, 195., 134., 40.),
                    "导入文件夹",
                    p.raised,
                    p.ink,
                ) {
                    app.pick(true)
                }
                if app.scan.is_some() {
                    label(ui, 861., 152., "正在扫描音乐…", 14., ACC)
                }
                let missing = app.s.tracks.iter().filter(|t| t.missing).count();
                if missing > 0
                    && pill(
                        ui,
                        area(1102., 114., 139., 34.),
                        &format!("暂不可用  {missing}"),
                        p.raised,
                        if app.filter == 4 { ACC } else { p.grey },
                    )
                {
                    app.filter = 4;
                    app.offset = 0
                }
                if pill(
                    ui,
                    area(1250., 114., 141., 34.),
                    if app.checks.is_some() {
                        "正在检查…"
                    } else {
                        "检查本地文件"
                    },
                    p.raised,
                    p.grey,
                ) {
                    app.verify_files()
                }
                if missing == 0 && app.filter == 4 {
                    app.filter = 1
                }
                if pill(
                    ui,
                    area(842., 195., 106., 40.),
                    if app.discovery.sort == 4 {
                        "按加入时间"
                    } else {
                        "加入时间"
                    },
                    p.raised,
                    if app.discovery.sort == 4 { ACC } else { p.grey },
                ) {
                    app.toggle_sort(4)
                }
                for (i, name) in ["全部", "本地", "在线", "试听"].iter().enumerate() {
                    if pill(
                        ui,
                        area(980. + i as f32 * 106., 195., 98., 40.),
                        name,
                        if i == app.filter { p.raised } else { p.bg },
                        if i == app.filter { ACC } else { p.grey },
                    ) {
                        app.filter = i;
                        app.offset = 0
                    }
                }
            }
            Page::Playlist if app.playlist == DOUYIN_LIST => {
                let can_add = ids
                    .iter()
                    .any(|id| app.track(id).is_some_and(|t| t.catalog_only));
                if pill(
                    ui,
                    area(570., 195., 152., 40.),
                    if can_add {
                        "全部加入音乐库"
                    } else {
                        "已加入音乐库"
                    },
                    p.raised,
                    if can_add { p.ink } else { p.faint },
                ) && can_add
                {
                    app.set_library_membership(&ids, true)
                }
                label(
                    ui,
                    755.,
                    215.,
                    "优先播放已导入的同版音频，在线可用性以平台授权为准",
                    14.,
                    p.faint,
                );
            }
            Page::Playlist if custom => {
                if pill(ui, area(570., 195., 94., 40.), "重命名", p.raised, p.ink) {
                    app.editing = title;
                    app.panel = Panel::Rename
                }
                if pill(
                    ui,
                    area(679., 195., 105., 40.),
                    "删除歌单",
                    p.raised,
                    p.grey,
                ) {
                    app.panel = Panel::Delete
                }
            }
            Page::Recent => {
                if !ids.is_empty()
                    && pill(ui, area(570., 195., 115., 40.), "清空记录", p.raised, p.ink)
                {
                    app.panel = Panel::Clear
                }
            }
            Page::Charts => {
                if pill(
                    ui,
                    area(568., 195., 145., 40.),
                    if app.request.is_some() {
                        "正在验证…"
                    } else {
                        "刷新在线榜单"
                    },
                    p.raised,
                    p.ink,
                ) {
                    app.discovery.local_chart = 0;
                    app.request_catalog(Some(app.chart), true)
                }
                if local == 0 && !app.board.is_empty() {
                    let available = ids
                        .iter()
                        .any(|id| app.track(id).is_some_and(|t| t.catalog_only));
                    if pill(
                        ui,
                        area(725., 195., 142., 40.),
                        if available {
                            "本榜加入音乐库"
                        } else {
                            "已加入音乐库"
                        },
                        p.raised,
                        if available { ACC } else { p.grey },
                    ) && available
                    {
                        app.set_library_membership(&ids, true)
                    }
                }
                for (i, name) in ["在线", "本地热播", "红心收藏", "最近加入"]
                    .iter()
                    .enumerate()
                {
                    if pill(
                        ui,
                        area(953. + i as f32 * 114., 195., 105., 40.),
                        name,
                        if i == local { p.raised } else { p.bg },
                        if i == local { ACC } else { p.grey },
                    ) {
                        app.discovery.local_chart = i;
                        app.offset = 0;
                        app.discovery.reset_query();
                        if i == 0 {
                            app.request(Some(app.chart))
                        }
                    }
                }
                if local == 0 {
                    if let Some(err) = &app.playback.catalog_error {
                        label(ui, 938., 140., shorten(err, 28), 14., ACC)
                    } else if let Some(b) = app.s.charts.get(&app.chart) {
                        let when = chrono::DateTime::from_timestamp(b.at, 0)
                            .map(|t| {
                                t.with_timezone(&chrono::Local)
                                    .format("%m/%d %H:%M")
                                    .to_string()
                            })
                            .unwrap_or_default();
                        label(
                            ui,
                            945.,
                            140.,
                            format!(
                                "{}   ·   {}   ·   已过滤 {} 首",
                                when,
                                if b.previous.is_empty() {
                                    "首次记录"
                                } else {
                                    "对比上次榜单"
                                },
                                b.skipped
                            ),
                            14.,
                            p.grey,
                        )
                    }
                    for (i, (name, _)) in online::CHARTS.iter().enumerate() {
                        let active = app.chart == i;
                        if pill(
                            ui,
                            area(257. + i as f32 * 115., 260., 108., 38.),
                            name,
                            if active { p.raised } else { p.bg },
                            if active { ACC } else { p.grey },
                        ) {
                            app.offset = 0;
                            app.discovery.reset_query();
                            app.request(Some(i))
                        }
                    }
                }
            }
            _ => {}
        }
        let online_chart = pg == Page::Charts && local == 0;
        self.song_table(
            ids,
            if online_chart { 334. } else { 283. },
            if online_chart { 7 } else { 8 },
        )
    }
    pub fn song_table(&mut self, ids: Vec<String>, y: f32, rows: usize) {
        let ui = &*self.ui;
        let app = &mut *self.app;
        let a = self.art;
        let p = self.p;
        let pg = app.page;
        let max = ids.len().saturating_sub(rows);
        if ui.rect_contains_pointer(area(247., y, 1165., 868. - y)) && app.panel == Panel::None {
            let delta = ui.input(|i| i.raw_scroll_delta.y);
            if delta != 0. {
                app.offset =
                    (app.offset as i32 - 3 * delta.signum() as i32).clamp(0, max as i32) as usize
            }
        }
        app.offset = app.offset.min(max);
        for (x, title, key) in [
            (276., "#", 0),
            (326., "歌曲", 1),
            (651., "歌手", 2),
            (872., "专辑", 6),
            (1174., "时长", 3),
        ] {
            let active = key > 0 && app.discovery.sort == key;
            let b = hit(
                ui,
                area(
                    x - 8.,
                    y - 18.,
                    if key == 3 || key == 0 { 59. } else { 118. },
                    36.,
                ),
            );
            label(
                ui,
                x,
                y,
                format!(
                    "{title}{}",
                    if active {
                        if app.discovery.descending {
                            " ↓"
                        } else {
                            " ↑"
                        }
                    } else {
                        ""
                    }
                ),
                14.,
                if active || b.hovered() { ACC } else { p.faint },
            );
            if b.clicked() {
                app.toggle_sort(key)
            }
        }
        if max > 0 {
            label(
                ui,
                1243.,
                y,
                format!("{} / {}", app.offset + 1, ids.len()),
                12.,
                p.faint,
            );
            if a.ib(ui, "chevron-left", (1343., y), 18., p.grey, "上一页") {
                app.offset = app.offset.saturating_sub(rows)
            }
            if a.ib(ui, "chevron-right", (1384., y), 18., p.grey, "下一页") {
                app.offset = (app.offset + rows).min(max)
            }
        }
        line(ui, 256., y + 23., 1145., p.line);
        if ids.is_empty() {
            middle(
                ui,
                area(280., 466., 1090., 60.),
                match pg {
                    Page::Liked => "点击歌曲旁的爱心，收藏你喜欢的音乐",
                    Page::Recent => "播放过的音乐会留在这里",
                    Page::Charts => "还没有相关记录，播放、收藏或导入音乐后再来看看",
                    Page::Search if app.request.is_some() => "正在搜索…",
                    Page::Search => "没有匹配的歌曲，换个关键词试试",
                    Page::Playlist => "在歌曲菜单中选择「添加到歌单」",
                    _ => "将音乐文件拖到这里，开始建立你的曲库",
                },
                18.,
                p.grey,
            );
        }
        for (i, id) in ids.iter().enumerate().skip(app.offset).take(rows) {
            let Some(t) = app.track(id).cloned() else {
                continue;
            };
            let cy = y + 60. + (i - app.offset) as f32 * 68.;
            let current = app.s.current.as_ref() == Some(id)
                || app
                    .playback
                    .local
                    .get(id)
                    .is_some_and(|linked| Some(linked) == app.s.current.as_ref());
            let zone = area(253., cy - 32., 1151., 64.);
            let over = ui.rect_contains_pointer(zone);
            if over && ui.input(|i| i.pointer.secondary_clicked()) {
                app.target = id.clone();
                app.panel = Panel::Menu
            }
            if current || over {
                rect(
                    ui,
                    zone,
                    9,
                    if current {
                        if app.s.light {
                            rgb(0xffe7df)
                        } else {
                            rgb(0x30211f)
                        }
                    } else {
                        p.raised
                    },
                )
            }
            if over || current {
                a.icon(
                    ui,
                    if current && app.audio.playing() {
                        "pause"
                    } else {
                        "play"
                    },
                    285.,
                    cy,
                    17.,
                    ACC,
                )
            } else {
                middle(
                    ui,
                    area(255., cy - 14., 55., 28.),
                    &format!("{:02}", i + 1),
                    14.,
                    if i < 3 && pg == Page::Charts {
                        ACC
                    } else {
                        p.faint
                    },
                )
            }
            photo(ui, a.texture(&t), area(324., cy - 23., 46., 46.), 6);
            let mut origin = app.source_label(&t).to_string();
            if pg == Page::Charts {
                let trend = if app.discovery.local_chart == 0 {
                    app.s.charts.get(&app.chart)
                } else {
                    app.s.local_charts.get(&app.discovery.local_chart)
                };
                if let Some(d) = trend.and_then(|b| b.movement(id)) {
                    origin += &format!(
                        "   ·   {}",
                        if d > 0 {
                            format!("↑ {d} 名")
                        } else if d < 0 {
                            format!("↓ {} 名", -d)
                        } else {
                            "持平".to_owned()
                        }
                    )
                }
            }
            if pg == Page::Recent || pg == Page::Charts && app.discovery.local_chart == 1 {
                let mut events = app.s.log.iter().enumerate().filter(|(_, (_, k))| k == id);
                if let Some((index, (last, _))) = events.next_back() {
                    let date = chrono::DateTime::from_timestamp(*last, 0)
                        .map(|t| {
                            t.with_timezone(&chrono::Local)
                                .format(if app.s.imported_stats.unknown_time(index) {
                                    "%m/%d"
                                } else {
                                    "%m/%d %H:%M"
                                })
                                .to_string()
                        })
                        .unwrap_or_default();
                    origin = if pg == Page::Charts {
                        format!("{} 次  ·  {origin}", 1 + events.count())
                    } else {
                        format!("{} 次   ·   {}", 1 + events.count(), date)
                    }
                }
            }
            bold(
                ui,
                386.,
                cy - 10.,
                shorten(&t.title, 15),
                15.,
                if current { ACC } else { p.ink },
            );
            label(ui, 386., cy + 13., origin, 12., p.faint);
            if hit(ui, area(254., cy - 30., 382., 60.)).clicked() {
                if current && app.s.queue == ids {
                    app.toggle()
                } else {
                    app.list(ids.clone(), i)
                }
            }
            label(ui, 651., cy, shorten(&t.artist, 13), 14., p.grey);
            if hit(ui, area(643., cy - 24., 209., 48.)).clicked() {
                app.artist = t.artist.clone();
                app.go(Page::Artist);
                return;
            }
            label(ui, 872., cy, shorten(&t.album, 17), 14., p.grey);
            if !t.album.is_empty() && hit(ui, area(867., cy - 24., 269., 48.)).clicked() {
                app.go(Page::Album);
                app.discovery.album = t.album.clone();
                return;
            }
            label(
                ui,
                1174.,
                cy,
                if t.duration > 0. {
                    timestamp(t.duration)
                } else {
                    if t.id.starts_with("cnr-") {
                        "直播".into()
                    } else {
                        "--:--".into()
                    }
                },
                14.,
                p.faint,
            );
            if a.ib(
                ui,
                "heart",
                (1304., cy),
                19.,
                if app.s.liked.contains(id) {
                    ACC
                } else {
                    p.grey
                },
                "喜欢",
            ) {
                app.like(id)
            }
            if a.ib(ui, "more", (1371., cy), 22., p.grey, "歌曲菜单") {
                app.target = id.clone();
                app.panel = Panel::Menu
            }
        }
    }
}

use crate::{art::*, broadcast, effects, model::*, online, preferences, stats};
use eframe::egui::*;

pub struct View<'a> {
    pub ui: &'a mut Ui,
    pub app: &'a mut Music,
    pub art: &'a Art,
    pub p: Palette,
}
fn key(i: usize) -> String {
    format!("editor-{i}")
}
const PICKS: [(usize, &str, &str); 12] = [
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
const MIX: [[usize; 4]; 12] = [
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
const SCENES: [[usize; 6]; 7] = [
    [0, 1, 2, 3, 4, 5],
    [2, 0, 8, 11, 10, 3],
    [8, 11, 5, 0, 2, 10],
    [5, 6, 4, 11, 1, 2],
    [3, 7, 9, 1, 6, 5],
    [6, 4, 7, 10, 0, 11],
    [9, 1, 3, 7, 8, 5],
];
impl View<'_> {
    pub fn draw(&mut self, mini: &mut bool, hide: &mut bool) {
        let p = self.p;
        match self.app.page {
            Page::Mv => {
                effects::visual(
                    self.ui,
                    self.art,
                    self.app.current(),
                    self.app.audio.spectrum(),
                    self.app.position(),
                );
                if self
                    .art
                    .ib(self.ui, "close", 1397., 38., 24., WHITE, "关闭全屏频谱")
                {
                    self.app.back()
                }
                return;
            }
            Page::Now => self.now(),
            _ => {
                self.sidebar();
                match self.app.page {
                    Page::Home => self.home(),
                    Page::Daily => self.daily(),
                    Page::Radio => self.radio(),
                    Page::Time => {
                        if let Some(ids) = stats::time_machine(
                            self.ui,
                            self.art,
                            p,
                            &self.app.s,
                            &mut self.app.day,
                        ) {
                            self.app.list(ids, 0)
                        }
                    }
                    Page::Report => {
                        if let Some(ids) =
                            stats::report(self.ui, self.art, p, &self.app.s, &mut self.app.range)
                        {
                            self.app.list(ids, 0)
                        }
                    }
                    Page::Settings => preferences::settings(self.ui, self.art, p, self.app),
                    _ => self.list_page(),
                }
                self.header(hide);
            }
        }
        self.player(mini);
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
            (Page::Library, "folder", "本地音乐", 522.),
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
                    .filter(|t| t.path.is_some())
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
                self.app.go(pg)
            }
        }
        if a.ib(ui, "plus", 182., 631., 18., p.grey, "创建歌单") {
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
        if count == 0 {
            if pill(
                ui,
                area(24., 663., 167., 37.),
                "＋  创建我的歌单",
                p.raised,
                p.grey,
            ) {
                self.app.target.clear();
                self.app.editing.clear();
                self.app.show(Panel::New)
            }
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
            if b.clicked() {
                self.app.playlist = i;
                self.app.go(Page::Playlist)
            }
        }
    }
    fn header(&mut self, hide: &mut bool) {
        let ui = &*self.ui;
        let art = self.art;
        let p = self.p;
        let col = if self.app.page == Page::Home {
            rgb(0xe4e7ee)
        } else {
            p.grey
        };
        if art.ib(ui, "chevron-left", 268., 38., 20., col, "返回") {
            self.app.back()
        }
        if art.ib(ui, "chevron-right", 307., 38., 20., col, "前进") {
            self.app.forward()
        }
        let bar = area(345., 18., 392., 40.);
        let b = hit(ui, bar);
        rect(
            ui,
            bar,
            20,
            if self.app.page == Page::Home {
                Color32::from_white_alpha(22)
            } else {
                p.raised
            },
        );
        art.icon(ui, "search", 372., 38., 19., col);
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
        label(ui, 676., 38., "Ctrl K", 12., col);
        if b.clicked() {
            self.app.open_search()
        }
        let grip = ui.interact(
            area(750., 3., 300., 64.),
            Id::new("grip"),
            Sense::click_and_drag(),
        );
        if grip.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag)
        }
        let maximize = || {
            let m = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!m))
        };
        if grip.double_clicked() {
            maximize()
        }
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
            1193.,
            38.,
            18.,
            if self.app.s.private { ACC } else { col },
            "私密收听",
        ) {
            self.app.s.private = !self.app.s.private;
            self.app.changed()
        }
        if art.ib(
            ui,
            if self.app.s.light { "moon" } else { "sun" },
            1233.,
            38.,
            20.,
            col,
            "切换亮暗主题",
        ) {
            self.app.s.light = !self.app.s.light;
            self.app.changed()
        }
        if art.ib(ui, "chevron-down", 1276., 38., 18., col, "隐藏到托盘") {
            *hide = true
        }
        if art.ib(ui, "minimize", 1316., 38., 17., col, "最小化") {
            ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true))
        }
        if art.ib(ui, "maximize", 1356., 38., 17., col, "最大化或还原") {
            maximize()
        }
        if art.ib(ui, "close", 1396., 38., 19., col, "退出") {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close)
        }
    }
    fn player(&mut self, mini: &mut bool) {
        let ui = &*self.ui;
        let p = self.p;
        let art = self.art;
        rect(ui, area(0., 872., 1440., 88.), 0, p.panel);
        line(ui, 0., 872., 1440., p.line);
        let t = self.app.current().clone();
        art.record(ui, art.texture(&t), 59., 916., 30., self.app.position());
        bold(ui, 104., 903., shorten(&t.title, 11), 16., p.ink);
        label(ui, 104., 929., shorten(&t.artist, 14), 13., p.faint);
        if hit(ui, area(20., 878., 265., 76.)).clicked() {
            if self.app.page == Page::Now {
                self.app.back()
            } else {
                self.app.go(Page::Now)
            }
        }
        if art.ib(
            ui,
            "heart",
            301.,
            916.,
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
        if art.ib(ui, "more", 342., 916., 22., p.grey, "歌曲菜单") {
            self.app.target = t.id.clone();
            self.app.show(Panel::Menu)
        }
        let mode = self.app.s.mode;
        let modes = ["顺序播放", "列表循环", "单曲循环", "随机播放"];
        if art.ib(
            ui,
            ["arrow", "repeat", "repeat-one", "shuffle"][mode],
            605.,
            906.,
            20.,
            p.grey,
            modes[mode],
        ) {
            self.app.s.mode = (mode + 1) % 4;
            self.app.notify(modes[self.app.s.mode]);
            self.app.reset_queue()
        }
        self.transport(720., 906.);
        let ui = &*self.ui;
        if art.ib(ui, "equalizer", 835., 906., 19., p.grey, "全屏频谱") {
            self.app.go(Page::Mv)
        }
        if t.id.starts_with("cnr-") {
            middle(
                ui,
                area(520., 931., 400., 17.),
                "LIVE   ·   正在收听电台",
                12.,
                ACC,
            )
        } else {
            let pos = self.app.position();
            let d = t.duration.max(1.);
            label(ui, 465., 939., timestamp(pos), 12., p.faint);
            label(ui, 940., 939., timestamp(d), 12., p.faint);
            if let Some(v) = slider(ui, 510., 939., 412., pos / d, p.line, ACC) {
                self.app.seek(v * d)
            }
        }
        if art.ib(
            ui,
            if self.app.muted {
                "volume-mute"
            } else {
                "volume"
            },
            1111.,
            916.,
            20.,
            p.grey,
            "静音",
        ) {
            self.app.mute()
        }
        if let Some(v) = slider(
            ui,
            1133.,
            916.,
            85.,
            if self.app.muted {
                0.
            } else {
                self.app.s.volume
            },
            p.line,
            p.grey,
        ) {
            self.app.volume(v)
        }
        if ui.rect_contains_pointer(area(1090., 887., 145., 58.)) {
            let d = ui.input(|i| i.raw_scroll_delta.y);
            if d != 0. {
                self.app.volume(self.app.s.volume + d.signum() * 0.05)
            }
        }
        if art.ib(ui, "sliders", 1255., 916., 20., p.grey, "均衡器") {
            self.app.show(Panel::Eq)
        }
        let word = area(1283., 899., 35., 34.);
        middle(ui, word, "词", 17., p.grey);
        if hit(ui, word).clicked() {
            self.app.show(Panel::Lyrics)
        }
        if art.ib(ui, "mini", 1347., 916., 19., p.grey, "迷你播放窗") {
            *mini = true
        }
        if art.ib(ui, "queue", 1391., 916., 24., p.grey, "播放队列") {
            self.app.show(Panel::Queue)
        }
        let badge = area(1398., 896., 25., 16.);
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
            .ib(ui, "previous", x - 62., y, 23., self.p.ink, "上一首")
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
            if self.app.audio.playing() {
                "pause"
            } else {
                "play"
            },
            x,
            y,
            22.,
            WHITE,
        );
        if b.clicked() {
            self.app.toggle()
        }
        if self
            .art
            .ib(ui, "next", x + 62., y, 23., self.p.ink, "下一首")
        {
            self.app.advance(1, false)
        }
    }
    pub fn mini(&mut self, show: &mut bool) {
        let ui = &*self.ui;
        let t = self.app.current().clone();
        let grip = ui.interact(area(0., 0., 479., 42.), Id::new("mini_drag"), Sense::drag());
        if grip.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag)
        }
        self.art
            .record(ui, self.art.texture(&t), 69., 75., 54., self.app.position());
        bold(ui, 148., 47., shorten(&t.title, 10), 20., self.p.ink);
        label(ui, 148., 80., shorten(&t.artist, 14), 14., self.p.grey);
        if self
            .art
            .ib(ui, "restore", 510., 26., 21., self.p.ink, "返回主窗口")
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
            crop(ui, &a.mercury, hero, area(0., 0.035, 1., 0.945), 0)
        } else {
            crop(
                ui,
                &a.cinema,
                hero,
                area(0., (feature - 1) as f32 / 3. + 0.01, 1., 0.311),
                0,
            );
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
        a.icon(ui, "wave", 292., 138., 17., rgb(0xff9772));
        bold(
            ui,
            312.,
            138.,
            "声屿精选    ───    VOL. 06",
            13.,
            rgb(0xff9875),
        );
        font(ui, 276., 212., name, 78., rgb(0xfffbef), "serif");
        font(
            ui,
            [570., 611., 500., 611.][feature],
            230.,
            subtitle,
            61.,
            rgb(0xff845e),
            "script",
        );
        let track = key(idx);
        let available = self.app.resolve(&track).is_some();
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
            rgb(0xe1e2e5),
        );
        let r = area(282., 332., 143., 44.);
        if pill(
            ui,
            r,
            if available {
                "      立即播放"
            } else {
                "      查看歌曲"
            },
            rgb(0xf65439),
            WHITE,
        ) {
            self.app.list(vec![track.clone()], 0)
        }
        a.icon(
            ui,
            if available { "play" } else { "disc" },
            311.,
            354.,
            17.,
            WHITE,
        );
        for (i, k) in ["heart", "more"].iter().enumerate() {
            let x = 462. + 60. * i as f32;
            ui.painter()
                .circle_filled(pos2(x, 354.), 22., Color32::from_white_alpha(27));
            if a.ib(
                ui,
                k,
                x,
                354.,
                22.,
                if i == 0 && self.app.s.liked.contains(&track) {
                    ACC
                } else {
                    WHITE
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
        if a.ib(ui, "chevron-left", 1213., 399., 22., WHITE, "上一张") {
            self.app.feature = (feature + 3) % 4
        }
        label(
            ui,
            1253.,
            399.,
            format!("0{}    ━     04", feature + 1),
            14.,
            WHITE,
        );
        if a.ib(ui, "chevron-right", 1380., 399., 22., WHITE, "下一张") {
            self.app.feature = (feature + 1) % 4
        }
        for (i, (n, t, sub)) in [
            (2, "每日推荐", "今天的歌单"),
            (4, "私人雷达", "按收藏推荐"),
            (14, "收藏回听", "喜欢的旋律"),
            (13, "心情歌单", "随此刻心情"),
            (12, "新歌速递", "发现新声音"),
        ]
        .iter()
        .enumerate()
        {
            let x = 258. + i as f32 * 236.;
            let button = hit(ui, area(x, 458., 199., 82.));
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
                        self.app.seed += 1;
                        self.app.go(Page::Daily)
                    }
                    2 => self.app.go(Page::Liked),
                    3 => {
                        self.app.scene = 1;
                        self.app.go(Page::Daily)
                    }
                    _ => {
                        self.app.chart = 1;
                        self.app.board.clear();
                        self.app.go(Page::Charts)
                    }
                }
            }
        }
        line(ui, 258., 546., 1142., p.line);
        bold(ui, 258., 587., "热门歌单", 23., p.ink);
        self.scenes(377., 587.);
        self.shelf(618.);
    }
    fn scenes(&mut self, x: f32, y: f32) {
        let p = self.p;
        for (i, tag) in ["全部", "放松", "治愈", "专注", "通勤", "夜晚", "运动"]
            .iter()
            .enumerate()
        {
            let (c, b) = if i == self.app.scene {
                (ACC, Color32::from_rgba_unmultiplied(255, 103, 78, 30))
            } else {
                (p.faint, Color32::TRANSPARENT)
            };
            if pill(
                self.ui,
                area(x + i as f32 * 62., y - 16., 56., 32.),
                tag,
                b,
                c,
            ) {
                self.app.scene = i;
                self.app.offset = 0
            }
        }
    }
    fn shelf(&mut self, y: f32) {
        let p = self.p;
        let ui = &*self.ui;
        for i in 0..6 {
            let j = SCENES[self.app.scene][(i + self.app.seed as usize) % 6];
            let (n, t, s) = PICKS[j];
            let x = 258. + i as f32 * 193.6;
            let b = hit(ui, area(x, y, 174., 232.));
            self.art.tile(ui, n, area(x, y, 174., 174.));
            bold(
                ui,
                x,
                y + 196.,
                t,
                16.,
                if b.hovered() { ACC } else { p.ink },
            );
            label(ui, x, y + 221., s, 13., p.faint);
            if b.hovered() {
                ui.painter()
                    .circle_filled(pos2(x + 146., y + 146.), 18., WHITE);
                self.art
                    .icon(ui, "chevron-right", x + 146., y + 146., 20., rgb(0x191919))
            }
            if b.clicked() {
                self.app.playlist = usize::MAX - j;
                self.app.go(Page::Playlist)
            }
        }
    }
    fn daily(&mut self) {
        let p = self.p;
        let a = self.art;
        let ui = &*self.ui;
        bold(ui, 258., 105., "推荐", 30., p.ink);
        if pill(ui, area(1282., 85., 116., 37.), "换一批", p.raised, p.grey) {
            self.app.seed += 1
        }
        crop(
            ui,
            &a.cinema,
            area(258., 138., 1142., 244.),
            area(0., 0.025, 1., 0.224),
            16,
        );
        label(
            ui,
            297.,
            186.,
            format!(
                "每日推荐      ──      {}",
                chrono::Local::now().format("%m / %d")
            ),
            14.,
            rgb(0xffb692),
        );
        font(ui, 296., 241., "日落时，听见你", 40., WHITE, "serif");
        let ids = self.app.daily();
        label(
            ui,
            297.,
            285.,
            format!("从你的可播放曲库中选出 {} 首", ids.len()),
            14.,
            WHITE,
        );
        if pill(ui, area(296., 315., 126., 38.), "播放全部", ACC, WHITE) {
            self.app.list(ids.clone(), 0)
        }
        bold(ui, 258., 415., "为你精选", 22., p.ink);
        bold(ui, 258., 716., "今日歌曲", 21., p.ink);
        for (i, id) in ids.iter().take(6).enumerate() {
            let x = 258. + (i % 3) as f32 * 388.;
            let y = 748. + (i / 3) as f32 * 57.;
            if let Some(t) = self.app.track(id) {
                photo(ui, a.texture(t), area(x, y, 44., 44.), 7);
                bold(ui, x + 57., y + 10., shorten(&t.title, 14), 15., p.ink);
                label(ui, x + 57., y + 33., shorten(&t.artist, 16), 13., p.faint);
                label(ui, x + 291., y + 22., timestamp(t.duration), 13., p.faint)
            }
            if hit(ui, area(x, y, 354., 44.)).clicked() {
                self.app.list(ids.clone(), i)
            }
        }
        self.scenes(970., 415.);
        self.shelf(447.);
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
        font(ui, 297., 256., "城市夜航", 48., WHITE, "serif");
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
            "音乐之声  ·  中央广播电视总台",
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
        if pill(ui, area(298., 353., 130., 40.), "立即收听", ACC, WHITE) {
            self.app.list(vec!["cnr-zgzs".into()], 0)
        }
        bold(ui, 258., 494., "直播频道", 22., p.ink);
        label(ui, 1164., 495., "使用 FFmpeg 解码公开直播流", 13., p.faint);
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
            rect(ui, area(x + 11., y + 11., 48., 22.), 6, rgb(0xef513d));
            middle(ui, area(x + 11., y + 11., 48., 22.), "LIVE", 12., WHITE);
            if b.clicked() {
                self.app.list(stations.clone(), i)
            }
        }
    }
    fn now(&mut self) {
        let ui = &*self.ui;
        let a = self.art;
        let t = self.app.current().clone();
        crop(
            ui,
            &a.mercury,
            area(0., 0., 1440., 872.),
            area(0.185, 0., 0.66, 1.),
            0,
        );
        rect(
            ui,
            area(0., 0., 1440., 872.),
            0,
            Color32::from_rgba_unmultiplied(4, 17, 23, 195),
        );
        if a.ib(ui, "chevron-down", 59., 45., 24., WHITE, "收起") {
            self.app.back()
        }
        label(ui, 86., 45., "收起", 15., WHITE);
        label(ui, 674., 45., "正在播放", 15., WHITE);
        a.record(ui, a.texture(&t), 541., 442., 213., self.app.position());
        photo(ui, a.texture(&t), area(160., 221., 442., 442.), 6);
        let c = rgb(0xb8c7c9);
        label(ui, 846., 205., shorten(&t.album, 24), 17., rgb(0xf3dab5));
        font(
            ui,
            842.,
            278.,
            &shorten(&t.title, 10),
            if t.title.chars().count() > 6 {
                38.
            } else {
                59.
            },
            WHITE,
            "serif",
        );
        label(ui, 848., 348., shorten(&t.artist, 20), 20., c);
        if hit(ui, area(844., 326., 379., 46.)).clicked() {
            self.app.artist = t.artist.clone();
            self.app.go(Page::Artist)
        }
        for (i, k) in ["heart", "lyrics", "equalizer", "more"].iter().enumerate() {
            if a.ib(
                ui,
                k,
                857. + 57. * i as f32,
                403.,
                22.,
                if i == 0 && self.app.s.liked.contains(&t.id) {
                    ACC
                } else {
                    c
                },
                ["喜欢", "歌词", "频谱 MV", "更多"][i],
            ) {
                match i {
                    0 => self.app.like(&t.id),
                    1 => self.app.show(Panel::Lyrics),
                    2 => self.app.go(Page::Mv),
                    _ => {
                        self.app.target = t.id.clone();
                        self.app.show(Panel::Menu)
                    }
                }
            }
        }
        line(ui, 844., 441., 422., rgb(0x36474b));
        bold(ui, 845., 477., "接下来播放", 17., WHITE);
        if pill(
            ui,
            area(1147., 461., 114., 32.),
            "查看队列",
            Color32::from_white_alpha(15),
            WHITE,
        ) {
            self.app.show(Panel::Queue)
        }
        let q = self.app.s.queue.clone();
        let start = q.iter().position(|id| id == &t.id).map_or(0, |i| i + 1);
        for (i, id) in q.iter().skip(start).take(3).enumerate() {
            let y = 508. + i as f32 * 64.;
            if let Some(song) = self.app.track(id) {
                photo(ui, a.texture(song), area(845., y, 45., 45.), 6);
                bold(ui, 907., y + 11., shorten(&song.title, 15), 15., WHITE);
                label(ui, 907., y + 35., shorten(&song.artist, 18), 13., c);
                label(ui, 1200., y + 24., timestamp(song.duration), 14., c);
            }
            if hit(ui, area(845., y, 415., 45.)).clicked() {
                self.app.list(q.clone(), start + i)
            }
        }
        if start >= q.len() {
            label(ui, 845., 543., "没有更多歌曲", 15., c);
        }
        for (i, f) in self.app.audio.spectrum().iter().enumerate() {
            let h = f.clamp(0., 1.) * 55. + 2.;
            rect(
                ui,
                area(172. + i as f32 * 13.5, 734. - h, 5., h),
                2,
                rgb(0xe6c497),
            )
        }
    }
}

impl View<'_> {
    fn list_page(&mut self) {
        let ui = &*self.ui;
        let a = self.art;
        let p = self.p;
        let app = &mut *self.app;
        let pg = app.page;
        let custom = pg == Page::Playlist && app.playlist < app.s.playlists.len();
        let mix = usize::MAX - app.playlist;
        let q = app.query.to_lowercase();
        let (title, mut ids): (String, Vec<String>) = match pg {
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
            Page::Search => {
                let items = if app.filter == 1 {
                    app.web.clone()
                } else {
                    app.s
                        .tracks
                        .iter()
                        .filter(|t| {
                            [&t.title, &t.album, &t.artist]
                                .iter()
                                .any(|s| s.to_lowercase().contains(&q))
                        })
                        .map(|t| t.id.clone())
                        .collect()
                };
                (
                    if q.is_empty() {
                        "搜索音乐".into()
                    } else {
                        format!("“{}” 的搜索结果", shorten(&app.query, 10))
                    },
                    items,
                )
            }
            Page::Library => (
                "本地音乐".into(),
                app.playables()
                    .into_iter()
                    .filter(|id| match app.filter {
                        1 => app.track(id).is_some_and(|t| t.path.is_some()),
                        2 => app.track(id).is_some_and(|t| t.demo.is_some()),
                        _ => true,
                    })
                    .collect(),
            ),
            _ => ("歌单".into(), vec![]),
        };
        ids.retain(|id| app.track(id).is_some());
        if pg == Page::Search && app.filter == 0 {
            let mut seen: std::collections::HashSet<_> = ids.iter().cloned().collect();
            for pl in &app.s.playlists {
                if !q.is_empty() && pl.name.to_lowercase().contains(&q) {
                    for id in &pl.ids {
                        if seen.insert(id.clone()) && app.track(id).is_some() {
                            ids.push(id.clone())
                        }
                    }
                }
            }
        }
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
            Page::Charts if app.board.is_empty() => "华语精选 · 离线目录",
            Page::Charts => "网易云音乐 · 榜单目录",
            Page::Liked => "收藏",
            Page::Recent => "最近收听",
            Page::Artist => "歌手",
            Page::Playlist if custom => "我的歌单",
            Page::Playlist => "编辑精选",
            Page::Search if app.filter == 1 => "在线目录",
            Page::Search => "曲库和目录",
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
        let first = ids.iter().position(|id| app.resolve(id).is_some());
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
            if let Some(i) = first {
                app.list(ids.clone(), i)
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
                for (i, name) in ["全部", "导入的音乐", "内置试听"].iter().enumerate() {
                    if pill(
                        ui,
                        area(1002. + i as f32 * 131., 195., 119., 40.),
                        name,
                        if i == app.filter { p.raised } else { p.bg },
                        if i == app.filter { ACC } else { p.grey },
                    ) {
                        app.filter = i;
                        app.offset = 0
                    }
                }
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
            Page::Search => {
                if pill(ui, area(572., 195., 113., 40.), "重新搜索", p.raised, p.ink) {
                    app.open_search()
                }
                if pill(
                    ui,
                    area(1057., 195., 141., 40.),
                    "本机与精选",
                    p.raised,
                    if app.filter == 0 { ACC } else { p.grey },
                ) {
                    app.filter = 0;
                    app.offset = 0
                }
                if pill(
                    ui,
                    area(1212., 195., 185., 40.),
                    if app.request.is_some() {
                        "正在查询…"
                    } else {
                        "搜索网易云目录"
                    },
                    p.raised,
                    if app.filter == 1 { ACC } else { p.grey },
                ) {
                    if q.is_empty() {
                        app.open_search()
                    } else {
                        app.filter = 1;
                        app.request(None)
                    }
                }
            }
            Page::Charts => {
                if pill(
                    ui,
                    area(572., 195., 155., 40.),
                    if app.request.is_some() {
                        "正在获取…"
                    } else {
                        "获取在线榜单"
                    },
                    p.raised,
                    p.ink,
                ) {
                    app.request(Some(app.chart))
                }
                for (i, (name, _)) in online::CHARTS.iter().enumerate() {
                    let active = app.chart == i;
                    if pill(
                        ui,
                        area(257. + i as f32 * 115., 260., 108., 38.),
                        name,
                        if active { p.raised } else { p.bg },
                        if active { ACC } else { p.grey },
                    ) && app.request.is_none()
                    {
                        app.chart = i;
                        app.board.clear();
                        app.offset = 0;
                        app.request(Some(i))
                    }
                }
            }
            _ => {}
        }
        let y = if pg == Page::Charts { 334. } else { 283. };
        let rows = if pg == Page::Charts { 7 } else { 8 };
        let max = ids.len().saturating_sub(rows);
        if ui.rect_contains_pointer(area(247., y, 1165., 868. - y)) && app.panel == Panel::None {
            let delta = ui.input(|i| i.raw_scroll_delta.y);
            if delta != 0. {
                app.offset =
                    (app.offset as i32 - 3 * delta.signum() as i32).clamp(0, max as i32) as usize
            }
        }
        app.offset = app.offset.min(max);
        for (x, title) in [
            (276., "#"),
            (326., "歌曲"),
            (651., "歌手"),
            (872., "专辑"),
            (1174., "时长"),
        ] {
            label(ui, x, y, title, 14., p.faint)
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
            if a.ib(ui, "chevron-left", 1343., y, 18., p.grey, "上一页") {
                app.offset = app.offset.saturating_sub(rows)
            }
            if a.ib(ui, "chevron-right", 1384., y, 18., p.grey, "下一页") {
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
            let current = app.s.current.as_ref() == Some(id);
            let zone = area(253., cy - 32., 1151., 64.);
            let over = ui.rect_contains_pointer(zone);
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
            let origin = if t.demo.is_some() {
                "内置试听"
            } else if t.id.starts_with("cnr-") {
                "电台直播"
            } else if app.resolve(id).is_none() {
                "曲目信息"
            } else {
                "本地音源"
            };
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
                app.query = t.album.clone();
                app.search();
                return;
            }
            label(
                ui,
                1174.,
                cy,
                if t.duration > 0. {
                    timestamp(t.duration)
                } else {
                    "直播".into()
                },
                14.,
                p.faint,
            );
            if a.ib(
                ui,
                "heart",
                1304.,
                cy,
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
            if a.ib(ui, "more", 1371., cy, 22., p.grey, "歌曲菜单") {
                app.target = id.clone();
                app.panel = Panel::Menu
            }
        }
    }
}

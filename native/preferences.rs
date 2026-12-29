use crate::{
    art::{self, area, bold, label, line, rect, rgb, Art, Palette, ACC},
    model::{Music, Panel},
};
use eframe::egui::*;
use std::time::{Duration, Instant};

fn card(ui: &Ui, art: &Art, p: Palette, x: f32, y: f32, title: &str, icon: &str) {
    let r = area(x, y, 370.0, 317.0);
    rect(ui, r, 14, p.panel);
    ui.painter()
        .rect_stroke(r, 14, Stroke::new(1.0f32, p.line), StrokeKind::Inside);
    art.icon(ui, icon, x + 30.0, y + 29.0, 19.0, ACC);
    bold(ui, x + 49.0, y + 29.0, title, 17.0, p.ink);
}

fn toggle(ui: &Ui, p: Palette, x: f32, y: f32, value: &mut bool, tip: &str) -> bool {
    let r = area(x, y, 35.0, 21.0);
    let response = art::hit(ui, r).on_hover_text(tip);
    let changed = response.clicked();
    if changed {
        *value = !*value;
    }
    rect(ui, r, 11, if *value { ACC } else { p.raised });
    ui.painter().circle_filled(
        pos2(x + if *value { 24.5 } else { 10.5 }, y + 10.5),
        7.5,
        Color32::WHITE,
    );
    changed
}

fn choice(ui: &Ui, p: Palette, r: Rect, title: &str, selected: bool) -> bool {
    let response = art::hit(ui, r);
    rect(
        ui,
        r,
        6,
        if selected {
            ACC.gamma_multiply(0.15)
        } else {
            p.raised
        },
    );
    ui.painter().rect_stroke(
        r,
        6,
        Stroke::new(
            1.0f32,
            if selected {
                ACC.gamma_multiply(0.65)
            } else {
                p.line
            },
        ),
        StrokeKind::Inside,
    );
    if response.hovered() {
        rect(ui, r, 6, Color32::from_white_alpha(8));
    }
    art::middle(ui, r, title, 12.0, if selected { ACC } else { p.grey });
    response.clicked()
}

fn preview(ui: &Ui, art: &Art, p: Palette, x: f32, y: f32, light: bool, selected: bool) -> bool {
    let r = area(x, y, 146.0, 141.0);
    let bg = if light { rgb(0xfffefa) } else { rgb(0x14171d) };
    rect(ui, r, 8, bg);
    ui.painter().rect_stroke(
        r,
        8,
        Stroke::new(
            if selected { 1.7f32 } else { 1.0f32 },
            if selected { ACC } else { p.line },
        ),
        StrokeKind::Inside,
    );
    rect(
        ui,
        area(x + 1.0, y + 1.0, 31.0, 139.0),
        7,
        if light { rgb(0xf0eee8) } else { rgb(0x20242b) },
    );
    ui.painter()
        .circle_filled(pos2(x + 16.0, y + 14.0), 5.0, ACC);
    for row in 0..4 {
        rect(
            ui,
            area(x + 7.0, y + 34.0 + row as f32 * 13.0, 18.0, 3.0),
            1,
            if row == 0 {
                ACC
            } else {
                if light {
                    rgb(0xc8c4ba)
                } else {
                    rgb(0x4d5663)
                }
            },
        );
    }
    rect(
        ui,
        area(x + 43.0, y + 14.0, 58.0, 4.0),
        2,
        if light { rgb(0xc9c6be) } else { rgb(0x59606c) },
    );
    if light {
        rect(ui, area(x + 43.0, y + 31.0, 89.0, 43.0), 5, rgb(0xe7d9c1));
    } else {
        art::crop(
            ui,
            &art.mercury,
            area(x + 43.0, y + 31.0, 89.0, 43.0),
            area(0.15, 0.06, 0.85, 0.87),
            5,
        );
    }
    for i in 0..3 {
        art.tile(
            ui,
            [2, 0, 5][i],
            area(x + 43.0 + i as f32 * 31.0, y + 84.0, 27.0, 27.0),
        );
    }
    rect(
        ui,
        area(x + 43.0, y + 121.0, 89.0, 3.0),
        1,
        if light { rgb(0xe0ddd6) } else { rgb(0x343c48) },
    );
    art::hit(ui, area(x, y, 146.0, 178.0)).clicked()
}

pub fn settings(ui: &mut Ui, art: &Art, p: Palette, app: &mut Music) {
    let mut changed = false;
    bold(ui, 258.0, 111.0, "设置", 30.0, p.ink);
    label(ui, 1281.0, 111.0, "设置自动保存", 12.0, p.faint);
    card(ui, art, p, 258.0, 150.0, "播放", "play");
    card(ui, art, p, 644.0, 150.0, "界面主题", "sun");
    card(ui, art, p, 1030.0, 150.0, "均衡器与音效", "equalizer");
    card(ui, art, p, 258.0, 485.0, "歌词与桌面词", "lyrics");
    card(ui, art, p, 644.0, 485.0, "睡眠定时", "moon");
    card(ui, art, p, 1030.0, 485.0, "快捷键", "keyboard");

    label(ui, 282.0, 212.0, "播放模式", 13.0, p.grey);
    for (i, title) in ["顺序播放", "列表循环", "单曲循环", "随机播放"]
        .iter()
        .enumerate()
    {
        if choice(
            ui,
            p,
            area(282.0 + i as f32 * 80.0, 230.0, 74.0, 31.0),
            title,
            app.s.mode == i,
        ) {
            app.s.mode = i;
            app.reset_queue();
        }
    }
    label(ui, 282.0, 283.0, "音量", 13.0, p.grey);
    label(
        ui,
        526.0,
        283.0,
        format!("{}%", (app.s.volume * 100.0).round() as usize),
        12.0,
        p.faint,
    );
    if art.ib(
        ui,
        if app.s.muted { "volume-mute" } else { "volume" },
        (589.0, 283.0),
        18.0,
        if app.s.muted { ACC } else { p.faint },
        "切换静音",
    ) {
        app.mute();
    }
    let mut volume = app.s.volume;
    ui.spacing_mut().slider_width = 317.;
    ui.visuals_mut().slider_trailing_fill = true;
    ui.visuals_mut().selection.bg_fill = ACC;
    if ui
        .put(
            area(282.0, 301.0, 322.0, 23.0),
            Slider::new(&mut volume, 0.0..=1.0).show_value(false),
        )
        .changed()
    {
        app.volume(volume);
    }
    label(ui, 282.0, 349.0, "私密收听", 14.0, p.ink);
    label(
        ui,
        282.0,
        373.0,
        "开启后不记录最近播放与听歌统计",
        12.0,
        p.faint,
    );
    let mut private = app.s.private;
    if toggle(
        ui,
        p,
        569.0,
        339.0,
        &mut private,
        "暂停听歌记录、搜索历史和歌词自动匹配",
    ) {
        app.set_private(private);
    }
    label(ui, 282.0, 402.0, "交叉淡变", 13.0, p.grey);
    label(
        ui,
        556.0,
        402.0,
        format!("{:.0} 秒", app.s.fade),
        12.0,
        p.faint,
    );
    if ui
        .put(
            area(282.0, 418.0, 322.0, 23.0),
            Slider::new(&mut app.s.fade, 0.0..=12.0)
                .step_by(1.0)
                .show_value(false),
        )
        .changed()
    {
        changed = true;
    }
    label(
        ui,
        282.0,
        451.0,
        "0 秒关闭 · 支持本地及可预载在线歌曲",
        11.0,
        p.faint,
    );

    label(ui, 668.0, 212.0, "外观", 13.0, p.grey);
    let light = app.s.light;
    if preview(ui, art, p, 668.0, 232.0, true, light) {
        app.s.light = true;
        changed = true;
    }
    if preview(ui, art, p, 830.0, 232.0, false, !light) {
        app.s.light = false;
        changed = true;
    }
    art.icon(
        ui,
        "sun",
        701.0,
        394.0,
        15.0,
        if light { ACC } else { p.faint },
    );
    label(
        ui,
        716.0,
        394.0,
        "浅色",
        13.0,
        if light { ACC } else { p.grey },
    );
    art.icon(
        ui,
        "moon",
        863.0,
        394.0,
        15.0,
        if !light { ACC } else { p.faint },
    );
    label(
        ui,
        878.0,
        394.0,
        "深色",
        13.0,
        if !light { ACC } else { p.grey },
    );
    label(
        ui,
        668.0,
        438.0,
        "选择后立即应用，并保存在本机",
        12.0,
        p.faint,
    );

    if art::pill(
        ui,
        area(1306.0, 166.0, 70.0, 28.0),
        "重置",
        p.raised,
        p.faint,
    ) {
        app.s.eq = [0.0; 5];
        app.s.eq_enabled = true;
        app.s.effect = 0;
        app.audio.set_effect(0);
        app.audio.set_eq(app.s.eq);
        changed = true;
    }
    label(ui, 1054.0, 211.0, "五段频率增益", 12.0, p.faint);
    if toggle(
        ui,
        p,
        1145.,
        201.,
        &mut app.s.eq_enabled,
        "保留曲线，切换均衡器",
    ) {
        app.audio
            .set_eq(if app.s.eq_enabled { app.s.eq } else { [0.; 5] });
        changed = true;
    }
    if art::pill(
        ui,
        area(1202., 197., 174., 29.),
        &format!("音效  ·  {}  ›", crate::audio::EFFECTS[app.s.effect]),
        p.raised,
        p.ink,
    ) {
        app.show(Panel::Eq)
    }
    ui.spacing_mut().slider_width = 123.;
    let mut eq_changed = false;
    for (i, name) in ["60Hz", "250Hz", "1kHz", "4kHz", "12kHz"]
        .iter()
        .enumerate()
    {
        let x = 1070.0 + i as f32 * 62.0;
        let r = area(x, 232.0, 30.0, 124.0);
        if ui
            .put(
                r,
                Slider::new(&mut app.s.eq[i], -12.0..=12.0)
                    .step_by(0.5)
                    .vertical()
                    .show_value(false),
            )
            .changed()
        {
            eq_changed = true;
        }
        ui.painter().text(
            pos2(x + 15.0, 378.0),
            Align2::CENTER_CENTER,
            name,
            FontId::proportional(11.0),
            p.faint,
        );
        ui.painter().text(
            pos2(x + 15.0, 399.0),
            Align2::CENTER_CENTER,
            format!("{:+.1}", app.s.eq[i]),
            FontId::proportional(11.0),
            p.grey,
        );
    }
    let presets = crate::audio::EQ_PRESETS;
    for (i, (name, gains)) in presets.iter().enumerate() {
        let selected = app
            .s
            .eq
            .iter()
            .zip(gains)
            .all(|(a, b)| (*a - *b).abs() < 0.1);
        if choice(
            ui,
            p,
            area(1054.0 + i as f32 * 65.0, 423.0, 59.0, 29.0),
            name,
            selected,
        ) {
            app.s.eq = *gains;
            eq_changed = true;
        }
    }
    if eq_changed {
        app.s.eq_enabled = true;
        app.audio.set_eq(app.s.eq);
        changed = true;
    }

    label(ui, 282.0, 546.0, "桌面歌词", 14.0, p.ink);
    if toggle(
        ui,
        p,
        569.0,
        536.0,
        &mut app.floating,
        "显示独立的桌面歌词窗口",
    ) {
        ui.ctx().request_repaint();
    }
    label(ui, 282., 579., "自动匹配歌词", 14., p.ink);
    let mut automatic = app.s.auto_lyrics;
    if toggle(
        ui,
        p,
        569.,
        568.,
        &mut automatic,
        "缺少本地歌词时使用歌曲信息匹配，私密模式下暂停",
    ) {
        app.set_auto_lyrics(automatic)
    }
    label(
        ui,
        282.0,
        609.0,
        if app.s.private {
            "私密模式已暂停匹配"
        } else {
            "歌词颜色"
        },
        12.0,
        p.grey,
    );
    let colors = [
        [255, 255, 255],
        [255, 103, 78],
        [238, 198, 111],
        [113, 203, 187],
        [119, 175, 225],
        [187, 162, 223],
        [244, 144, 184],
        [144, 218, 133],
    ];
    for (i, color) in colors.iter().enumerate() {
        let center = pos2(294.0 + i as f32 * 38.0, 636.0);
        let selected = app.s.lyric_color == *color;
        ui.painter().circle_filled(
            center,
            10.0,
            Color32::from_rgb(color[0], color[1], color[2]),
        );
        if selected {
            ui.painter()
                .circle_stroke(center, 14.0, Stroke::new(1.3f32, ACC));
        } else if app.s.light && i == 0 {
            ui.painter()
                .circle_stroke(center, 10.0, Stroke::new(1.0f32, p.line));
        }
        if art::hit(ui, Rect::from_center_size(center, vec2(33.0, 33.0))).clicked() {
            app.s.lyric_color = *color;
            changed = true;
        }
    }
    ui.scope_builder(
        UiBuilder::new().max_rect(area(580., 625., 24., 22.)),
        |ui| {
            if ui
                .color_edit_button_srgb(&mut app.s.lyric_color)
                .on_hover_text("自定义颜色")
                .changed()
            {
                changed = true
            }
        },
    );
    let preview = area(282.0, 663.0, 322.0, 67.0);
    rect(ui, preview, 8, rgb(0x171b22));
    let position = app.lyric_time();
    let lyric = app
        .lyrics
        .iter()
        .rev()
        .find(|(at, _)| *at <= position)
        .map(|(_, t)| art::shorten(t, 17))
        .unwrap_or_else(|| "歌词颜色预览".into());
    art::middle(
        ui,
        preview,
        &lyric,
        19.0,
        Color32::from_rgb(
            app.s.lyric_color[0],
            app.s.lyric_color[1],
            app.s.lyric_color[2],
        ),
    );
    if choice(
        ui,
        p,
        area(282.0, 750.0, 153.0, 33.0),
        "导入 LRC 歌词",
        false,
    ) {
        if let Some(file) = rfd::FileDialog::new()
            .add_filter("LRC 歌词", &["lrc"])
            .pick_file()
        {
            app.attach(file);
        }
    }
    if choice(
        ui,
        p,
        area(451.0, 750.0, 153.0, 33.0),
        "查看当前歌词",
        false,
    ) {
        app.show(Panel::Lyrics);
    }

    label(
        ui,
        668.0,
        546.0,
        "结束前 5 秒逐渐降低音量，到时暂停",
        12.0,
        p.faint,
    );
    let remaining = app
        .sleep
        .map(|end| end.saturating_duration_since(Instant::now()).as_secs());
    for (i, minutes) in [15u64, 30, 45, 60, 90, 120].iter().enumerate() {
        let selected =
            remaining.is_some_and(|s| s > minutes.saturating_sub(1) * 60 && s <= minutes * 60);
        let x = 668.0 + (i % 3) as f32 * 109.0;
        let y = 572.0 + (i / 3) as f32 * 43.0;
        if choice(
            ui,
            p,
            area(x, y, 103.0, 34.0),
            &format!("{minutes} 分钟"),
            selected,
        ) {
            app.sleep = Some(Instant::now() + Duration::from_secs(minutes * 60));
            app.notify(format!("将在 {minutes} 分钟后暂停播放"));
        }
    }
    let timer = area(668.0, 672.0, 322.0, 65.0);
    rect(ui, timer, 8, p.raised);
    art.icon(
        ui,
        "clock",
        692.0,
        703.0,
        22.0,
        if remaining.is_some() { ACC } else { p.faint },
    );
    if let Some(seconds) = remaining {
        bold(
            ui,
            717.0,
            694.0,
            format!("剩余 {:02}:{:02}", seconds / 60, seconds % 60),
            20.0,
            p.ink,
        );
        label(
            ui,
            717.0,
            719.0,
            "本次定时生效，关闭应用后取消",
            11.0,
            p.faint,
        );
        if choice(ui, p, area(668.0, 750.0, 322.0, 33.0), "取消定时", false) {
            app.sleep = None;
            app.notify("已取消睡眠定时");
        }
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    } else {
        bold(ui, 717.0, 694.0, "尚未启用", 18.0, p.grey);
        label(ui, 717.0, 719.0, "选择上方时长开始计时", 12.0, p.faint);
    }

    let shortcuts = [
        ("空格", "播放 / 暂停"),
        ("N", "打开播放页"),
        ("← / →", "切换歌曲"),
        ("E", "均衡器"),
        ("↑ / ↓", "调节音量"),
        ("Esc", "关闭浮层"),
        ("M", "静音"),
        ("Ctrl K", "搜索"),
        ("L", "收藏歌曲"),
        ("Q", "播放队列"),
        ("F11", "全屏"),
    ];
    for (i, (key, action)) in shortcuts.iter().enumerate() {
        let x = 1054.0 + (i % 2) as f32 * 164.0;
        let y = 550.0 + (i / 2) as f32 * 39.0;
        let r = area(x, y, 48.0, 25.0);
        rect(ui, r, 4, p.raised);
        ui.painter()
            .rect_stroke(r, 4, Stroke::new(1.0f32, p.line), StrokeKind::Inside);
        art::middle(ui, r, key, 11.0, p.grey);
        label(ui, x + 56.0, y + 12.5, action, 12.0, p.faint);
    }
    line(ui, 258.0, 820.0, 1142.0, p.line);
    art::photo(ui, &art.logo, area(258.0, 835.0, 24.0, 24.0), 6);
    bold(ui, 293.0, 847.0, "声屿音乐", 14.0, p.ink);
    label(
        ui,
        377.0,
        847.0,
        format!("{} · Rust 原生版", env!("CARGO_PKG_VERSION")),
        12.0,
        p.faint,
    );
    if let Some(error) = app.save_error.clone() {
        if art::pill(
            ui,
            area(1167.0, 833.0, 233.0, 28.0),
            "存档受保护 · 查看原因",
            p.raised,
            ACC,
        ) {
            app.notify(error);
        }
    } else {
        label(ui, 1185.0, 847.0, "设置自动保存到本机", 12.0, p.faint);
    }
    if changed {
        app.changed();
    }
}

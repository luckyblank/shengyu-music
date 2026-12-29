//! Listening history views. Every count is derived from persisted play events.
use crate::{
    art::{self, area, bold, label, line, rect, rgb, Art, Palette, ACC},
    library::{State, Track},
};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Timelike};
use eframe::egui::*;
use std::collections::{BTreeMap, HashMap, HashSet};

fn event_date(seconds: i64) -> Option<NaiveDate> {
    DateTime::from_timestamp(seconds, 0).map(|d| d.with_timezone(&Local).date_naive())
}

fn panel(ui: &Ui, r: Rect, p: Palette) {
    rect(ui, r, 14, p.panel);
    ui.painter()
        .rect_stroke(r, 14, Stroke::new(1.0f32, p.line), StrokeKind::Inside);
}

fn empty(ui: &Ui, art: &Art, r: Rect, title: &str, sub: &str, p: Palette) {
    let center = r.center();
    art.icon(ui, "headphones", center.x, center.y - 30.0, 29.0, p.faint);
    ui.painter().text(
        center + vec2(0.0, 11.0),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(15.0),
        p.grey,
    );
    ui.painter().text(
        center + vec2(0.0, 38.0),
        Align2::CENTER_CENTER,
        sub,
        FontId::proportional(12.0),
        p.faint,
    );
}

fn month_start(day: NaiveDate) -> NaiveDate {
    day.with_day(1).unwrap_or(day)
}

fn day_ids(s: &State, day: NaiveDate) -> Vec<String> {
    let mut seen = HashSet::new();
    let tracks: HashSet<_> = s.tracks.iter().map(|t| t.id.as_str()).collect();
    s.log
        .iter()
        .filter(|(at, _)| event_date(*at) == Some(day))
        .filter(|(_, id)| seen.insert(id.as_str()) && tracks.contains(id.as_str()))
        .map(|(_, id)| id.clone())
        .collect()
}

fn ranked<'a>(s: &'a State, events: &[(i64, &'a str)]) -> Vec<(&'a Track, usize)> {
    let mut counts = HashMap::<&str, usize>::new();
    for (_, id) in events {
        *counts.entry(id).or_default() += 1;
    }
    let mut result: Vec<_> = s
        .tracks
        .iter()
        .filter_map(|track| counts.get(track.id.as_str()).map(|n| (track, *n)))
        .collect();
    result.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.id.cmp(&b.0.id)));
    result
}

pub enum ReportAction {
    Play(Vec<String>),
    Artist(String),
}

#[derive(Default)]
struct Breakdown {
    hours: [usize; 24],
    artists: HashMap<String, usize>,
    genres: HashMap<String, usize>,
    unclocked: usize,
}
impl Breakdown {
    fn collect(s: &State, start: NaiveDate, end: NaiveDate) -> Self {
        let all = start == NaiveDate::MIN;
        let imported = &s.imported_stats;
        let use_hours = all && imported.hours.iter().any(|n| *n > 0);
        let use_artists = all && !imported.artists.is_empty();
        let use_genres = all && !imported.genres.is_empty();
        let mut result = Self::default();
        if use_hours {
            result.hours = imported.hours.map(|n| n as usize)
        }
        if use_artists {
            result.artists = imported
                .artists
                .iter()
                .map(|(name, count)| (name.clone(), *count as usize))
                .collect()
        }
        if use_genres {
            result.genres = imported
                .genres
                .iter()
                .map(|(name, count)| (name.clone(), *count as usize))
                .collect()
        }
        let lookup = s
            .tracks
            .iter()
            .map(|t| (&t.id, t))
            .collect::<HashMap<_, _>>();
        for (i, (stamp, id)) in s.log.iter().enumerate() {
            let Some(date) = DateTime::from_timestamp(*stamp, 0).map(|d| d.with_timezone(&Local))
            else {
                continue;
            };
            if date.date_naive() < start || date.date_naive() > end {
                continue;
            }
            let legacy = i < imported.records;
            if !(use_hours && legacy) {
                if imported.unknown_time(i) {
                    result.unclocked += 1
                } else {
                    result.hours[date.hour() as usize] += 1
                }
            }
            if let Some(t) = lookup.get(id) {
                if !(use_artists && legacy) {
                    let name = if t.artist.is_empty() {
                        "未知音乐人"
                    } else {
                        &t.artist
                    };
                    *result.artists.entry(name.into()).or_default() += 1
                }
                if !(use_genres && legacy) && !t.genre.is_empty() {
                    *result.genres.entry(t.genre.clone()).or_default() += 1
                }
            }
        }
        result
    }
}

fn rankings(
    ui: &Ui,
    art: &Art,
    p: Palette,
    top: &[(&Track, usize)],
    artists: &[(String, usize)],
    genres: &HashMap<String, usize>,
) -> Option<ReportAction> {
    let mut out = None;
    for (j, title) in ["常听歌曲", "常听音乐人"].iter().enumerate() {
        let x = 258. + j as f32 * 582.;
        panel(ui, area(x, 293., 560., 411.), p);
        bold(ui, x + 23., 324., title, 19., p.ink);
        label(ui, x + 452., 324., "播放次数", 13., p.faint);
        let count = if j == 0 { top.len() } else { artists.len() };
        if count == 0 {
            art::middle(
                ui,
                area(x + 15., 425., 525., 73.),
                "这个时段还没有收听记录",
                16.,
                p.faint,
            )
        }
        for i in 0..count.min(5) {
            let y = 380. + i as f32 * 68.;
            let row = area(x + 12., y - 29., 536., 59.);
            let b = art::hit(ui, row);
            if b.hovered() {
                rect(ui, row, 9, p.raised)
            }
            bold(
                ui,
                x + 25.,
                y,
                format!("0{}", i + 1),
                16.,
                if i < 3 { ACC } else { p.faint },
            );
            let total = if j == 0 {
                let (track, n) = top[i];
                art::photo(ui, art.texture(track), area(x + 66., y - 23., 46., 46.), 6);
                bold(
                    ui,
                    x + 131.,
                    y - 11.,
                    art::shorten(&track.title, 18),
                    16.,
                    p.ink,
                );
                label(
                    ui,
                    x + 131.,
                    y + 14.,
                    art::shorten(&track.artist, 22),
                    13.,
                    p.faint,
                );
                if b.clicked() {
                    out = Some(ReportAction::Play(vec![track.id.clone()]))
                }
                n
            } else {
                let (name, n) = &artists[i];
                if let Some((t, _)) = top.iter().find(|(t, _)| t.artist == *name) {
                    art::photo(ui, art.texture(t), area(x + 66., y - 23., 46., 46.), 23);
                } else {
                    art.tile(ui, i, area(x + 66., y - 23., 46., 46.))
                }
                bold(ui, x + 131., y, art::shorten(name, 17), 16., p.ink);
                if b.clicked() {
                    out = Some(ReportAction::Artist(name.clone()))
                }
                *n
            };
            label(ui, x + 473., y, total.to_string(), 15., p.grey);
        }
    }
    panel(ui, area(258., 722., 1142., 110.), p);
    bold(ui, 280., 750., "常听风格", 17., p.ink);
    let mut genres = genres.iter().collect::<Vec<_>>();
    genres.sort_by_key(|(genre, count)| (std::cmp::Reverse(**count), *genre));
    if genres.is_empty() {
        label(
            ui,
            282.,
            793.,
            "暂无风格标签，导入带有流派信息的音频后会在这里统计。",
            14.,
            p.faint,
        )
    }
    for (i, (name, n)) in genres.iter().take(5).enumerate() {
        let x = 280. + i as f32 * 218.;
        rect(ui, area(x, 774., 199., 37.), 9, p.raised);
        label(ui, x + 13., 793., art::shorten(name, 9), 14., p.ink);
        label(ui, x + 152., 793., format!("{n} 次"), 13., ACC);
    }
    out
}

pub fn report(
    ui: &mut Ui,
    art: &Art,
    p: Palette,
    s: &State,
    range: &mut usize,
    tab: &mut usize,
) -> Option<ReportAction> {
    *range = (*range).min(2);
    let today = Local::now().date_naive();
    let start = match *range {
        0 => today - Duration::days(6),
        1 => today - Duration::days(29),
        _ => NaiveDate::MIN,
    };
    let events: Vec<_> = s
        .log
        .iter()
        .filter(|(at, _)| event_date(*at).is_some_and(|d| d >= start && d <= today))
        .map(|(at, id)| (*at, id.as_str()))
        .collect();
    let mut result = None;
    bold(ui, 258.0, 111.0, "听歌报告", 30.0, p.ink);
    for (i, name) in ["概览", "排行榜"].iter().enumerate() {
        let active = *tab == i;
        if art::pill(
            ui,
            area(442. + i as f32 * 111., 93., 102., 36.),
            name,
            if active { p.raised } else { p.bg },
            if active { ACC } else { p.grey },
        ) {
            *tab = i
        }
    }
    rect(ui, area(1061.0, 91.0, 339.0, 40.0), 9, p.raised);
    for (index, title) in ["最近 7 天", "最近 30 天", "全部时间"].iter().enumerate() {
        let r = area(1065.0 + index as f32 * 111.0, 95.0, 107.0, 32.0);
        if art::pill(
            ui,
            r,
            title,
            if *range == index {
                p.panel
            } else {
                Color32::TRANSPARENT
            },
            if *range == index { ACC } else { p.faint },
        ) {
            *range = index;
        }
    }
    let hero = area(258.0, 149.0, 1142.0, 118.0);
    rect(
        ui,
        hero,
        14,
        if s.light {
            rgb(0xf4ebdf)
        } else {
            rgb(0x192126)
        },
    );
    if !s.light {
        art::crop(
            ui,
            &art.mercury,
            area(860.0, 149.0, 540.0, 118.0),
            area(0.18, 0.27, 0.82, 0.45),
            14,
        );
        // Shade the image's left edge into the banner surface.
        for step in 0..50 {
            let a = (255.0 * (1.0 - step as f32 / 50.0)) as u8;
            rect(
                ui,
                area(859.0 + step as f32 * 3.0, 149.0, 3.2, 118.0),
                0,
                Color32::from_rgba_unmultiplied(25, 33, 38, a),
            );
        }
    }
    let top = ranked(s, &events);
    label(
        ui,
        286.0,
        174.0,
        "LISTENING RECAP",
        11.0,
        if s.light {
            rgb(0x9b785b)
        } else {
            rgb(0xd19d84)
        },
    );
    bold(
        ui,
        286.0,
        207.0,
        match *range {
            0 => "本周听歌回顾",
            1 => "最近 30 天的音乐记忆",
            _ => "你的音乐记忆",
        },
        25.0,
        p.ink,
    );
    let summary = top
        .first()
        .map(|(t, _)| {
            format!(
                "最常听《{}》 · {}",
                art::shorten(&t.title, 18),
                art::shorten(&t.artist, 12)
            )
        })
        .unwrap_or_else(|| "播放一首喜欢的歌，开始记录你的音乐生活".into());
    label(ui, 286.0, 241.0, summary, 13.0, p.faint);
    let seconds = top
        .iter()
        .map(|(t, n)| t.duration as f64 * (*n as f64))
        .sum::<f64>()
        .max(0.) as u64;
    label(
        ui,
        802.,
        243.,
        format!(
            "按完整曲长估算  {} 小时 {} 分钟",
            seconds / 3600,
            (seconds % 3600) / 60
        ),
        13.,
        p.faint,
    );
    let earliest = events
        .iter()
        .filter_map(|(at, _)| event_date(*at))
        .min()
        .unwrap_or(today);
    label(
        ui,
        1197.0,
        241.0,
        format!(
            "{} — {}",
            if *range == 2 { earliest } else { start }.format("%m.%d"),
            today.format("%m.%d")
        ),
        13.0,
        if s.light {
            rgb(0x927357)
        } else {
            rgb(0xd0b5a8)
        },
    );
    let breakdown = Breakdown::collect(s, start, today);
    let hours = breakdown.hours;
    let mut artists: Vec<_> = breakdown.artists.into_iter().collect();
    artists.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if *tab == 1 {
        return rankings(ui, art, p, &top, &artists, &breakdown.genres);
    }
    let unique_ids: HashSet<_> = events.iter().map(|(_, id)| *id).collect();
    let artist_count: HashSet<_> = top
        .iter()
        .filter(|(t, _)| !t.artist.trim().is_empty())
        .map(|(t, _)| t.artist.as_str())
        .collect();
    let active_days: HashSet<_> = events
        .iter()
        .filter_map(|(at, _)| event_date(*at))
        .collect();
    let metrics = [
        (
            "headphones",
            "播放次数",
            events.len(),
            "次",
            "按播放记录统计",
        ),
        (
            "note",
            "聆听歌曲",
            unique_ids.len(),
            "首",
            "同一歌曲只计算一次",
        ),
        (
            "user",
            "聆听音乐人",
            artist_count.len(),
            "位",
            "按已知歌曲信息统计",
        ),
        (
            "clock",
            "听歌天数",
            active_days.len(),
            "天",
            "有播放记录的日期",
        ),
    ];
    for (index, (icon, title, value, unit, note)) in metrics.iter().enumerate() {
        let x = 263.0 + index as f32 * 286.0;
        if index > 0 {
            ui.painter().line_segment(
                [pos2(x - 20.0, 290.0), pos2(x - 20.0, 379.0)],
                Stroke::new(1.0f32, p.line),
            );
        }
        art.icon(ui, icon, x + 8.0, 302.0, 16.0, p.faint);
        label(ui, x + 25.0, 302.0, title, 13.0, p.faint);
        let number = value.to_string();
        let width = ui
            .painter()
            .layout_no_wrap(
                number.clone(),
                FontId::new(36.0, FontFamily::Name("bold".into())),
                p.ink,
            )
            .size()
            .x;
        bold(ui, x, 339.0, number, 36.0, p.ink);
        label(ui, x + width + 7.0, 347.0, unit, 12.0, p.faint);
        label(ui, x, 375.0, note, 12.0, p.faint);
    }
    let left = area(258.0, 412.0, 466.0, 246.0);
    let right = area(744.0, 412.0, 656.0, 246.0);
    panel(ui, left, p);
    panel(ui, right, p);
    bold(ui, 282.0, 438.0, "常听音乐人", 17.0, p.ink);
    label(ui, 621.0, 438.0, "按播放次数", 12.0, p.faint);
    bold(ui, 768.0, 438.0, "音乐陪伴的时段", 17.0, p.ink);
    let colors = [
        ACC,
        rgb(0xd89a7a),
        rgb(0xbdac7c),
        rgb(0x729c91),
        rgb(0x727f92),
    ];
    if artists.is_empty() {
        empty(
            ui,
            art,
            area(282.0, 467.0, 420.0, 167.0),
            "暂无偏好记录",
            "播放音乐后，这里会呈现你的常听音乐人",
            p,
        );
    } else {
        if artists.len() > 5 {
            let rest: usize = artists.drain(4..).map(|(_, n)| n).sum();
            artists.push(("其他音乐人".into(), rest));
        }
        let total = artists.iter().map(|(_, n)| *n).sum::<usize>().max(1) as f32;
        let center = pos2(365.0, 548.0);
        let radius = 64.0;
        let mut angle = -std::f32::consts::FRAC_PI_2;
        for (index, (name, n)) in artists.iter().enumerate() {
            let sweep = std::f32::consts::TAU * (*n as f32 / total);
            let steps = (sweep * 35.0).ceil().max(2.0) as usize;
            let points: Vec<_> = (0..=steps)
                .map(|i| center + Vec2::angled(angle + sweep * i as f32 / steps as f32) * radius)
                .collect();
            ui.painter()
                .add(Shape::line(points, Stroke::new(20.0f32, colors[index])));
            angle += sweep;
            rect(
                ui,
                area(479.0, 488.0 + index as f32 * 28.0, 7.0, 7.0),
                2,
                colors[index],
            );
            label(
                ui,
                495.0,
                492.0 + index as f32 * 28.0,
                art::shorten(name, 9),
                12.0,
                p.grey,
            );
            label(
                ui,
                658.0,
                492.0 + index as f32 * 28.0,
                format!("{}%", (*n as f32 * 100.0 / total).round() as usize),
                12.0,
                p.ink,
            );
        }
        ui.painter().text(
            center - vec2(0.0, 9.0),
            Align2::CENTER_CENTER,
            art::shorten(&artists[0].0, 6),
            FontId::proportional(14.0),
            p.ink,
        );
        ui.painter().text(
            center + vec2(0.0, 15.0),
            Align2::CENTER_CENTER,
            "最常聆听",
            FontId::proportional(12.0),
            p.faint,
        );
    }
    let peak = hours
        .iter()
        .enumerate()
        .max_by_key(|(_, n)| **n)
        .filter(|(_, n)| **n > 0)
        .map(|(i, _)| i);
    label(
        ui,
        1219.0,
        438.0,
        peak.map(|h| format!("高峰 {h:02}:00"))
            .unwrap_or_else(|| "暂无记录".into()),
        12.0,
        p.faint,
    );
    for y in [481.0, 522.0, 563.0, 604.0] {
        line(ui, 768.0, y, 606.0, p.line);
    }
    let max = hours.iter().copied().max().unwrap_or(0).max(1) as f32;
    for (hour, count) in hours.iter().enumerate() {
        let height = *count as f32 / max * 122.0;
        let x = 769.0 + hour as f32 * 25.2;
        if *count > 0 {
            rect(
                ui,
                area(x, 604.0 - height, 17.0, height.max(2.0)),
                3,
                if Some(hour) == peak {
                    ACC
                } else {
                    if s.light {
                        rgb(0xf0b6a2)
                    } else {
                        rgb(0x765044)
                    }
                },
            );
        }
        let r = area(x, 474.0, 19.0, 132.0);
        if ui.rect_contains_pointer(r) {
            art::hit(ui, r).on_hover_text(format!("{hour:02}:00 · {count} 次播放"));
        }
    }
    for (x, text) in [
        (769.0, "00:00"),
        (920.0, "06:00"),
        (1072.0, "12:00"),
        (1223.0, "18:00"),
        (1342.0, "24:00"),
    ] {
        label(ui, x, 620.0, text, 11.0, p.faint);
    }
    label(
        ui,
        770.0,
        643.0,
        if events.is_empty() {
            "播放记录将按本地时间显示"
        } else if breakdown.unclocked > 0 {
            "旧版仅有日期的记录不参与时段分布"
        } else if *range == 2 && s.imported_stats.records > 0 {
            "包含旧版累计时段统计"
        } else {
            "仅统计已记录的播放，不包含私密收听"
        },
        12.0,
        p.faint,
    );
    bold(ui, 258.0, 691.0, "本期反复听", 17.0, p.ink);
    if !top.is_empty()
        && art::pill(
            ui,
            area(1279.0, 674.0, 121.0, 34.0),
            "播放常听",
            p.raised,
            p.grey,
        )
    {
        result = Some(ReportAction::Play(
            top.iter().map(|(t, _)| t.id.clone()).collect(),
        ));
    }
    if top.is_empty() {
        empty(
            ui,
            art,
            area(258.0, 718.0, 1142.0, 112.0),
            "还没有听歌记录",
            "播放你喜欢的音乐，收听记录会保存在本机",
            p,
        );
    } else {
        for (index, (track, count)) in top.iter().take(3).enumerate() {
            let x = 258.0 + index as f32 * 386.0;
            let r = area(x, 718.0, 370.0, 108.0);
            rect(ui, r, 12, p.raised);
            label(
                ui,
                x + 16.0,
                770.0,
                format!("{:02}", index + 1),
                16.0,
                p.faint,
            );
            art::photo(ui, art.texture(track), area(x + 47.0, 738.0, 67.0, 67.0), 7);
            bold(
                ui,
                x + 130.0,
                747.0,
                art::shorten(&track.title, 12),
                14.0,
                p.ink,
            );
            label(
                ui,
                x + 130.0,
                771.0,
                art::shorten(&track.artist, 13),
                12.0,
                p.faint,
            );
            label(ui, x + 130.0, 795.0, format!("播放 {count} 次"), 12.0, ACC);
            art.icon(ui, "play", x + 345.0, 771.0, 19.0, p.grey);
            if art::hit(ui, r).clicked() {
                result = Some(ReportAction::Play(vec![track.id.clone()]));
            }
        }
    }
    result
}

pub fn time_machine(
    ui: &mut Ui,
    art: &Art,
    p: Palette,
    s: &State,
    day: &mut NaiveDate,
) -> Option<Vec<String>> {
    let today = Local::now().date_naive();
    let mut result = None;
    if *day > today {
        *day = today;
    }
    let mut counts = BTreeMap::<NaiveDate, usize>::new();
    for (at, _) in &s.log {
        if let Some(date) = event_date(*at) {
            *counts.entry(date).or_default() += 1;
        }
    }
    bold(ui, 258.0, 111.0, "时光机", 30.0, p.ink);
    art.icon(ui, "rewind", 1296.0, 111.0, 17.0, p.faint);
    label(ui, 1313.0, 111.0, "过去 6 个月", 13.0, p.faint);
    let heat = area(258.0, 149.0, 1142.0, 206.0);
    panel(ui, heat, p);
    bold(ui, 282.0, 177.0, "音乐足迹", 17.0, p.ink);
    let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    let first = monday - Duration::weeks(25);
    let active = counts.range(first..=today).count();
    label(
        ui,
        1237.0,
        177.0,
        format!("累计听歌 {active} 天"),
        12.0,
        p.faint,
    );
    let shades = if s.light {
        [rgb(0xeeede8), rgb(0xf7d4c6), rgb(0xeaa084), ACC]
    } else {
        [rgb(0x272c33), rgb(0x684337), rgb(0xb9684b), ACC]
    };
    let mut last_month = 0;
    for week in 0..26 {
        let date = first + Duration::weeks(week);
        if date.month() != last_month {
            label(
                ui,
                330.0 + week as f32 * 40.0,
                208.0,
                format!("{}月", date.month()),
                12.0,
                p.faint,
            );
            last_month = date.month();
        }
        for weekday in 0..7 {
            let date = date + Duration::days(weekday);
            let n = counts.get(&date).copied().unwrap_or(0);
            let level = if n == 0 {
                0
            } else if n < 4 {
                1
            } else if n < 9 {
                2
            } else {
                3
            };
            let r = area(
                330.0 + week as f32 * 40.0,
                224.0 + weekday as f32 * 13.0,
                32.0,
                10.0,
            );
            rect(ui, r, 2, if date > today { p.bg } else { shades[level] });
            if date == *day {
                ui.painter().rect_stroke(
                    r.expand(2.0),
                    3,
                    Stroke::new(1.2f32, if s.light { ACC } else { rgb(0xffc1a5) }),
                    StrokeKind::Inside,
                );
            }
            if date <= today
                && art::hit(ui, r)
                    .on_hover_text(format!("{} · {} 次播放", date.format("%Y-%m-%d"), n))
                    .clicked()
            {
                *day = date;
            }
        }
    }
    for (index, title) in [(0, "周一"), (2, "周三"), (4, "周五"), (6, "周日")] {
        label(ui, 282.0, 229.0 + index as f32 * 13.0, title, 11.0, p.faint);
    }
    label(
        ui,
        282.0,
        333.0,
        format!("截至 {}", today.format("%Y 年 %m 月 %d 日")),
        11.0,
        p.faint,
    );
    label(ui, 1279.0, 333.0, "少", 11.0, p.faint);
    for (index, color) in shades.iter().enumerate() {
        rect(
            ui,
            area(1299.0 + index as f32 * 14.0, 328.0, 9.0, 9.0),
            2,
            *color,
        );
    }
    label(ui, 1362.0, 333.0, "多", 11.0, p.faint);
    panel(ui, area(258.0, 375.0, 355.0, 369.0), p);
    let first = month_start(*day);
    bold(
        ui,
        282.0,
        405.0,
        format!("{} 年 {} 月", day.year(), day.month()),
        17.0,
        p.ink,
    );
    if art.ib(ui, "chevron-left", (551.0, 405.0), 16.0, p.faint, "上个月") {
        *day = month_start(first - Duration::days(1));
    }
    if art.ib(ui, "chevron-right", (583.0, 405.0), 16.0, p.faint, "下个月") {
        let next = month_start(first + Duration::days(32));
        if next <= today {
            *day = next;
        }
    }
    let first = month_start(*day);
    let begin = first - Duration::days(first.weekday().num_days_from_monday() as i64);
    for (column, title) in ["一", "二", "三", "四", "五", "六", "日"]
        .iter()
        .enumerate()
    {
        label(
            ui,
            298.0 + column as f32 * 44.0,
            448.0,
            title,
            12.0,
            p.faint,
        );
    }
    for index in 0..42 {
        let date = begin + Duration::days(index);
        let center = pos2(
            306.0 + (index % 7) as f32 * 44.0,
            482.0 + (index / 7) as f32 * 37.0,
        );
        let r = Rect::from_center_size(center, vec2(34.0, 34.0));
        if date == *day {
            ui.painter().circle_filled(center, 17.0, ACC);
        } else if date == today {
            ui.painter()
                .circle_stroke(center, 16.0, Stroke::new(1.0f32, ACC));
        }
        let color = if date == *day {
            if s.light {
                Color32::WHITE
            } else {
                rgb(0x17120f)
            }
        } else if date.month() != day.month() || date > today {
            p.faint.gamma_multiply(0.48)
        } else {
            p.ink
        };
        art::middle(ui, r, &date.day().to_string(), 14.0, color);
        if date != *day && counts.contains_key(&date) {
            ui.painter()
                .circle_filled(center + vec2(0.0, 14.0), 2.0, ACC.gamma_multiply(0.72));
        }
        if date <= today && art::hit(ui, r).clicked() {
            *day = date;
        }
    }
    ui.painter().circle_filled(pos2(285.0, 724.0), 2.0, ACC);
    label(ui, 295.0, 724.0, "有听歌记录的日子", 12.0, p.faint);
    rect(ui, area(258.0, 760.0, 355.0, 65.0), 12, p.raised);
    art.icon(ui, "disc", 287.0, 792.0, 24.0, p.faint);
    bold(ui, 312.0, 781.0, "回到某一天", 14.0, p.ink);
    label(
        ui,
        312.0,
        806.0,
        "点击日期，重播那天听过的音乐",
        12.0,
        p.faint,
    );
    panel(ui, area(633.0, 375.0, 767.0, 450.0), p);
    label(
        ui,
        657.0,
        401.0,
        format!(
            "{} · {}",
            day.format("%m 月 %d 日"),
            [
                "星期一",
                "星期二",
                "星期三",
                "星期四",
                "星期五",
                "星期六",
                "星期日"
            ][day.weekday().num_days_from_monday() as usize]
        ),
        12.0,
        if s.light {
            rgb(0x9b785b)
        } else {
            rgb(0xbf9a82)
        },
    );
    bold(ui, 657.0, 431.0, "这一天的播放记录", 23.0, p.ink);
    let tracks = day_ids(s, *day);
    let plays = counts.get(day).copied().unwrap_or(0);
    label(
        ui,
        657.0,
        458.0,
        format!("{plays} 次播放 · {} 首歌曲", tracks.len()),
        12.0,
        p.faint,
    );
    if !tracks.is_empty()
        && art::pill(
            ui,
            area(1242.0, 412.0, 134.0, 39.0),
            "回到这一天",
            ACC,
            if s.light {
                Color32::WHITE
            } else {
                rgb(0x17120f)
            },
        )
    {
        result = Some(tracks.clone());
    }
    if tracks.is_empty() {
        empty(
            ui,
            art,
            area(657.0, 486.0, 717.0, 288.0),
            if plays == 0 {
                "这一天还没有听歌记录"
            } else {
                "记录中的歌曲暂不可用"
            },
            if plays == 0 {
                "选一个有标记的日期，找回熟悉的声音"
            } else {
                "导入原来的音乐文件后，可以重新播放"
            },
            p,
        );
    } else {
        label(ui, 657.0, 483.0, "歌曲", 12.0, p.faint);
        label(ui, 1130.0, 483.0, "专辑", 12.0, p.faint);
        label(ui, 1336.0, 483.0, "时长", 12.0, p.faint);
        line(ui, 657.0, 499.0, 717.0, p.line);
        let key = Id::new(("time-machine-list-page", day.to_string()));
        let mut offset = ui.data(|d| d.get_temp::<usize>(key).unwrap_or(0));
        offset = offset.min(tracks.len().saturating_sub(1) / 6 * 6);
        for (index, id) in tracks.iter().skip(offset).take(6).enumerate() {
            let Some(track) = s.tracks.iter().find(|t| t.id == *id) else {
                continue;
            };
            let y = 526.0 + index as f32 * 44.0;
            label(
                ui,
                657.0,
                y,
                format!("{:02}", offset + index + 1),
                12.0,
                p.faint,
            );
            art::photo(ui, art.texture(track), area(682.0, y - 19.0, 38.0, 38.0), 5);
            bold(
                ui,
                733.0,
                y - 7.0,
                art::shorten(&track.title, 22),
                14.0,
                p.ink,
            );
            label(
                ui,
                733.0,
                y + 13.0,
                art::shorten(&track.artist, 22),
                12.0,
                p.faint,
            );
            label(ui, 1130.0, y, art::shorten(&track.album, 12), 12.0, p.faint);
            label(ui, 1336.0, y, art::timestamp(track.duration), 12.0, p.faint);
            let r = area(657.0, y - 21.0, 717.0, 43.0);
            if ui.rect_contains_pointer(r) {
                rect(
                    ui,
                    r,
                    5,
                    Color32::from_white_alpha(if s.light { 10 } else { 5 }),
                );
            }
            if art::hit(ui, r).double_clicked() {
                result = Some(vec![track.id.clone()]);
            }
            if index < 5 {
                line(ui, 657.0, y + 22.0, 717.0, p.line);
            }
        }
        label(
            ui,
            657.0,
            801.0,
            format!(
                "{} — {} / {} 首 · 双击歌曲播放",
                offset + 1,
                (offset + 6).min(tracks.len()),
                tracks.len()
            ),
            12.0,
            p.faint,
        );
        if tracks.len() > 6 {
            if art.ib(
                ui,
                "chevron-left",
                (1324.0, 801.0),
                17.0,
                if offset > 0 {
                    p.grey
                } else {
                    p.faint.gamma_multiply(0.4)
                },
                "上一页",
            ) {
                offset = offset.saturating_sub(6);
            }
            if art.ib(
                ui,
                "chevron-right",
                (1360.0, 801.0),
                17.0,
                if offset + 6 < tracks.len() {
                    p.grey
                } else {
                    p.faint.gamma_multiply(0.4)
                },
                "下一页",
            ) && offset + 6 < tracks.len()
            {
                offset += 6;
            }
            ui.data_mut(|d| d.insert_temp(key, offset));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn date_only_import_does_not_fabricate_a_midday_peak() {
        let day = Local::now().date_naive();
        let at = day
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_local_timezone(Local)
            .earliest()
            .unwrap()
            .timestamp();
        let mut s = State::default();
        s.imported_stats.dates_only = true;
        s.imported_stats.records = 1;
        s.imported_stats.hours[4] = 3;
        s.log.push((at, "1".into()));
        let week = Breakdown::collect(&s, day, day);
        assert_eq!(week.hours, [0; 24]);
        assert_eq!(week.unclocked, 1);
        let all = Breakdown::collect(&s, NaiveDate::MIN, day);
        assert_eq!(all.hours[4], 3);
        assert_eq!(all.hours[12], 0);
        s.log.push((at, "2".into()));
        let all = Breakdown::collect(&s, NaiveDate::MIN, day);
        assert_eq!(all.hours[12], 1);
        assert_eq!(all.hours.iter().sum::<usize>(), 4)
    }
    #[test]
    fn daily_queue_keeps_order_and_removes_repeats_and_missing_tracks() {
        let day = NaiveDate::from_ymd_opt(2026, 6, 21).unwrap();
        let at = chrono::TimeZone::from_local_datetime(&Local, &day.and_hms_opt(12, 0, 0).unwrap())
            .earliest()
            .unwrap()
            .timestamp();
        let s = State {
            tracks: vec![
                Track {
                    id: "a".into(),
                    ..Track::default()
                },
                Track {
                    id: "b".into(),
                    ..Track::default()
                },
            ],
            log: vec![
                (at, "b".into()),
                (at, "a".into()),
                (at, "b".into()),
                (at, "missing".into()),
            ],
            ..Default::default()
        };
        assert_eq!(day_ids(&s, day), vec!["b", "a"]);
        assert!(day_ids(&s, day - Duration::days(1)).is_empty());
        assert_eq!(event_date(i64::MAX), None);
    }
}

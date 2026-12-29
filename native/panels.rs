//! Playback overlays. Foreground scrims consume clicks outside each window.
use crate::{
    art::{self, Art, Palette, ACC},
    library::Playlist,
    model::{Music, Page, Panel},
};
use eframe::egui::*;
use std::time::Duration;

#[derive(Clone)]
struct QueueDrag {
    id: String,
}

enum QueueOperation {
    Remove(String),
    Move { id: String, before: usize },
}

fn pending_playlist_track() -> Id {
    Id::new("music-new-playlist-track")
}

impl Music {
    pub(super) fn save_warning_open(&self, ctx: &Context) -> bool {
        self.save_error.is_some()
            && !ctx.data(|data| {
                data.get_temp::<bool>(Id::new("save-warning-dismissed"))
                    .unwrap_or(false)
            })
    }

    pub fn overlay(&mut self, ctx: &Context, art: &Art) {
        let p = Palette::new(self.s.light);
        let panel = self.panel;
        let previous = ctx
            .data(|data| data.get_temp::<u8>(Id::new("music-active-panel")))
            .unwrap_or(0);
        let newly_opened = previous != panel as u8;
        ctx.data_mut(|data| data.insert_temp(Id::new("music-active-panel"), panel as u8));
        if newly_opened && panel == Panel::Rename {
            self.editing = self
                .s
                .playlists
                .get(self.playlist)
                .map(|list| list.name.clone())
                .unwrap_or_default();
        }
        let warning = self.save_error.clone();
        let has_warning = self.save_warning_open(ctx);
        let window_id = if has_warning {
            Id::new("save-warning")
        } else {
            Id::new(("music-panel", panel as u8))
        };
        if panel != Panel::None || has_warning {
            let screen = ctx.screen_rect();
            let mut rect = screen;
            if !has_warning
                && matches!(
                    panel,
                    Panel::Search | Panel::Queue | Panel::Eq | Panel::Lyrics | Panel::Menu
                )
            {
                // Leave the live search field, window controls and transport
                // interactive. The visual veil still covers the entire viewport.
                let wide = matches!(self.page, Page::Now | Page::Mv);
                let inset = if wide {
                    0.
                } else {
                    ((screen.height() - 960.) / 2.).max(0.)
                };
                rect.min.y += inset + if wide { 86. } else { 70. };
                rect.max.y -= crate::views::PLAYER_HEIGHT;
            }
            // A click promotes an Area in egui's stacking order. Keep the
            // active dialog directly above its scrim even across reopenings.
            let scrim = LayerId::new(Order::Foreground, Id::new("music-overlay-scrim"));
            ctx.set_sublayer(scrim, LayerId::new(scrim.order, window_id));
            Area::new(scrim.id)
                .order(scrim.order)
                .fixed_pos(rect.min)
                .movable(false)
                .show(ctx, |ui| {
                    let response = ui.allocate_rect(rect, Sense::click());
                    ui.painter()
                        .with_clip_rect(screen)
                        .rect_filled(screen, 0, p.scrim());
                    if response.clicked() && !has_warning {
                        self.panel = Panel::None;
                    }
                });
        }
        if has_warning {
            let mut open = true;
            Window::new("存档读取失败")
                .id(window_id)
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(490.0)
                .resizable(false)
                .collapsible(false)
                .open(&mut open)
                .frame(overlay_frame(ctx, p))
                .show(ctx, |ui| {
                    panel_style(ui);
                    ui.label(
                        RichText::new("原存档已保留，本次修改暂不保存。")
                            .size(17.0)
                            .strong()
                            .color(p.accent()),
                    );
                    ui.add_space(12.0);
                    ui.label(warning.as_deref().unwrap_or_default());
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("请检查独立数据目录中的当前存档及备份，再重新打开应用。")
                            .color(p.faint),
                    );
                    ui.add_space(18.0);
                    if primary(ui, "我知道了").clicked() {
                        ctx.data_mut(|data| {
                            data.insert_temp(Id::new("save-warning-dismissed"), true)
                        });
                    }
                });
            if !open {
                ctx.data_mut(|data| data.insert_temp(Id::new("save-warning-dismissed"), true));
            }
        } else if panel != Panel::None {
            let (title, width) = match panel {
                Panel::Search => ("搜索音乐", 770.0),
                Panel::Queue => ("播放队列", 570.0),
                Panel::Eq => ("均衡器", 536.0),
                Panel::Lyrics => ("同步歌词", 600.0),
                Panel::Poster => ("歌词海报", 726.0),
                Panel::New => ("新建歌单", 400.0),
                Panel::Rename => ("重命名歌单", 400.0),
                Panel::Delete => ("删除歌单", 400.0),
                Panel::Clear => ("清空最近播放", 400.0),
                Panel::Metadata => ("歌曲信息", 530.0),
                Panel::Menu => ("歌曲操作", 426.0),
                Panel::None => ("", 400.0),
            };
            let mut open = true;
            let mut window = Window::new(RichText::new(title).strong().color(p.ink).size(19.))
                .id(window_id)
                .order(Order::Foreground)
                .default_width(width)
                .resizable(false)
                .collapsible(false)
                .open(&mut open)
                .frame(overlay_frame(ctx, p));
            window = if panel == Panel::Search {
                let top = (ctx.screen_rect().height() - 960.).max(0.) / 2. + 76.;
                window
                    .title_bar(false)
                    // Let the landing page fit all five chart rows. The
                    // scroll area shrinks to its contents for shorter lists.
                    .default_height(660.)
                    .anchor(Align2::CENTER_TOP, vec2(29., top))
            } else if matches!(panel, Panel::Queue | Panel::Lyrics) {
                if self.page == Page::Now {
                    let offset = crate::now_playing::panel_offset(ctx.screen_rect().width());
                    window.anchor(Align2::CENTER_CENTER, offset)
                } else {
                    window.anchor(Align2::RIGHT_CENTER, vec2(-28.0, -20.0))
                }
            } else {
                window.anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0))
            };
            window.show(ctx, |ui| {
                panel_style(ui);
                if matches!(
                    panel,
                    Panel::New | Panel::Rename | Panel::Delete | Panel::Clear | Panel::Menu
                ) {
                    ui.set_width(width);
                }
                match panel {
                    Panel::Search => self.search_overlay(ui, p),
                    Panel::Queue => self.queue_overlay(ui, art, p),
                    Panel::Eq => self.equalizer_overlay(ui, p),
                    Panel::Lyrics => self.lyrics_overlay(ui, art, p),
                    Panel::Poster => self.poster_overlay(ui),
                    Panel::New | Panel::Rename => self.name_overlay(ui, panel, p, newly_opened),
                    Panel::Delete => self.delete_overlay(ui, p),
                    Panel::Clear => {
                        ui.label("清空最近播放列表？听歌报告中的累计记录会保留。");
                        ui.add_space(12.0);
                        if self.confirm(ui, "清空记录", true) {
                            self.s.recent.clear();
                            self.changed();
                            self.panel = Panel::None;
                            self.notify("最近播放已清空");
                        }
                    }
                    Panel::Metadata => self.metadata_overlay(ui, art, p),
                    Panel::Menu => self.menu_overlay(ui, art, p),
                    Panel::None => {}
                }
            });
            if !open {
                self.panel = Panel::None;
            }
        }
        if panel == Panel::Poster && self.panel != Panel::Poster {
            self.poster = Default::default()
        }
        if self.floating {
            crate::effects::floating(
                ctx,
                &self.lyrics,
                self.lyric_time(),
                self.s.lyric_color,
                &mut self.floating,
            );
        }
        if self.panel != Panel::New || self.target.is_empty() {
            ctx.data_mut(|data| data.remove::<String>(pending_playlist_track()));
        }
        if let Some((since, text)) = self.toast.clone() {
            if since.elapsed() > Duration::from_secs(5) {
                self.toast = None;
            } else {
                Area::new(Id::new("music-toast"))
                    .order(Order::Tooltip)
                    .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -106.0))
                    .show(ctx, |ui| {
                        Frame::popup(ui.style())
                            .fill(p.dialog())
                            .stroke(Stroke::new(1.0f32, p.line))
                            .corner_radius(12)
                            .inner_margin(Margin::symmetric(18, 12))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(text).color(p.ink));
                                    if ui.small_button("×").clicked() {
                                        self.toast = None;
                                    }
                                });
                            });
                    });
            }
        }
    }

    pub fn query_input(&mut self, ui: &mut Ui, header: Option<(Rect, Color32)>) {
        let edit = TextEdit::singleline(&mut self.query)
            .id(Id::new("music-query"))
            .hint_text(
                RichText::new("搜歌曲、歌手、专辑、歌单或歌词")
                    .color(header.map_or_else(|| Palette::new(self.s.light).grey, |(_, ink)| ink)),
            )
            .char_limit(120);
        let response = if let Some((bounds, ink)) = header {
            ui.put(
                bounds,
                edit.frame(false)
                    .text_color(ink)
                    .font(FontId::proportional(16.))
                    .margin(vec2(2., 5.)),
            )
        } else {
            ui.add(
                edit.font(FontId::proportional(17.))
                    .desired_width(483.)
                    .margin(vec2(10., 9.)),
            )
        };
        if self.search_focus {
            response.request_focus();
            self.search_focus = false
        }
        if response.changed() {
            self.discovery.overlay_tab = 0;
            self.clear_network_search()
        }
        if response.lost_focus()
            && ui.input(|i| i.key_pressed(Key::Enter))
            && !self.query.trim().is_empty()
        {
            if ui.input(|i| i.modifiers.command || i.modifiers.ctrl) {
                self.network_search()
            } else {
                self.submit_overlay_search()
            }
        }
    }
    fn search_overlay(&mut self, ui: &mut Ui, p: Palette) {
        ui.spacing_mut().item_spacing = vec2(9., 11.);
        ui.horizontal(|ui| {
            if matches!(self.page, Page::Now | Page::Mv) {
                self.query_input(ui, None)
            } else {
                ui.label(RichText::new("搜索音乐").size(19.).strong().color(p.ink));
                ui.add_space(7.);
                ui.label(
                    RichText::new("回车搜曲库     ·     Ctrl + 回车搜网易云")
                        .size(14.)
                        .color(p.faint),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary(ui, "搜网易云").clicked() {
                    self.network_search()
                }
                if ui.button("搜曲库").clicked() && !self.query.trim().is_empty() {
                    self.submit_overlay_search()
                }
            });
        });
        ui.separator();
        if self.panel != Panel::Search {
            return;
        }
        let max_height = (ui.ctx().screen_rect().height() - 352.).clamp(210., 565.);
        if self.query.trim().is_empty() {
            ScrollArea::vertical()
                .id_salt("search-landing")
                .max_height(max_height)
                .show(ui, |ui| {
                    if !self.s.searches.is_empty() {
                        ui.horizontal(|ui| {
                            ui.strong("最近搜索");
                            if ui.small_button("清空").clicked() {
                                self.s.searches.clear();
                                self.changed()
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            for name in self.s.searches.clone() {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 1.;
                                    ui.spacing_mut().button_padding.x = 7.;
                                    if ui
                                        .button(art::shorten(&name, 11))
                                        .on_hover_text(&name)
                                        .clicked()
                                    {
                                        self.query = name.clone();
                                        self.submit_overlay_search()
                                    }
                                    if ui.small_button("×").on_hover_text("删除此条历史").clicked()
                                    {
                                        self.s.searches.retain(|q| q != &name);
                                        self.changed()
                                    }
                                });
                            }
                        });
                        ui.separator();
                    }
                    ui.horizontal(|ui| {
                        ui.strong("猜你喜欢");
                        if ui.small_button("换一批").clicked() {
                            self.discovery.guesses = self.discovery.guesses.wrapping_add(6)
                        }
                    });
                    let mut guesses = Vec::<String>::new();
                    for t in self
                        .s
                        .liked
                        .iter()
                        .chain(self.s.recent.iter())
                        .filter_map(|id| self.track(id))
                        .chain(self.s.tracks.iter().filter(|t| crate::online::online(t)))
                    {
                        let keyword = if guesses.len() % 2 == 0 {
                            &t.artist
                        } else {
                            &t.title
                        };
                        if !keyword.is_empty() && !guesses.contains(keyword) {
                            guesses.push(keyword.clone())
                        }
                        if guesses.len() > 40 {
                            break;
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        for name in guesses
                            .iter()
                            .cycle()
                            .skip(self.discovery.guesses % guesses.len().max(1))
                            .take(guesses.len().min(6))
                        {
                            if ui.button(art::shorten(name, 10)).clicked() {
                                self.query = name.to_owned();
                                self.search()
                            }
                        }
                    });
                    ui.separator();
                    self.trend_suggestions(ui, p);
                });
        } else {
            let res = self.results();
            let counts = res.counts();
            let mut chosen = self.discovery.overlay_tab;
            if chosen == 0 {
                chosen = (1..=6).find(|&i| counts[i] > 0).unwrap_or(1)
            }
            ui.horizontal_wrapped(|ui| {
                for (i, title) in ["单曲", "歌手", "专辑", "歌单", "歌词", "电台"]
                    .iter()
                    .enumerate()
                {
                    if ui
                        .selectable_label(chosen == i + 1, format!("{title}  {}", counts[i + 1]))
                        .clicked()
                    {
                        chosen = i + 1;
                        self.discovery.overlay_tab = chosen
                    }
                }
            });
            ui.separator();
            ScrollArea::vertical()
                .max_height(max_height - 60.)
                .id_salt(("match", chosen, &self.query.clone()))
                .show(ui, |ui| {
                    if counts[chosen] == 0 {
                        ui.add_space(20.);
                        ui.label(
                            RichText::new("当前曲库没有匹配项，可尝试在线搜索或更换关键词。")
                                .color(p.faint),
                        );
                        ui.add_space(30.);
                    }
                    match chosen {
                        2 | 3 => {
                            let groups = if chosen == 2 {
                                &res.artists
                            } else {
                                &res.albums
                            };
                            for group in groups.iter().take(8) {
                                if ui
                                    .selectable_label(
                                        false,
                                        format!("{}     ·     {} 首", group.title, group.ids.len()),
                                    )
                                    .clicked()
                                {
                                    self.remember_overlay_search();
                                    self.open_group(group.title.clone(), chosen == 2)
                                }
                            }
                        }
                        4 => {
                            for i in res.playlists.iter().take(8) {
                                let list = &self.s.playlists[*i];
                                if ui
                                    .selectable_label(
                                        false,
                                        format!("{}    ·    {} 首", list.name, list.ids.len()),
                                    )
                                    .clicked()
                                {
                                    self.remember_overlay_search();
                                    self.playlist = *i;
                                    self.go(Page::Playlist)
                                }
                            }
                        }
                        5 => {
                            for (id, at, line) in res.lines.iter().take(8) {
                                let Some(t) = self.track(id) else { continue };
                                let text = format!(
                                    "{}     {}     ·    {}",
                                    art::timestamp(*at),
                                    art::shorten(line, 22),
                                    art::shorten(&t.title, 12)
                                );
                                if ui.selectable_label(false, text).clicked() {
                                    self.remember_overlay_search();
                                    self.panel = Panel::None;
                                    self.list_at(vec![id.clone()], 0, *at)
                                }
                            }
                        }
                        _ => {
                            let songs = if chosen == 6 { &res.radio } else { &res.songs };
                            for id in songs.iter().take(8) {
                                let Some(t) = self.track(id).cloned() else {
                                    continue;
                                };
                                ui.horizontal(|ui| {
                                    if ui
                                        .selectable_label(
                                            self.s.current.as_ref() == Some(id),
                                            format!(
                                                "{}    ·    {}    /    {}",
                                                art::shorten(&t.title, 14),
                                                art::shorten(&t.artist, 10),
                                                art::shorten(&t.album, 12)
                                            ),
                                        )
                                        .clicked()
                                    {
                                        self.remember_overlay_search();
                                        self.panel = Panel::None;
                                        self.play(id, 0.);
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.small_button("•••").clicked() {
                                            self.target = id.clone();
                                            self.show(Panel::Menu)
                                        }
                                        ui.weak(self.source_label(&t));
                                    });
                                });
                            }
                        }
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("查看全部结果").clicked() {
                    self.search();
                    self.discovery.tab = chosen
                }
                ui.weak(self.discovery.coverage());
                if ui.button("清除关键词").clicked() {
                    self.query.clear();
                    self.clear_network_search();
                    self.search_focus = true
                }
            });
        }
    }

    fn trend_suggestions(&mut self, ui: &mut Ui, p: Palette) {
        let board = self.trending_chart();
        let online = board.is_some();
        let compared = board.is_some_and(|b| !b.previous.is_empty());
        let rising = board.map(|b| b.climbers()).unwrap_or_default();
        let songs = self.hot_tracks();
        let mut hottest: Vec<_> = songs
            .iter()
            .filter_map(|id| self.track(id))
            .filter(|t| t.popularity > 0)
            .map(|t| (t.id.clone(), t.popularity))
            .collect();
        hottest.sort_by_key(|(_, pop)| std::cmp::Reverse(*pop));
        hottest.truncate(2);
        ui.horizontal(|ui| {
            ui.strong(if online {
                "榜单热歌"
            } else {
                "华语精选"
            });
            if self.request.is_some() {
                ui.spinner();
            } else if ui.small_button("刷新榜单").clicked() {
                self.request_catalog(Some(0), true)
            }
            if online {
                ui.weak("热度来自网易云音乐");
            }
        });
        if let Some(e) = &self.playback.catalog_error {
            ui.colored_label(p.faint, e);
        }
        let now = chrono::Local::now().timestamp();
        ui.columns(2, |cols| {
            for (i, id) in songs.iter().enumerate() {
                let Some(t) = self.track(id).cloned() else {
                    continue;
                };
                let ui = &mut cols[i / 5];
                ui.horizontal(|ui| {
                    ui.colored_label(
                        if i < 3 { p.accent() } else { p.grey },
                        format!("{:02}", i + 1),
                    );
                    let label = format!(
                        "{}   ·   {}",
                        art::shorten(&t.title, if online { 8 } else { 9 }),
                        art::shorten(&t.artist, if online { 5 } else { 7 })
                    );
                    if ui
                        .selectable_label(false, label)
                        .on_hover_text(format!("{}  ·  {}", t.title, t.artist))
                        .clicked()
                    {
                        self.query = t.title;
                        self.search()
                    }
                    if online {
                        let new = !t.catalog_only
                            && (0..14 * 86400).contains(&now.saturating_sub(t.added));
                        let (badge, color) = if hottest.iter().any(|(hot, _)| hot == id) {
                            ("爆", p.accent())
                        } else if new {
                            ("NEW", p.accent())
                        } else {
                            ("HOT", p.faint)
                        };
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if t.popularity > 0 {
                                ui.label(
                                    RichText::new(t.popularity.to_string())
                                        .size(13.)
                                        .color(p.grey),
                                );
                            }
                            ui.label(RichText::new(badge).size(12.).color(color));
                        });
                    }
                });
            }
        });
        if online {
            ui.separator();
            ui.horizontal(|ui| {
                ui.strong("排名上升");
                ui.weak(if !compared {
                    "跨日刷新后会显示真实升幅，当前仅展示本期排名"
                } else if rising.is_empty() {
                    "与上次跨日记录相比，暂无上升的歌曲"
                } else {
                    "与上次跨日记录相比"
                });
            });
            ui.horizontal_wrapped(|ui| {
                for (id, rise) in rising {
                    if let Some(t) = self.track(&id) {
                        if ui
                            .button(format!("{}   ↑{rise}", art::shorten(&t.title, 7)))
                            .on_hover_text(&t.title)
                            .clicked()
                        {
                            self.query = t.title.clone();
                            self.search()
                        }
                    }
                }
            });
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new("继续探索").color(p.faint));
            if ui.button("发现音乐").clicked() {
                self.go(Page::Home)
            }
            if ui.button("每日推荐").clicked() {
                self.go(Page::Daily)
            }
            if ui.button("全部榜单").clicked() {
                self.go(Page::Charts)
            }
        });
    }
    fn remember_overlay_search(&mut self) {
        self.query = self.query.trim().to_string();
        if !self.s.private && !self.query.is_empty() {
            crate::model::front(&mut self.s.searches, &self.query, 16);
            self.changed();
        }
    }

    fn submit_overlay_search(&mut self) {
        let needle = self.query.trim().to_lowercase();
        if let Some(index) = self
            .s
            .playlists
            .iter()
            .position(|list| list.name.trim().to_lowercase() == needle && !needle.is_empty())
        {
            self.remember_overlay_search();
            self.playlist = index;
            self.go(Page::Playlist);
        } else {
            self.search();
        }
    }

    fn queue_overlay(&mut self, ui: &mut Ui, art: &Art, p: Palette) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.discovery.queue_tab, 0, "当前队列");
            ui.selectable_value(&mut self.discovery.queue_tab, 1, "已播放");
            ui.selectable_value(&mut self.discovery.queue_tab, 2, "最近播放");
            if self.discovery.queue_tab == 0
                && !self.s.queue.is_empty()
                && ui.button("清空队列").clicked()
            {
                self.s.queue.clear();
                self.reset_queue();
                self.notify("已清空队列，当前歌曲保持播放")
            }
        });
        ui.separator();
        if self.discovery.queue_tab != 0 {
            let past = self.discovery.queue_tab == 1;
            let ids = if past {
                let end = self
                    .s
                    .queue
                    .iter()
                    .position(|id| Some(id) == self.s.current.as_ref())
                    .unwrap_or(0);
                self.s.queue[..end]
                    .iter()
                    .rev()
                    .cloned()
                    .collect::<Vec<_>>()
            } else {
                self.s.recent.clone()
            };
            if ids.is_empty() {
                ui.weak("还没有播放记录");
            }
            ScrollArea::vertical()
                .id_salt(("played", past))
                .max_height(500.)
                .show_rows(ui, 46., ids.len(), |ui, rows| {
                    for i in rows {
                        let id = &ids[i];
                        let Some(t) = self.track(id).cloned() else {
                            continue;
                        };
                        ui.horizontal(|ui| {
                            ui.add(
                                Image::new(art.texture(&t))
                                    .fit_to_exact_size(vec2(42., 42.))
                                    .corner_radius(6),
                            );
                            if ui
                                .selectable_label(
                                    Some(id) == self.s.current.as_ref(),
                                    format!(
                                        "{}   ·   {}",
                                        art::shorten(&t.title, 12),
                                        art::shorten(&t.artist, 10)
                                    ),
                                )
                                .clicked()
                            {
                                self.play(id, 0.);
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("•••").clicked() {
                                    self.target = id.clone();
                                    self.panel = Panel::Menu
                                }
                                if ui.small_button("下一首").clicked() {
                                    self.enqueue(id, true)
                                }
                            });
                        });
                    }
                });
            return;
        }
        let count = self.s.queue.len();
        ui.label(
            RichText::new(format!("共 {count} 首　·　点击播放，拖动左侧手柄排序")).color(p.faint),
        );
        if count == 0 {
            ui.add_space(28.0);
            ui.label("队列为空，选择歌曲开始播放。");
            return;
        }
        let mut operation = None;
        ui.spacing_mut().item_spacing.y = 4.0;
        ScrollArea::vertical()
            .id_salt("playback-queue")
            .max_height(514.0)
            .show_rows(ui, 60.0, count, |ui, rows| {
                if DragAndDrop::has_payload_of_type::<QueueDrag>(ui.ctx()) {
                    if let Some(pointer) = ui.input(|input| input.pointer.hover_pos()) {
                        let clip = ui.clip_rect();
                        let nearby = pointer.x >= clip.left() - 16.0
                            && pointer.x <= clip.right() + 16.0
                            && pointer.y >= clip.top() - 30.0
                            && pointer.y <= clip.bottom() + 30.0;
                        let speed = if !nearby {
                            0.0
                        } else if pointer.y < clip.top() + 30.0 {
                            8.0
                        } else if pointer.y > clip.bottom() - 30.0 {
                            -8.0
                        } else {
                            0.0
                        };
                        if speed != 0.0 {
                            ui.scroll_with_delta(vec2(0.0, speed));
                            ui.ctx().request_repaint();
                        }
                    }
                }
                for index in rows {
                    let Some(id) = self.s.queue.get(index).cloned() else {
                        continue;
                    };
                    let track = self.track(&id).cloned();
                    ui.push_id(&id, |ui| {
                        let row = ui
                            .allocate_ui_with_layout(
                                vec2(ui.available_width(), 60.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.set_min_height(60.0);
                                    let (grip, handle) =
                                        ui.allocate_exact_size(vec2(22., 44.), Sense::drag());
                                    for x in [-3., 3.] {
                                        for y in [-6., 0., 6.] {
                                            ui.painter().circle_filled(
                                                grip.center() + vec2(x, y),
                                                1.4,
                                                if handle.hovered() { ACC } else { p.faint },
                                            );
                                        }
                                    }
                                    let handle = handle
                                        .on_hover_cursor(CursorIcon::Grab)
                                        .on_hover_text("拖动调整顺序");
                                    handle.dnd_set_drag_payload(QueueDrag { id: id.clone() });
                                    let Some(t) = track else {
                                        ui.label(RichText::new("歌曲记录已不可用").color(p.faint));
                                        if ui.small_button("移除").clicked() {
                                            operation = Some(QueueOperation::Remove(id.clone()));
                                        }
                                        return;
                                    };
                                    ui.add(
                                        Image::new(art.texture(&t))
                                            .fit_to_exact_size(vec2(42.0, 42.0))
                                            .corner_radius(7),
                                    );
                                    ui.vertical(|ui| {
                                        if ui
                                            .selectable_label(
                                                self.s.current.as_ref() == Some(&id),
                                                art::shorten(&t.title, 13),
                                            )
                                            .clicked()
                                        {
                                            self.play(&id, 0.0);
                                        }
                                        ui.label(
                                            RichText::new(art::shorten(&t.artist, 15))
                                                .size(12.0)
                                                .color(p.faint),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .small_button("•••")
                                            .on_hover_text("更多操作")
                                            .clicked()
                                        {
                                            self.target = id.clone();
                                            self.panel = Panel::Menu
                                        }
                                        if ui.small_button("×").on_hover_text("移出队列").clicked()
                                        {
                                            operation = Some(QueueOperation::Remove(id.clone()));
                                        }
                                        if ui
                                            .add_enabled(
                                                index + 1 < count,
                                                Button::new("↓").small(),
                                            )
                                            .on_hover_text("下移")
                                            .clicked()
                                        {
                                            operation = Some(QueueOperation::Move {
                                                id: id.clone(),
                                                before: index + 2,
                                            });
                                        }
                                        if ui
                                            .add_enabled(index > 0, Button::new("↑").small())
                                            .on_hover_text("上移")
                                            .clicked()
                                        {
                                            operation = Some(QueueOperation::Move {
                                                id: id.clone(),
                                                before: index - 1,
                                            });
                                        }
                                        ui.label(
                                            RichText::new(art::timestamp(t.duration))
                                                .size(12.0)
                                                .color(p.faint),
                                        );
                                    });
                                },
                            )
                            .response;
                        if let Some(payload) = row.dnd_hover_payload::<QueueDrag>() {
                            if payload.id != id {
                                let lower = ui
                                    .input(|input| input.pointer.hover_pos())
                                    .is_some_and(|point| point.y >= row.rect.center().y);
                                let y = if lower {
                                    row.rect.bottom()
                                } else {
                                    row.rect.top()
                                };
                                ui.painter().line_segment(
                                    [pos2(row.rect.left(), y), pos2(row.rect.right(), y)],
                                    Stroke::new(2.0f32, ACC),
                                );
                            }
                        }
                        if let Some(payload) = row.dnd_release_payload::<QueueDrag>() {
                            let lower = ui
                                .input(|input| input.pointer.hover_pos())
                                .is_some_and(|point| point.y >= row.rect.center().y);
                            if payload.id != id {
                                operation = Some(QueueOperation::Move {
                                    id: payload.id.clone(),
                                    before: index + usize::from(lower),
                                });
                            }
                        }
                    });
                }
            });
        if let Some(payload) = DragAndDrop::payload::<QueueDrag>(ui.ctx()) {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if let Some(pointer) = ui.input(|input| input.pointer.hover_pos()) {
                let title = self
                    .track(&payload.id)
                    .map(|track| art::shorten(&track.title, 14))
                    .unwrap_or_default();
                ui.ctx()
                    .layer_painter(LayerId::new(Order::Tooltip, Id::new("queue-drag-label")))
                    .text(
                        pointer + vec2(18.0, 12.0),
                        Align2::LEFT_TOP,
                        title,
                        FontId::proportional(15.0),
                        ACC,
                    );
            }
        }
        match operation {
            Some(QueueOperation::Remove(id)) => self.remove_queue_track(&id),
            Some(QueueOperation::Move { id, before }) => {
                if let Some(from) = self.s.queue.iter().position(|queued| queued == &id) {
                    let moved = self.s.queue.remove(from);
                    let destination = before
                        .saturating_sub(usize::from(from < before))
                        .min(self.s.queue.len());
                    self.s.queue.insert(destination, moved);
                    self.reset_queue();
                }
            }
            None => {}
        }
    }

    fn remove_queue_track(&mut self, id: &str) {
        let index = self
            .s
            .queue
            .iter()
            .position(|queued| queued == id)
            .unwrap_or(0);
        let was_current = self.s.current.as_deref() == Some(id);
        let was_playing = self.audio.playing();
        self.s.queue.retain(|queued| queued != id);
        self.reset_queue();
        if was_current {
            self.stop();
            let next = self
                .s
                .queue
                .get(if index < self.s.queue.len() { index } else { 0 })
                .cloned();
            self.s.current = next.clone();
            if let Some(next) = next {
                self.read_lyrics();
                if was_playing {
                    self.play(&next, 0.0);
                }
            } else {
                self.lyrics.clear();
            }
        }
    }

    fn equalizer_overlay(&mut self, ui: &mut Ui, p: Palette) {
        ui.label(RichText::new("五段音色调节，立即作用于当前播放。").color(p.faint));
        let before = self.s.eq;
        let enabled = self.s.eq_enabled;
        ui.checkbox(&mut self.s.eq_enabled, "启用均衡器");
        ui.horizontal(|ui| {
            for (name, gains) in crate::audio::EQ_PRESETS {
                if ui.selectable_label(self.s.eq == gains, name).clicked() {
                    self.s.eq = gains;
                    self.s.eq_enabled = true;
                }
            }
        });
        ui.add_space(14.0);
        ui.columns(5, |columns| {
            for (i, label) in ["60 Hz", "250 Hz", "1 kHz", "4 kHz", "12 kHz"]
                .iter()
                .enumerate()
            {
                columns[i].vertical_centered(|ui| {
                    ui.label(format!("{:+.1} dB", self.s.eq[i]));
                    ui.add(
                        Slider::new(&mut self.s.eq[i], -12.0..=12.0)
                            .step_by(0.5)
                            .vertical()
                            .show_value(false),
                    );
                    ui.label(*label);
                });
            }
        });
        if before != self.s.eq {
            self.s.eq_enabled = true
        }
        if before != self.s.eq || enabled != self.s.eq_enabled {
            self.audio.set_eq(if self.s.eq_enabled {
                self.s.eq
            } else {
                [0.; 5]
            });
            self.changed();
        }
        ui.separator();
        ui.strong("音效");
        ui.horizontal_wrapped(|ui| {
            for (i, name) in crate::audio::EFFECTS.iter().enumerate() {
                if ui.selectable_value(&mut self.s.effect, i, *name).changed() {
                    self.audio.set_effect(i);
                    self.changed()
                }
            }
        });
        ui.weak(
            [
                "保持原始声场",
                "混响与动态压缩",
                "削弱低频噪声，突出中频人声",
                "增强低频与鼓点",
                "立体声声像缓慢移动，建议佩戴耳机",
            ][self.s.effect],
        );
    }

    fn confirm(&mut self, ui: &mut Ui, label: &str, enabled: bool) -> bool {
        let mut confirmed = false;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                confirmed = ui.add_enabled(enabled, primary_button(label)).clicked();
                if ui.add_sized(vec2(88., 37.), Button::new("取消")).clicked() {
                    self.panel = Panel::None;
                }
            });
        });
        confirmed
    }

    fn name_overlay(&mut self, ui: &mut Ui, panel: Panel, p: Palette, focus: bool) {
        ui.label(if panel == Panel::New {
            "为歌单起一个名字"
        } else {
            "输入新的歌单名称"
        });
        let response = ui.add(
            TextEdit::singleline(&mut self.editing)
                .char_limit(80)
                .margin(vec2(12., 10.))
                .hint_text("歌单名称")
                .desired_width(f32::INFINITY),
        );
        if focus {
            response.request_focus();
        }
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let valid = !self.editing.trim().is_empty();
        ui.label(RichText::new("最多 80 个字符").size(12.0).color(p.faint));
        if panel == Panel::New {
            if let Some(id) = ui
                .ctx()
                .data(|data| data.get_temp::<String>(pending_playlist_track()))
            {
                if let Some(track) = self.track(&id).filter(|_| self.target == id) {
                    ui.label(
                        RichText::new(format!("创建后将加入《{}》", track.title)).color(p.faint),
                    );
                }
            }
        }
        let submit = if panel == Panel::New {
            "创建歌单"
        } else {
            "保存名称"
        };
        if self.confirm(ui, submit, valid) || enter && valid {
            let name = self.editing.trim().to_string();
            if panel == Panel::New {
                let pending = ui
                    .ctx()
                    .data(|data| data.get_temp::<String>(pending_playlist_track()));
                let ids = pending
                    .filter(|id| self.track(id).is_some() && self.target == *id)
                    .into_iter()
                    .collect();
                self.s.playlists.push(Playlist { name, ids });
                self.playlist = self.s.playlists.len() - 1;
                let populated = !self.s.playlists[self.playlist].ids.is_empty();
                ui.ctx()
                    .data_mut(|data| data.remove::<String>(pending_playlist_track()));
                self.go(Page::Playlist);
                self.notify(if populated {
                    "歌单已创建，歌曲已加入"
                } else {
                    "歌单已创建"
                });
            } else if let Some(list) = self.s.playlists.get_mut(self.playlist) {
                list.name = name;
                self.panel = Panel::None;
                self.notify("歌单已重命名");
            } else {
                self.panel = Panel::None;
                self.notify("歌单已不存在");
            }
            self.editing.clear();
            self.changed();
        }
    }

    fn delete_overlay(&mut self, ui: &mut Ui, p: Palette) {
        let Some(list) = self.s.playlists.get(self.playlist) else {
            ui.label("歌单已不存在。");
            return;
        };
        ui.label(format!("删除歌单「{}」？", list.name));
        ui.label(RichText::new("音乐文件与收藏记录会保留。").color(p.faint));
        ui.add_space(12.0);
        if self.confirm(ui, "删除歌单", true) {
            self.s.playlists.remove(self.playlist);
            self.playlist = self.playlist.saturating_sub(1);
            self.changed();
            self.go(Page::Home);
            self.notify("歌单已删除");
        }
    }

    fn metadata_overlay(&mut self, ui: &mut Ui, art: &Art, p: Palette) {
        let Some(t) = self.track(&self.target).cloned() else {
            ui.label("歌曲记录已不存在。");
            return;
        };
        ui.horizontal(|ui| {
            ui.add(
                Image::new(art.texture(&t))
                    .fit_to_exact_size(vec2(100.0, 100.0))
                    .corner_radius(12),
            );
            ui.vertical(|ui| {
                ui.label(RichText::new(&t.title).size(22.0).strong());
                ui.label(&t.artist);
                ui.label(RichText::new(&t.album).color(p.faint));
                if t.duration > 0.0 {
                    ui.label(RichText::new(art::timestamp(t.duration)).color(p.faint));
                }
            });
        });
        ui.separator();
        if t.missing {
            ui.strong("本地文件暂不可用");
            if let Some(path) = &t.path {
                ui.add(Label::new(path.to_string_lossy()).wrap());
            }
            ui.weak("重新连接原磁盘后可恢复，歌单和收藏会保留。");
            if primary(ui, "重新检查").clicked() {
                self.verify_files();
                self.panel = Panel::None
            }
            return;
        }
        let playable = self.resolve(&t.id).and_then(|id| self.track(&id)).cloned();
        if let Some(source) = playable {
            if let Some(path) = &source.path {
                ui.label(
                    RichText::new(if source.id == t.id {
                        "本地音乐"
                    } else {
                        "已匹配本地音频"
                    })
                    .strong(),
                );
                ui.add(Label::new(path.to_string_lossy()).wrap());
                ui.label(RichText::new("播放使用已导入的原始音频文件。").color(p.faint));
            } else if source.demo.is_some() {
                ui.label(RichText::new("应用试听曲目").strong());
                ui.label(RichText::new("该试听曲目已随应用提供，可直接播放。").color(p.faint));
            } else if source.id.starts_with("cnr-") {
                ui.label(RichText::new("CNR 直播频道").strong());
                ui.label(
                    RichText::new("节目内容以电台当前播出为准，直播时长持续更新。").color(p.faint),
                );
                ui.hyperlink_to("央广网", "https://www.cnr.cn/");
            }
            if primary(
                ui,
                if source.id.starts_with("cnr-") {
                    "收听直播"
                } else {
                    "播放歌曲"
                },
            )
            .clicked()
                && self.play(&t.id, 0.0)
            {
                self.panel = Panel::None;
            }
            return;
        }
        let failed = self
            .playback
            .failed
            .as_ref()
            .filter(|(id, _)| *id == t.id)
            .cloned();
        ui.strong(self.source_label(&t));
        if let Some((_, e)) = &failed {
            ui.label(RichText::new(e).color(p.faint));
        } else if self.playback.blocked(&t.id) {
            ui.weak(crate::online::RESTRICTED);
        } else {
            ui.weak("优先播放已导入的同版录音，在线播放取决于平台对当前用户的授权。");
        }
        ui.horizontal_wrapped(|ui| {
            if crate::online::online(&t)
                && primary(
                    ui,
                    if failed.is_some() || self.playback.blocked(&t.id) {
                        "重新验证音源"
                    } else {
                        "在线播放"
                    },
                )
                .clicked()
            {
                self.retry_track(&t.id)
            }
            if ui.button("导入本地音频").clicked() {
                self.pick(false)
            }
            if ui.button("查看歌词").clicked() {
                self.open_lyrics(Some(t.id.clone()))
            }
        });
        let query: String =
            url::form_urlencoded::byte_serialize(format!("{} {}", t.title, t.artist).as_bytes())
                .collect();
        ui.horizontal(|ui| {
            ui.hyperlink_to(
                "网易云音乐",
                format!("https://music.163.com/#/search/m/?s={query}&type=1"),
            );
            ui.hyperlink_to(
                "QQ 音乐",
                format!("https://y.qq.com/n/ryqq/search?w={query}"),
            );
        });
    }

    fn menu_overlay(&mut self, ui: &mut Ui, art: &Art, p: Palette) {
        let id = self.target.clone();
        let Some(t) = self.track(&id).cloned() else {
            ui.label("歌曲记录已不存在。");
            return;
        };
        ui.horizontal(|ui| {
            ui.add(
                Image::new(art.texture(&t))
                    .fit_to_exact_size(vec2(46.0, 46.0))
                    .corner_radius(7),
            );
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                ui.add(Label::new(RichText::new(&t.title).size(17.).strong()).truncate())
                    .on_hover_text(&t.title);
                ui.add(Label::new(RichText::new(&t.artist).color(p.faint)).truncate())
                    .on_hover_text(&t.artist);
            });
        });
        ui.separator();
        // Keep the nine common actions aligned even when the album is absent
        // or the like label changes. Extra file/playlist actions stay below.
        let width = (ui.available_width() - 2. * ui.spacing().item_spacing.x) / 3.;
        let action = |ui: &mut Ui, icon: &str, text: &str| {
            let primary = icon == "play";
            let tint = if primary { Color32::WHITE } else { p.grey };
            let image = art.button_icon(icon, tint);
            let mut button =
                Button::opt_image_and_text(image, Some(RichText::new(text).color(tint).into()))
                    .corner_radius(10);
            if primary {
                button = button.fill(PRIMARY_FILL).stroke(Stroke::NONE);
            }
            ui.add_sized(vec2(width, 42.), button)
                .on_hover_cursor(CursorIcon::PointingHand)
        };
        ui.horizontal(|ui| {
            if action(ui, "play", "立即播放").clicked() {
                self.panel = Panel::None;
                self.play(&id, 0.);
            }
            if action(ui, "play-next", "下一首播放").clicked() {
                self.enqueue(&id, true)
            }
            if action(ui, "list-add", "加入队列").clicked() {
                self.enqueue(&id, false)
            }
        });
        ui.horizontal(|ui| {
            if action(
                ui,
                "heart",
                if self.s.liked.contains(&id) {
                    "取消喜欢"
                } else {
                    "喜欢这首歌"
                },
            )
            .clicked()
            {
                self.like(&id);
                self.panel = Panel::None
            }
            if action(ui, "lyrics", "查看歌词").clicked() {
                self.open_lyrics(Some(id.clone()))
            }
            if action(ui, "image", "生成海报").clicked() {
                self.show_poster(&id)
            }
        });
        ui.horizontal(|ui| {
            if action(ui, "user", "歌手主页").clicked() {
                self.open_group(t.artist.clone(), true)
            }
            if ui
                .add_enabled_ui(!t.album.trim().is_empty(), |ui| {
                    action(ui, "disc", "查看专辑")
                })
                .inner
                .clicked()
            {
                self.open_group(t.album.clone(), false)
            }
            if action(ui, "wave", "频谱 MV").clicked()
                && (self.s.current.as_ref() == Some(&id) || self.play(&id, 0.))
            {
                self.go(Page::Mv)
            }
        });
        ui.separator();
        if self.page == Page::Home {
            ui.horizontal(|ui| {
                if ui.button("电台频道").clicked() {
                    self.go(Page::Radio)
                }
                if ui.button("排行榜").clicked() {
                    self.discovery.local_chart = 0;
                    self.request(Some(self.chart));
                    self.go(Page::Charts)
                }
                if ui.button("我的音乐库").clicked() {
                    self.go(Page::Library)
                }
            });
        }
        if crate::online::online(&t)
            && ui
                .button(if t.catalog_only {
                    "加入音乐库"
                } else {
                    "从音乐库移除"
                })
                .on_hover_text("仅管理在线曲目信息，保留歌单和收藏")
                .clicked()
        {
            self.set_library_membership(std::slice::from_ref(&id), t.catalog_only)
        }
        ui.collapsing("添加到歌单", |ui| {
            let names = self
                .s
                .playlists
                .iter()
                .map(|list| list.name.clone())
                .collect::<Vec<_>>();
            ScrollArea::vertical().max_height(170.).show(ui, |ui| {
                for (index, name) in names.iter().enumerate() {
                    let present = self.s.playlists[index].ids.contains(&id);
                    if ui
                        .selectable_label(
                            present,
                            if present {
                                format!("✓  {name}")
                            } else {
                                name.clone()
                            },
                        )
                        .clicked()
                    {
                        if !self.s.playlists[index].ids.contains(&id) {
                            self.s.playlists[index].ids.push(id.clone());
                            self.changed();
                        }
                        self.notify(format!("已加入「{name}」"));
                        self.panel = Panel::None;
                    }
                }
            });
            if ui.button("新建歌单…").clicked() {
                ui.ctx()
                    .data_mut(|data| data.insert_temp(pending_playlist_track(), id.clone()));
                self.editing.clear();
                self.panel = Panel::New;
            }
        });
        if self.page == Page::Playlist
            && self
                .s
                .playlists
                .get(self.playlist)
                .is_some_and(|list| list.ids.contains(&id))
            && ui.button("从当前歌单移除").clicked()
        {
            self.s.playlists[self.playlist]
                .ids
                .retain(|other| other != &id);
            self.changed();
            self.panel = Panel::None;
            self.notify("已从歌单移除");
        }
        if let Some(path) = &t.path {
            #[cfg(windows)]
            if ui.button("在文件夹中显示").clicked()
                && (!path.is_file()
                    || std::process::Command::new("explorer.exe")
                        .arg(format!("/select,{}", path.display()))
                        .spawn()
                        .is_err())
            {
                self.notify("找不到文件，请确认原文件位置")
            }
            if ui
                .button("移除本地记录")
                .on_hover_text("保留磁盘上的原始音乐文件")
                .clicked()
            {
                self.remove_queue_track(&id);
                self.s.lyrics_preferences.remove(&id);
                self.discovery.invalidate();
                self.s.tracks.retain(|other| other.id != id);
                self.reindex();
                self.s.queue.retain(|other| other != &id);
                self.s.liked.retain(|other| other != &id);
                self.s.recent.retain(|other| other != &id);
                for list in &mut self.s.playlists {
                    list.ids.retain(|other| other != &id);
                }
                self.changed();
                if self.s.current.is_some() {
                    self.read_lyrics();
                } else {
                    self.lyrics.clear();
                }
                self.panel = Panel::None;
                self.notify("本地记录已移除，原始文件已保留");
            }
        }
        if ui.button("歌曲信息").clicked() {
            self.panel = Panel::Metadata;
        }
    }

    fn lyrics_overlay(&mut self, ui: &mut Ui, art: &Art, p: Palette) {
        let id = self
            .lrc
            .view
            .as_ref()
            .map_or_else(|| self.current().id.clone(), |v| v.0.clone());
        let Some(t) = self.track(&id).cloned() else {
            self.panel = Panel::None;
            return;
        };
        let live = self.current().id == id;
        let sheet = self.lrc.view.as_ref().map_or(&self.lyrics, |v| &v.1);
        let (is_empty, demo) = (sheet.is_empty(), sheet.demo);
        let pending = self.lrc.pending(&id);
        let source = if pending {
            "正在查询版本…"
        } else if !is_empty {
            &sheet.source
        } else if t.id.starts_with("cnr-") {
            "直播不支持同步歌词"
        } else if self.s.private {
            "私密模式下仅手动匹配"
        } else if !self.s.auto_lyrics {
            "自动匹配已关闭"
        } else if !live {
            "浏览歌词 · 未切换播放"
        } else {
            "暂无同步歌词"
        };
        ui.horizontal(|ui| {
            ui.add(
                Image::new(art.texture(&t))
                    .fit_to_exact_size(vec2(58., 58.))
                    .corner_radius(7),
            );
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{}  ·  {}",
                        art::shorten(&t.title, 15),
                        art::shorten(&t.artist, 12)
                    ))
                    .size(18.)
                    .strong(),
                );
                ui.label(RichText::new(art::shorten(source, 35)).color(p.faint));
            });
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.lrc.searching, "手动匹配")
                .clicked()
            {
                self.lrc.searching = !self.lrc.searching;
                if self.lrc.searching && self.lrc.query.is_empty() {
                    self.lrc.query = crate::lyrics::query(&t)
                }
            }
            if ui.button("导入 LRC").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("LRC 歌词", &["lrc"])
                    .pick_file()
                {
                    self.attach_for(&id, path)
                }
            }
            if live && ui.selectable_label(self.floating, "桌面歌词").clicked() {
                self.floating = !self.floating
            }
            if ui.button("歌词海报").clicked() {
                self.show_poster(&id)
            }
            if !live && ui.button("播放这首").clicked() {
                self.play(&id, 0.);
            }
        });
        ui.separator();
        let height = (ui.ctx().screen_rect().height() - 464.).clamp(160., 422.);
        if self.lrc.searching {
            ui.horizontal(|ui| {
                let edit = ui.add(
                    TextEdit::singleline(&mut self.lrc.query)
                        .hint_text(RichText::new("歌名、歌手或版本").color(p.faint))
                        .char_limit(200)
                        .desired_width(458.)
                        .margin(vec2(8., 8.)),
                );
                if edit.changed() {
                    self.lrc.edit_query()
                }
                if (edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    || primary(ui, "搜索版本").clicked()
                {
                    self.find_lyrics(&id)
                }
            });
            ui.label(
                RichText::new(if self.lrc.message.is_empty() {
                    "从网易云音乐查找同步歌词，选定版本后才会替换现有歌词。"
                } else {
                    &self.lrc.message
                })
                .color(p.grey),
            );
            let mut choose = None;
            let list_height = (height - 90.).max(145.);
            ScrollArea::vertical()
                .max_height(list_height)
                .auto_shrink([false, false])
                .id_salt("lyric-versions")
                .show(ui, |ui| {
                    if self.lrc.matches.is_empty() {
                        ui.add_space(((list_height - 157.) * 0.46).max(0.));
                        ui.vertical_centered(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(54., 54.), Sense::hover());
                            let c = r.center();
                            ui.painter().circle_filled(c, 26., ACC.gamma_multiply(0.12));
                            if pending {
                                Spinner::new()
                                    .color(ACC)
                                    .size(24.)
                                    .paint_at(ui, r.shrink(14.));
                            } else {
                                art.icon(ui, "lyrics", c.x, c.y, 24., ACC);
                            }
                            let instruction = if pending {
                                "正在查找同步歌词"
                            } else if self.lrc.message.is_empty() {
                                "选择与录音一致的版本"
                            } else {
                                "可尝试只搜歌名，或导入本地 LRC"
                            };
                            ui.label(RichText::new(instruction).size(19.).color(p.ink));
                            let detail = if t.duration > 0. {
                                format!(
                                    "本曲时长 {}    ·    现场版与录音室版的时间轴可能不同",
                                    art::timestamp(t.duration)
                                )
                            } else {
                                "请核对歌手与专辑，现场版与录音室版的时间轴可能不同".to_owned()
                            };
                            ui.label(RichText::new(detail).size(14.).color(p.faint));
                        });
                    }
                    for (index, candidate) in self.lrc.matches.iter().enumerate() {
                        let label = format!(
                            "{}    {}   ·   {}    /    {}     {}",
                            index + 1,
                            art::shorten(&candidate.title, 11),
                            art::shorten(&candidate.artist, 9),
                            art::shorten(&candidate.album, 9),
                            art::timestamp(candidate.duration)
                        );
                        let response = ui.add_sized(
                            [ui.available_width(), 36.],
                            Button::new(label).frame(false),
                        );
                        if response
                            .on_hover_text(format!(
                                "{}  /  {}  /  {}",
                                candidate.title, candidate.artist, candidate.album
                            ))
                            .clicked()
                        {
                            choose = Some(candidate.clone())
                        }
                    }
                });
            if let Some(track) = choose {
                self.select_lyrics(&id, track)
            }
            if ui.button("返回歌词").clicked() {
                self.lrc.searching = false
            }
            return;
        }
        if is_empty {
            ui.add_space(36.);
            ui.vertical_centered(|ui| {
                if pending {
                    ui.spinner();
                }
                ui.label(
                    RichText::new(if pending {
                        "正在匹配同步歌词…"
                    } else {
                        "暂无同步歌词"
                    })
                    .size(22.)
                    .color(p.ink),
                );
                ui.label(
                    RichText::new(if self.lrc.message.is_empty() {
                        "可手动选择录音版本，或导入本地 LRC 文件"
                    } else {
                        &self.lrc.message
                    })
                    .color(p.faint),
                );
                if live && !pending && !t.id.starts_with("cnr-") && ui.button("重新匹配").clicked()
                {
                    self.retry_lyrics()
                }
            });
            ui.add_space(65.);
        } else {
            let at = live.then(|| self.lyric_time());
            let offset_seconds = self.offset_seconds(&id);
            let sheet = self.lrc.view.as_ref().map_or(&self.lyrics, |v| &v.1);
            let seek = ui
                .allocate_ui_with_layout(
                    vec2(ui.available_width(), height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        crate::effects::lyrics(
                            ui,
                            sheet,
                            at,
                            offset_seconds,
                            self.s.lyric_color,
                            0.,
                        )
                    },
                )
                .inner;
            if let Some(target) = seek {
                if live {
                    self.seek(target)
                } else {
                    self.list_at(vec![id.clone()], 0, target)
                }
            }
            ui.separator();
            let offset = crate::lyrics::pref(&self.s, &id).offset;
            let mut next = offset;
            ui.horizontal(|ui| {
                if ui.button("提前 0.5s").clicked() {
                    next -= 500
                }
                ui.label(RichText::new(format!("{:+.1} s", offset as f32 / 1000.)).color(p.grey));
                if ui.button("延后 0.5s").clicked() {
                    next += 500
                }
                if ui.small_button("归零").clicked() {
                    next = 0
                }
                if !demo && ui.button("解除关联").clicked() {
                    self.detach_lyrics(&id)
                }
            });
            if next != offset {
                self.s
                    .lyrics_preferences
                    .entry(id.clone())
                    .or_default()
                    .offset = next.clamp(-10000, 10000);
                self.discovery.invalidate();
                self.changed()
            }
        }
        ui.horizontal_wrapped(|ui| {
            let mut enabled = self.s.auto_lyrics;
            if ui
                .checkbox(&mut enabled, "自动匹配")
                .on_hover_text("仅在缺少歌词时查询录音版本，私密模式下暂停")
                .changed()
            {
                self.set_auto_lyrics(enabled)
            }
            ui.label(
                RichText::new("可滚动浏览，点击歌词跳转　·　微调仅对这首歌生效")
                    .size(13.)
                    .color(p.faint),
            );
        });
    }
}

fn panel_style(ui: &mut Ui) {
    let s = ui.style_mut();
    s.spacing.item_spacing = vec2(10., 12.);
    s.spacing.button_padding = vec2(12., 7.);
    s.spacing.interact_size.y = 32.;
    s.spacing.slider_width = 161.;
    for (style, size) in [
        (TextStyle::Button, 15.),
        (TextStyle::Body, 15.),
        (TextStyle::Small, 13.),
    ] {
        s.text_styles.insert(style, FontId::proportional(size));
    }
}
// White text needs a deeper coral fill than the small decorative accents.
const PRIMARY_FILL: Color32 = Color32::from_rgb(203, 61, 38);

pub(super) fn primary_button(text: &str) -> Button<'static> {
    Button::new(RichText::new(text).color(Color32::WHITE))
        .fill(PRIMARY_FILL)
        .stroke(Stroke::NONE)
        .corner_radius(9)
        .min_size(vec2(105., 37.))
}
fn primary(ui: &mut Ui, text: &str) -> Response {
    ui.add(primary_button(text))
        .on_hover_cursor(CursorIcon::PointingHand)
}

fn overlay_frame(ctx: &Context, p: Palette) -> Frame {
    Frame::window(&ctx.style())
        .fill(p.dialog())
        .stroke(Stroke::new(1.0f32, p.line))
        .corner_radius(16)
        .inner_margin(Margin::same(20))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32) -> f32 {
        let level = |c: Color32| {
            let rgb = Rgba::from(c);
            0.05 + 0.2126 * rgb.r() + 0.7152 * rgb.g() + 0.0722 * rgb.b()
        };
        let (a, b) = (level(a), level(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn popup_text_and_lyrics_stay_legible_on_both_palettes() {
        assert!(contrast(PRIMARY_FILL, Color32::WHITE) >= 4.5);
        for light in [true, false] {
            let p = Palette::new(light);
            assert!(contrast(p.panel, p.dialog()) < 1.2);
            for fg in [p.ink, p.grey, p.faint, p.accent()] {
                for bg in [p.dialog(), p.raised] {
                    assert!(contrast(fg, bg) >= 4.5);
                }
            }
            for color in [
                [255; 3],
                [0; 3],
                [125; 3],
                [113, 203, 187],
                [119, 175, 225],
                [255, 103, 78],
                [238, 198, 111],
            ] {
                let ink = crate::effects::lyric_ink(p, color);
                assert!(contrast(ink, p.raised) >= 4.5);
                assert!(contrast(ink, p.dialog()) >= 4.5);
            }
        }
    }
}

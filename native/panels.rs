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
        let dismissed = ctx
            .data(|data| data.get_temp::<bool>(Id::new("save-warning-dismissed")))
            .unwrap_or(false);
        let has_warning = warning.is_some() && !dismissed;
        if panel != Panel::None || has_warning {
            Area::new(Id::new("music-overlay-scrim"))
                .order(Order::Foreground)
                .fixed_pos(Pos2::ZERO)
                .show(ctx, |ui| {
                    let rect = ctx.screen_rect();
                    let response = ui.allocate_rect(rect, Sense::click());
                    ui.painter()
                        .rect_filled(rect, 0, Color32::from_black_alpha(150));
                    if response.clicked() && !has_warning {
                        self.panel = Panel::None;
                    }
                });
        }
        if has_warning {
            let mut open = true;
            Window::new("存档读取失败")
                .id(Id::new("save-warning"))
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(490.0)
                .resizable(false)
                .collapsible(false)
                .open(&mut open)
                .frame(overlay_frame(ctx, p))
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("原存档已保留，本次修改暂不保存。")
                            .size(17.0)
                            .strong()
                            .color(ACC),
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
                Panel::Search => ("搜索音乐", 640.0),
                Panel::Queue => ("播放队列", 570.0),
                Panel::Eq => ("均衡器", 500.0),
                Panel::Lyrics => ("歌词", 580.0),
                Panel::New => ("新建歌单", 400.0),
                Panel::Rename => ("重命名歌单", 400.0),
                Panel::Delete => ("删除歌单", 400.0),
                Panel::Clear => ("清空最近播放", 400.0),
                Panel::Metadata => ("歌曲信息", 530.0),
                Panel::Menu => ("歌曲操作", 390.0),
                Panel::None => ("", 400.0),
            };
            let mut open = true;
            let mut window = Window::new(title)
                .id(Id::new("music-panel"))
                .order(Order::Foreground)
                .default_width(width)
                .resizable(false)
                .collapsible(false)
                .open(&mut open)
                .frame(overlay_frame(ctx, p));
            window = if panel == Panel::Search {
                window.anchor(Align2::CENTER_TOP, vec2(0.0, 78.0))
            } else if matches!(panel, Panel::Queue | Panel::Lyrics) {
                window.anchor(Align2::RIGHT_CENTER, vec2(-28.0, -20.0))
            } else {
                window.anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0))
            };
            window.show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 12.0);
                match panel {
                    Panel::Search => self.search_overlay(ui, p),
                    Panel::Queue => self.queue_overlay(ui, art, p),
                    Panel::Eq => self.equalizer_overlay(ui, p),
                    Panel::Lyrics => self.lyrics_overlay(ui, art, p),
                    Panel::New | Panel::Rename => self.name_overlay(ui, panel, p, newly_opened),
                    Panel::Delete => self.delete_overlay(ui, p),
                    Panel::Clear => {
                        ui.label("清空最近播放列表？听歌报告中的累计记录会保留。");
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("取消").clicked() {
                                self.panel = Panel::None;
                            }
                            if primary(ui, "清空记录").clicked() {
                                self.s.recent.clear();
                                self.changed();
                                self.panel = Panel::None;
                                self.notify("最近播放已清空");
                            }
                        });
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
        if self.floating {
            crate::effects::floating(
                ctx,
                &self.lyrics,
                self.position(),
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
                            .fill(p.raised)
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

    fn search_overlay(&mut self, ui: &mut Ui, p: Palette) {
        let response = ui.add(
            TextEdit::singleline(&mut self.query)
                .hint_text("搜索歌曲、歌手、专辑或歌单")
                .font(FontId::proportional(19.0))
                .desired_width(f32::INFINITY)
                .margin(vec2(12.0, 12.0)),
        );
        if self.search_focus {
            response.request_focus();
            self.search_focus = false;
        }
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        ui.horizontal(|ui| {
            ui.label(RichText::new("在曲库中搜索，或从结果页查询在线目录。").color(p.faint));
            if primary(ui, "搜索").clicked() || enter {
                self.submit_overlay_search();
            }
        });
        if !self.s.searches.is_empty() {
            ui.separator();
            ui.horizontal(|ui| {
                ui.strong("最近搜索");
                if ui.small_button("清空").clicked() {
                    self.s.searches.clear();
                    self.changed();
                }
            });
            ui.horizontal_wrapped(|ui| {
                for query in self.s.searches.clone() {
                    if ui.button(&query).clicked() {
                        self.query = query;
                        self.submit_overlay_search();
                    }
                }
            });
        }
        ui.separator();
        ui.strong("试试这些");
        ui.horizontal_wrapped(|ui| {
            for query in [
                "郭顶",
                "陈粒",
                "朴树",
                "许巍",
                "毛不易",
                "房东的猫",
                "水星记",
                "平凡之路",
            ] {
                if ui.button(query).clicked() {
                    self.query = query.into();
                    self.search();
                }
            }
        });
        if !self.query.trim().is_empty() {
            let needle = self.query.trim().to_lowercase();
            let playlists = self
                .s
                .playlists
                .iter()
                .enumerate()
                .filter(|(_, list)| list.name.to_lowercase().contains(&needle))
                .take(8)
                .map(|(index, list)| (index, list.name.clone(), list.ids.len()))
                .collect::<Vec<_>>();
            if !playlists.is_empty() {
                ui.separator();
                ui.strong("歌单匹配");
                for (index, name, count) in playlists {
                    if ui.button(format!("{name}　·　{count} 首　›")).clicked() {
                        self.remember_overlay_search();
                        self.playlist = index;
                        self.go(Page::Playlist);
                    }
                }
            }
            let matching = self
                .s
                .tracks
                .iter()
                .filter(|t| {
                    format!("{} {} {}", t.title, t.artist, t.album)
                        .to_lowercase()
                        .contains(&needle)
                })
                .take(5)
                .cloned()
                .collect::<Vec<_>>();
            if !matching.is_empty() {
                ui.separator();
                ui.strong("曲库匹配");
                for t in matching {
                    if ui.button(format!("{}　·　{}", t.title, t.artist)).clicked() {
                        self.play(&t.id, 0.0);
                    }
                }
            }
        }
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
            .max_height(530.0)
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
                                    let handle = ui
                                        .add(
                                            Label::new(
                                                RichText::new("⋮⋮").size(17.0).color(p.faint),
                                            )
                                            .sense(Sense::drag()),
                                        )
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
        self.reset_queue();
    }

    fn equalizer_overlay(&mut self, ui: &mut Ui, p: Palette) {
        ui.label(RichText::new("五段音色调节，立即作用于当前播放。").color(p.faint));
        let before = self.s.eq;
        ui.horizontal(|ui| {
            for (name, gains) in [
                ("原声", [0.0; 5]),
                ("流行", [3.0, 1.0, 0.0, 2.0, 3.0]),
                ("摇滚", [5.0, 2.0, -2.0, 3.0, 4.0]),
                ("人声", [-2.0, 0.0, 3.0, 2.0, -1.0]),
                ("夜间", [-4.0, -1.0, 2.0, 0.0, -3.0]),
            ] {
                if ui.selectable_label(self.s.eq == gains, name).clicked() {
                    self.s.eq = gains;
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
                    ui.label(format!("{:+.0} dB", self.s.eq[i]));
                    ui.add(
                        Slider::new(&mut self.s.eq[i], -12.0..=12.0)
                            .vertical()
                            .show_value(false),
                    );
                    ui.label(*label);
                });
            }
        });
        if before != self.s.eq {
            self.audio.set_eq(self.s.eq);
            self.changed();
        }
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
        ui.horizontal(|ui| {
            if ui.button("取消").clicked() {
                self.panel = Panel::None;
            }
            if ui
                .add_enabled(
                    valid,
                    Button::new(if panel == Panel::New {
                        "创建歌单"
                    } else {
                        "保存名称"
                    })
                    .fill(ACC),
                )
                .clicked()
                || enter && valid
            {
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
        });
    }

    fn delete_overlay(&mut self, ui: &mut Ui, p: Palette) {
        let Some(list) = self.s.playlists.get(self.playlist) else {
            ui.label("歌单已不存在。");
            return;
        };
        ui.label(format!("删除歌单「{}」？", list.name));
        ui.label(RichText::new("音乐文件与收藏记录会保留。").color(p.faint));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button("取消").clicked() {
                self.panel = Panel::None;
            }
            if primary(ui, "删除歌单").clicked() {
                self.s.playlists.remove(self.playlist);
                self.playlist = self.playlist.saturating_sub(1);
                self.changed();
                self.go(Page::Home);
                self.notify("歌单已删除");
            }
        });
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
            {
                if self.play(&t.id, 0.0) {
                    self.panel = Panel::None;
                }
            }
            return;
        }
        ui.label("导入同名歌曲的本地音频后，声屿会自动匹配这条目录记录。");
        ui.label(RichText::new("也可以前往官方音乐网站查找该曲目。").color(p.faint));
        ui.add_space(6.0);
        if primary(ui, "导入本地音频").clicked() {
            self.pick(false);
        }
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
                ui.strong(&t.title);
                ui.label(RichText::new(&t.artist).color(p.faint));
            });
        });
        ui.separator();
        if ui
            .button(if self.s.liked.contains(&id) {
                "取消喜欢"
            } else {
                "喜欢这首歌"
            })
            .clicked()
        {
            self.like(&id);
            self.panel = Panel::None;
        }
        if ui.button("下一首播放").clicked() {
            if let Some(resolved) = self.resolve(&id) {
                if self.s.current.as_ref() != Some(&resolved) {
                    self.s.queue.retain(|queued| queued != &resolved);
                    let at = self
                        .s
                        .queue
                        .iter()
                        .position(|queued| Some(queued) == self.s.current.as_ref())
                        .map(|at| at + 1)
                        .unwrap_or(0);
                    self.s.queue.insert(at, resolved);
                    self.reset_queue();
                    self.notify("已设为下一首");
                }
                self.panel = Panel::None;
            } else {
                self.panel = Panel::Metadata;
            }
        }
        ui.collapsing("添加到歌单", |ui| {
            let names = self
                .s
                .playlists
                .iter()
                .map(|list| list.name.clone())
                .collect::<Vec<_>>();
            for (index, name) in names.iter().enumerate() {
                if ui.button(name).clicked() {
                    if !self.s.playlists[index].ids.contains(&id) {
                        self.s.playlists[index].ids.push(id.clone());
                        self.changed();
                    }
                    self.notify(format!("已加入「{name}」"));
                    self.panel = Panel::None;
                }
            }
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
        {
            if ui.button("从当前歌单移除").clicked() {
                self.s.playlists[self.playlist]
                    .ids
                    .retain(|other| other != &id);
                self.changed();
                self.panel = Panel::None;
                self.notify("已从歌单移除");
            }
        }
        if t.path.is_some() {
            if ui
                .button("移除本地记录")
                .on_hover_text("保留磁盘上的原始音乐文件")
                .clicked()
            {
                self.remove_queue_track(&id);
                self.s.tracks.retain(|other| other.id != id);
                self.reindex();
                self.s.queue.retain(|other| other != &id);
                self.s.liked.retain(|other| other != &id);
                self.s.recent.retain(|other| other != &id);
                for list in &mut self.s.playlists {
                    list.ids.retain(|other| other != &id);
                }
                self.reset_queue();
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
        let t = self.current().clone();
        ui.label(RichText::new(&t.title).size(21.0).strong());
        ui.label(RichText::new(&t.artist).color(p.faint));
        ui.horizontal_wrapped(|ui| {
            if ui.button("导入 LRC 歌词").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("LRC 歌词", &["lrc"])
                    .pick_file()
                {
                    self.attach(path);
                }
            }
            if ui.selectable_label(self.floating, "桌面歌词").clicked() {
                self.floating = !self.floating;
            }
            if !self.lyrics.is_empty() && ui.button("生成歌词海报").clicked() {
                let at = self.position();
                let text = self
                    .lyrics
                    .iter()
                    .rev()
                    .find(|(time, _)| *time <= at)
                    .or_else(|| self.lyrics.first())
                    .map(|(_, text)| text.clone())
                    .unwrap_or_default();
                match crate::effects::poster(ui.ctx(), art, &t, &text) {
                    Ok(()) => {}
                    Err(error) => self.notify(error),
                }
            }
        });
        ui.separator();
        if self.lyrics.is_empty() {
            ui.add_space(35.0);
            ui.label(RichText::new("暂无歌词").size(20.0).color(p.faint));
            ui.label("导入与当前歌曲匹配的 LRC 文件，即可同步显示。");
            ui.add_space(35.0);
        } else {
            let seek = ui
                .allocate_ui_with_layout(
                    vec2(ui.available_width(), 380.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        crate::effects::lyrics(
                            ui,
                            &self.lyrics,
                            self.position(),
                            self.s.lyric_color,
                        )
                    },
                )
                .inner;
            if let Some(time) = seek {
                self.seek(time);
            }
            ui.separator();
            if ui.small_button("解除歌词关联").clicked() {
                if let Some(track) = self.s.tracks.iter_mut().find(|track| track.id == t.id) {
                    track.lyrics = None;
                }
                self.lyrics.clear();
                self.changed();
                self.notify("歌词关联已解除，原文件已保留");
            }
        }
    }
}

fn primary(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        Button::new(RichText::new(text).color(Color32::WHITE))
            .fill(ACC)
            .corner_radius(8)
            .min_size(vec2(92.0, 34.0)),
    )
}

fn overlay_frame(ctx: &Context, p: Palette) -> Frame {
    Frame::window(&ctx.style())
        .fill(p.panel)
        .stroke(Stroke::new(1.0f32, p.line))
        .corner_radius(16)
        .inner_margin(Margin::same(20))
}

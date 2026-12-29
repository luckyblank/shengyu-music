//! Render and export a local lyric card. A superseded render is never exported.
use crate::{
    effects,
    library::Track,
    lyrics::Sheet,
    model::{Music, Panel},
};
use eframe::egui::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Default)]
pub struct Poster {
    track: Track,
    quotes: Vec<String>,
    index: usize,
    theme: usize,
    job: Option<Receiver<Result<image::RgbaImage, String>>>,
    error: Option<String>,
    image: Option<image::RgbaImage>,
    preview: Option<TextureHandle>,
    back: bool,
}
impl Poster {
    fn new(track: Track, sheet: &Sheet, at: f32, back: bool) -> Self {
        let index = sheet.current(at).unwrap_or(0);
        let quotes = sheet.iter().map(|(_, line)| line.clone()).collect();
        let mut out = Self {
            track,
            quotes,
            index,
            back,
            ..Self::default()
        };
        out.render();
        out
    }
    fn render(&mut self) {
        self.preview = None;
        self.image = None;
        self.error = None;
        let track = self.track.clone();
        let line = self.quotes.get(self.index).cloned().unwrap_or_default();
        let theme = self.theme;
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(effects::make_poster(&track, &line, theme));
        });
    }
    pub fn ready(&self) -> bool {
        self.job.is_none()
    }
    fn update(&mut self, ctx: &Context) {
        let Some(rx) = &self.job else { return };
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(45));
                return;
            }
            Err(TryRecvError::Disconnected) => Err("渲染失败，请重试".to_owned()),
            Ok(r) => r,
        };
        self.job = None;
        match result {
            Ok(img) => {
                self.preview =
                    Some(ctx.load_texture("poster", color_image(&img), TextureOptions::LINEAR));
                self.image = Some(img)
            }
            Err(e) => self.error = Some(e),
        }
    }
}
fn color_image(img: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}
impl Music {
    pub fn show_poster(&mut self, id: &str) {
        let Some(t) = self.track(id).cloned() else {
            return;
        };
        let back = self.panel == Panel::Lyrics;
        self.poster = if self.current().id == id {
            Poster::new(t, &self.lyrics, self.lyric_time(), back)
        } else {
            let sheet = self.read_sheet(&t);
            Poster::new(t, &sheet, 0., back)
        };
        self.panel = Panel::Poster
    }
    pub fn poster_overlay(&mut self, ui: &mut Ui) {
        let mut message = None;
        let poster = &mut self.poster;
        poster.update(ui.ctx());
        ui.horizontal_top(|ui| {
            let height = (ui.ctx().screen_rect().height() - 235.).clamp(300., 540.);
            let size = vec2(height * 1200. / 1640., height);
            if let Some(texture) = &poster.preview {
                ui.add(Image::new(texture).fit_to_exact_size(size).corner_radius(9));
            } else {
                ui.allocate_ui_with_layout(
                    size,
                    Layout::centered_and_justified(Direction::TopDown),
                    |ui| {
                        if let Some(error) = &poster.error {
                            ui.label(error);
                        } else {
                            ui.spinner();
                        }
                    },
                );
            }
            ui.add_space(14.);
            ui.vertical(|ui| {
                ui.set_width(297.);
                ui.add_space(10.);
                ui.label(RichText::new(&poster.track.title).size(22.).strong());
                ui.weak(&poster.track.artist);
                ui.add_space(5.);
                ui.strong("配色");
                let was = (poster.theme, poster.index);
                ui.horizontal_wrapped(|ui| {
                    for (i, name) in ["封面", "深海", "暖白", "酒红"].iter().enumerate() {
                        ui.selectable_value(&mut poster.theme, i, *name);
                    }
                });
                if !poster.quotes.is_empty() {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.strong(format!(
                            "歌词　{} / {}",
                            poster.index + 1,
                            poster.quotes.len()
                        ));
                        if ui.button("上一句").clicked() {
                            poster.index = poster
                                .index
                                .checked_sub(1)
                                .unwrap_or(poster.quotes.len() - 1)
                        }
                        if ui.button("下一句").clicked() {
                            poster.index = (poster.index + 1) % poster.quotes.len()
                        }
                    });
                    ScrollArea::vertical()
                        .max_height((height - 335.).max(62.))
                        .id_salt("poster-quote")
                        .show(ui, |ui| {
                            for (i, line) in poster.quotes.iter().enumerate() {
                                let selected = poster.index == i;
                                let r = ui.selectable_label(selected, line);
                                if selected && was.1 != poster.index {
                                    r.scroll_to_me(Some(Align::Center))
                                }
                                if r.clicked() {
                                    poster.index = i
                                }
                            }
                        });
                } else {
                    ui.weak("这首歌暂无歌词，可直接保存封面海报。");
                }
                if (poster.theme, poster.index) != was {
                    poster.render()
                }
                ui.separator();
                ui.weak("PNG   /   1200 × 1640");
                if let Some(img) = &poster.image {
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                Button::new(RichText::new("保存图片").color(Color32::WHITE))
                                    .fill(crate::art::ACC)
                                    .min_size(vec2(110., 34.)),
                            )
                            .clicked()
                        {
                            message = match effects::save_poster(&poster.track, img) {
                                Ok(true) => Some("海报已保存".to_owned()),
                                Err(e) => Some(e),
                                Ok(false) => None,
                            };
                        }
                        if ui.button("复制到剪贴板").clicked() {
                            ui.ctx().copy_image(color_image(img));
                            message = Some("已复制海报".into())
                        }
                    });
                } else if poster.error.is_some() && ui.button("重试").clicked() {
                    poster.render()
                }
                if poster.back && ui.button("返回歌词").clicked() {
                    self.panel = Panel::Lyrics
                }
            });
        });
        if let Some(m) = message {
            self.notify(m)
        }
    }
}

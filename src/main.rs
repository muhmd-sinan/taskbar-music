#![windows_subsystem = "windows"]

mod config;
mod marquee;
mod media;
mod placement;
mod taskbar;
mod tray;

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use media::Command;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;

const WIDGET_W: f32 = 300.0;
/// Narrowest it may shrink to when the taskbar is crowded.
const MIN_W: f32 = 220.0;
/// Side padding plus the three buttons.
const BUTTONS_W: f32 = 104.0;
/// Cover photo and the gap after it.
const COVER_W: f32 = 46.0;
const BTN: Vec2 = Vec2::new(28.0, 32.0);
const ART: f32 = 36.0;

fn main() -> eframe::Result<()> {
    // Startup plus a manual launch must not give two widgets. The mutex lives
    // until the process exits.
    unsafe {
        let _ = CreateMutexW(None, false, windows::core::w!("TaskbarMusicWidget"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false)
            .with_inner_size([WIDGET_W, 40.0])
            // Start parked far off-screen (not hidden): a hidden winit window
            // stops receiving update() ticks and can never re-show itself.
            .with_position([-10000.0, -10000.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Taskbar Music",
        options,
        Box::new(|cc| {
            load_fonts(&cc.egui_ctx);
            Ok(Box::new(App::new()))
        }),
    )
}

/// eframe is built without its bundled fonts, so without this no text renders.
/// Uses the Windows UI font, with Nirmala UI as a fallback for Indic scripts.
fn load_fonts(ctx: &egui::Context) {
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let mut fonts = egui::FontDefinitions::empty();
    for (name, file) in [
        ("regular", "segoeui.ttf"),
        ("semibold", "seguisb.ttf"),
        ("indic", "Nirmala.ttc"),
    ] {
        if let Ok(bytes) = std::fs::read(format!("{dir}\\Fonts\\{file}")) {
            fonts
                .font_data
                .insert(name.into(), egui::FontData::from_owned(bytes).into());
        }
    }
    for (family, names) in [
        (egui::FontFamily::Proportional, ["regular", "indic"]),
        (egui::FontFamily::Monospace, ["regular", "indic"]),
        (egui::FontFamily::Name("semibold".into()), ["semibold", "indic"]),
    ] {
        let list = names
            .iter()
            .filter(|n| fonts.font_data.contains_key(**n))
            .map(|n| n.to_string())
            .collect();
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);
}

struct App {
    shared: media::Shared,
    tx: std::sync::mpsc::Sender<Command>,
    cfg: config::Config,
    tray: std::sync::mpsc::Receiver<tray::Action>,
    buttons: taskbar::Buttons,
    title_line: marquee::Marquee,
    artist_line: marquee::Marquee,
    texture: Option<egui::TextureHandle>,
    last_art_gen: u64,
    last_frame: std::time::Instant,
    dragging: bool,
    /// Fraction of the track under the pointer while the progress bar is held.
    seek: Option<f32>,
    /// Window size and position last sent, and when.
    sent: (Option<Vec2>, Option<Pos2>, std::time::Instant),
}

impl App {
    fn new() -> Self {
        let (shared, tx) = media::spawn();
        let cfg = config::load();
        Self {
            shared,
            tx,
            tray: tray::spawn(&cfg),
            cfg,
            buttons: taskbar::watch_buttons(),
            title_line: Default::default(),
            artist_line: Default::default(),
            texture: None,
            last_art_gen: 0,
            last_frame: std::time::Instant::now(),
            dragging: false,
            seek: None,
            sent: (None, None, std::time::Instant::now()),
        }
    }
}

impl App {
    /// Seek bar with the time left on its right. Click or drag to seek.
    fn progress_bar(&mut self, ui: &mut egui::Ui, row: Rect, elapsed: f64, duration: f64) {
        let font = egui::FontId::proportional(11.5);
        let color = Color32::from_gray(190);
        // Reserve only what this track's longest label needs.
        let label_w = ui
            .painter()
            .layout_no_wrap(time_left(duration), font.clone(), color)
            .size()
            .x;
        let track = Rect::from_min_max(
            egui::pos2(row.left(), row.center().y - 1.5),
            egui::pos2(row.right() - label_w - 8.0, row.center().y + 1.5),
        );
        // Taller than the drawn track so it is easy to hit.
        let hit = ui.interact(
            track.expand2(Vec2::new(0.0, 6.0)),
            ui.id().with("seek"),
            Sense::click_and_drag(),
        );
        if let Some(p) = hit.interact_pointer_pos() {
            self.seek = Some(((p.x - track.left()) / track.width()).clamp(0.0, 1.0));
        }
        let fraction = self.seek.unwrap_or((elapsed / duration) as f32);
        let left = duration * (1.0 - fraction as f64);

        if hit.clicked() || hit.drag_stopped() {
            if let Some(f) = self.seek.take() {
                let seconds = duration * f as f64;
                let _ = self.tx.send(Command::Seek(seconds));
                // Show the new spot at once instead of waiting for the poll.
                let mut s = self.shared.lock().unwrap();
                s.position = seconds;
                s.sampled = Some(std::time::Instant::now());
            }
        }

        let p = ui.painter();
        p.rect_filled(track, 1.5, Color32::from_white_alpha(50));
        let x = track.left() + track.width() * fraction;
        let played = Rect::from_min_max(track.min, egui::pos2(x, track.bottom()));
        p.rect_filled(played, 1.5, Color32::WHITE);
        p.circle_filled(egui::pos2(x, track.center().y), 4.0, Color32::WHITE);
        // Center on the digits themselves so they line up with the track.
        let label = p.layout_no_wrap(time_left(left), font, color);
        let pos = egui::pos2(
            row.right() - label.size().x,
            track.center().y - label.mesh_bounds.center().y,
        );
        p.galley(pos, label, color);
    }
}

/// Preferred and minimum widget width for the parts that are shown.
fn widths(cfg: &config::Config) -> (f32, f32) {
    let cover = if cfg.show_cover { 0.0 } else { COVER_W };
    if cfg.show_title {
        (WIDGET_W - cover, MIN_W - cover)
    } else {
        let w = BUTTONS_W + COVER_W - cover;
        (w, w)
    }
}

fn time_left(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    format!("-{}:{:02}", s / 60, s % 60)
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4] // see-through: the taskbar is the background
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = std::time::Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.0, 0.1);
        self.last_frame = now;

        while let Ok(action) = self.tray.try_recv() {
            match action {
                tray::Action::Show {
                    cover,
                    title,
                    artist,
                } => {
                    self.cfg.show_cover = cover;
                    self.cfg.show_title = title;
                    self.cfg.show_artist = artist;
                    config::save(&self.cfg);
                }
                tray::Action::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }

        // --- snapshot shared media state ---
        let (has_session, title, artist, playing, new_art, elapsed, duration) = {
            let s = self.shared.lock().unwrap();
            let new_art = if s.art_generation != self.last_art_gen {
                self.last_art_gen = s.art_generation;
                s.art.clone()
            } else {
                None
            };
            (
                s.has_session,
                s.title.clone(),
                s.artist.clone(),
                s.playing,
                new_art,
                s.elapsed(),
                s.duration,
            )
        };

        if let Some(art) = new_art {
            let image = egui::ColorImage::from_rgba_unmultiplied([art.width, art.height], &art.rgba);
            self.texture = Some(ctx.load_texture("art", image, egui::TextureOptions::LINEAR));
        }

        // --- taskbar tracking + show/hide ---
        let bar = taskbar::query();
        // Viewport commands take egui points, the taskbar rect is in physical
        // pixels: divide by the display scale.
        let ppp = ctx.pixels_per_point();
        // (left, width) in physical pixels. A dragged position wins over the
        // automatic one; no free space at all means no widget.
        let spot = bar.and_then(|b| {
            let (want, min) = widths(&self.cfg);
            let want = (want * ppp).round() as i32;
            match self.cfg.offset_x {
                Some(x) => Some((b.left + (x * ppp).round() as i32, want)),
                None => placement::place(
                    (b.left, b.right),
                    &self.buttons.lock().unwrap(),
                    want,
                    (min * ppp).round() as i32,
                ),
            }
        });
        let show = bar.map(|b| b.visible).unwrap_or(false) && spot.is_some() && has_session;

        if show && !self.dragging {
            taskbar::keep_above(windows::core::w!("Taskbar Music"));
        }

        let size = match (bar, spot) {
            (Some(b), Some((_, width))) => {
                Some(Vec2::new(width as f32 / ppp, b.height as f32 / ppp))
            }
            _ => None,
        };
        let pos = match (bar, spot) {
            _ if self.dragging => None,
            (Some(b), Some((x, _))) if show => {
                Some(Pos2::new(x as f32 / ppp, b.top as f32 / ppp))
            }
            // Nothing to show: park off-screen. The window stays "visible" to
            // winit so update() keeps running and it can return instantly.
            _ => Some(Pos2::new(-10000.0, -10000.0)),
        };
        // Every viewport command makes egui repaint at once, so sending them each
        // frame spins a CPU core. Send on change, plus once a second in case
        // Windows moved the window.
        if (size, pos) != (self.sent.0, self.sent.1) || self.sent.2.elapsed().as_secs() >= 1 {
            if let Some(size) = size {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            }
            if let Some(pos) = pos {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
            }
            self.sent = (size, pos, now);
        }

        // --- UI ---
        let panel = egui::Frame::none().inner_margin(egui::Margin::symmetric(8.0, 0.0));

        let mut scrolling = false;
        egui::CentralPanel::default().frame(panel).show(ctx, |ui| {
            let h = ui.available_height();
            // The whole widget is the drag handle. Registered first, so the
            // buttons and progress bar on top of it take their own clicks.
            let resp = ui.interact(
                ui.max_rect(),
                ui.id().with("drag"),
                Sense::click_and_drag(),
            );
            // Double-click hands placement back to automatic.
            if resp.double_clicked() {
                self.cfg.offset_x = None;
                config::save(&self.cfg);
            }
            if resp.drag_started() {
                self.dragging = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if self.dragging && !resp.dragged() && ctx.input(|i| i.pointer.any_released()) {
                // Drag finished: store new offset vs. taskbar left.
                self.dragging = false;
                if let (Some(b), Some(outer)) = (bar, ctx.input(|i| i.viewport().outer_rect)) {
                    let ppp = ctx.pixels_per_point();
                    self.cfg.offset_x = Some(outer.left() - b.left as f32 / ppp);
                    config::save(&self.cfg);
                }
            }

            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;

                if self.cfg.show_cover {
                    let (art_rect, _) = ui.allocate_exact_size(Vec2::splat(ART), Sense::hover());
                    if let Some(tex) = &self.texture {
                        egui::Image::from_texture(tex)
                            .rounding(6.0)
                            .paint_at(ui, art_rect);
                    } else {
                        ui.painter()
                            .rect_filled(art_rect, 6.0, Color32::from_white_alpha(24));
                    }
                    ui.add_space(8.0);
                }

                // title over artist
                if self.cfg.show_title {
                    let text_w = (ui.available_width() - BTN.x * 3.0 - 12.0).max(40.0);
                    let (block, _) = ui.allocate_exact_size(Vec2::new(text_w, h), Sense::hover());
                    let row = |top: f32, height: f32| {
                        Rect::from_min_size(
                            egui::pos2(block.left(), top),
                            Vec2::new(text_w, height),
                        )
                    };
                    let mid = block.center().y;
                    // Hovering the widget swaps the artist for the progress bar;
                    // with the artist turned off the bar is always there.
                    let hovered = ctx.input(|i| i.pointer.hover_pos().is_some());
                    let progress = duration > 0.0
                        && (!self.cfg.show_artist || hovered || self.seek.is_some());
                    let second_row = progress || (self.cfg.show_artist && !artist.is_empty());
                    let title_row = if second_row {
                        row(mid - 17.0, 18.0)
                    } else {
                        row(mid - 9.0, 18.0)
                    };
                    scrolling |= self.title_line.paint(
                        ui.painter(),
                        title_row,
                        &title,
                        egui::FontId::new(13.5, egui::FontFamily::Name("semibold".into())),
                        Color32::WHITE,
                        dt,
                    );
                    if progress {
                        self.progress_bar(ui, row(mid + 1.0, 16.0), elapsed, duration);
                    } else if self.cfg.show_artist {
                        scrolling |= self.artist_line.paint(
                            ui.painter(),
                            row(mid + 1.0, 16.0),
                            &artist,
                            egui::FontId::proportional(12.0),
                            Color32::from_gray(170),
                            dt,
                        );
                    }
                    ui.add_space(8.0);
                }

                if icon_button(ui, Icon::Prev) {
                    let _ = self.tx.send(Command::Prev);
                }
                if icon_button(ui, if playing { Icon::Pause } else { Icon::Play }) {
                    let _ = self.tx.send(Command::PlayPause);
                }
                if icon_button(ui, Icon::Next) {
                    let _ = self.tx.send(Command::Next);
                }
            });
        });

        // 30 fps while text scrolls, otherwise 10 fps to follow media and taskbar.
        // egui subtracts one predicted frame from the delay, so add it back.
        let wait = if show && scrolling { 0.033 } else { 0.1 };
        let frame = ctx.input(|i| i.predicted_dt);
        ctx.request_repaint_after(std::time::Duration::from_secs_f32(wait + frame));
    }
}

#[derive(Clone, Copy)]
enum Icon {
    Prev,
    Play,
    Pause,
    Next,
}

fn icon_button(ui: &mut egui::Ui, icon: Icon) -> bool {
    let (rect, resp) = ui.allocate_exact_size(BTN, Sense::click());
    let color = Color32::from_gray(if resp.is_pointer_button_down_on() { 180 } else { 240 });
    let p = ui.painter_at(rect);
    if resp.hovered() {
        p.rect_filled(rect, 4.0, Color32::from_white_alpha(20));
    }
    let c = rect.center();
    let s = 6.0; // glyph half-extent

    match icon {
        Icon::Play => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x - s * 0.7, c.y - s),
                    egui::pos2(c.x - s * 0.7, c.y + s),
                    egui::pos2(c.x + s, c.y),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            let w = s * 0.5;
            p.rect_filled(
                Rect::from_min_max(egui::pos2(c.x - s, c.y - s), egui::pos2(c.x - s + w, c.y + s)),
                0.0,
                color,
            );
            p.rect_filled(
                Rect::from_min_max(egui::pos2(c.x + s - w, c.y - s), egui::pos2(c.x + s, c.y + s)),
                0.0,
                color,
            );
        }
        Icon::Prev => {
            let bar = s * 0.35;
            p.rect_filled(
                Rect::from_min_max(
                    egui::pos2(c.x - s, c.y - s),
                    egui::pos2(c.x - s + bar, c.y + s),
                ),
                0.0,
                color,
            );
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x + s, c.y - s),
                    egui::pos2(c.x + s, c.y + s),
                    egui::pos2(c.x - s + bar, c.y),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Next => {
            let bar = s * 0.35;
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x - s, c.y - s),
                    egui::pos2(c.x - s, c.y + s),
                    egui::pos2(c.x + s - bar, c.y),
                ],
                color,
                Stroke::NONE,
            ));
            p.rect_filled(
                Rect::from_min_max(
                    egui::pos2(c.x + s - bar, c.y - s),
                    egui::pos2(c.x + s, c.y + s),
                ),
                0.0,
                color,
            );
        }
    }

    resp.clicked()
}

#[cfg(test)]
mod tests {
    #[test]
    fn width_follows_shown_parts() {
        let mut cfg = super::config::Config::default();
        assert_eq!(super::widths(&cfg), (300.0, 220.0));
        cfg.show_title = false;
        assert_eq!(super::widths(&cfg), (150.0, 150.0));
        cfg.show_cover = false;
        assert_eq!(super::widths(&cfg), (104.0, 104.0));
    }

    #[test]
    fn old_config_shows_everything() {
        let cfg: super::config::Config = serde_json::from_str(r#"{"offset_x":5.0}"#).unwrap();
        assert!(cfg.show_cover && cfg.show_title && cfg.show_artist);
    }

    #[test]
    fn formats_time_left() {
        assert_eq!(super::time_left(133.4), "-2:13");
        assert_eq!(super::time_left(-1.0), "-0:00");
    }
}

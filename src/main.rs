#![windows_subsystem = "windows"]

mod config;
mod marquee;
mod media;
mod taskbar;

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use media::Command;

const WIDGET_W: f32 = 300.0;
const BTN: Vec2 = Vec2::new(28.0, 32.0);
const ART: f32 = 36.0;

fn main() -> eframe::Result<()> {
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
    title_line: marquee::Marquee,
    artist_line: marquee::Marquee,
    texture: Option<egui::TextureHandle>,
    last_art_gen: u64,
    last_frame: std::time::Instant,
    dragging: bool,
}

impl App {
    fn new() -> Self {
        let (shared, tx) = media::spawn();
        Self {
            shared,
            tx,
            cfg: config::load(),
            title_line: Default::default(),
            artist_line: Default::default(),
            texture: None,
            last_art_gen: 0,
            last_frame: std::time::Instant::now(),
            dragging: false,
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4] // see-through: the taskbar is the background
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = std::time::Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.0, 0.1);
        self.last_frame = now;

        // --- snapshot shared media state ---
        let (has_session, title, artist, playing, new_art) = {
            let s = self.shared.lock().unwrap();
            let new_art = if s.art_generation != self.last_art_gen {
                self.last_art_gen = s.art_generation;
                s.art.clone()
            } else {
                None
            };
            (s.has_session, s.title.clone(), s.artist.clone(), s.playing, new_art)
        };

        if let Some(art) = new_art {
            let image = egui::ColorImage::from_rgba_unmultiplied([art.width, art.height], &art.rgba);
            self.texture = Some(ctx.load_texture("art", image, egui::TextureOptions::LINEAR));
        }

        // --- taskbar tracking + show/hide ---
        let bar = taskbar::query();
        let show = bar.map(|b| b.visible).unwrap_or(false) && has_session;

        // Viewport commands take egui points, the taskbar rect is in physical
        // pixels: divide by the display scale.
        let ppp = ctx.pixels_per_point();
        if let Some(b) = bar {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                WIDGET_W,
                b.height as f32 / ppp,
            )));
        }

        if show && !self.dragging {
            taskbar::keep_above(windows::core::w!("Taskbar Music"));
            if let Some(b) = bar {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(Pos2::new(
                    b.left as f32 / ppp + self.cfg.offset_x,
                    b.top as f32 / ppp,
                )));
            }
        } else if !show && !self.dragging {
            // Nothing to show: park off-screen. The window stays "visible" to
            // winit so update() keeps running and it can return instantly.
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(Pos2::new(
                -10000.0, -10000.0,
            )));
        }

        // --- UI ---
        let panel = egui::Frame::none().inner_margin(egui::Margin::symmetric(8.0, 0.0));

        egui::CentralPanel::default().frame(panel).show(ctx, |ui| {
            let h = ui.available_height();
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;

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

                // title over artist; the block is also the drag handle
                let text_w = (ui.available_width() - BTN.x * 3.0 - 12.0).max(40.0);
                let (block, resp) =
                    ui.allocate_exact_size(Vec2::new(text_w, h), Sense::click_and_drag());
                let row = |top: f32, height: f32| {
                    Rect::from_min_size(egui::pos2(block.left(), top), Vec2::new(text_w, height))
                };
                let mid = block.center().y;
                let title_row = if artist.is_empty() {
                    row(mid - 9.0, 18.0)
                } else {
                    row(mid - 17.0, 18.0)
                };
                self.title_line.paint(
                    ui.painter(),
                    title_row,
                    &title,
                    egui::FontId::new(13.5, egui::FontFamily::Name("semibold".into())),
                    Color32::WHITE,
                    dt,
                );
                self.artist_line.paint(
                    ui.painter(),
                    row(mid + 1.0, 16.0),
                    &artist,
                    egui::FontId::proportional(12.0),
                    Color32::from_gray(170),
                    dt,
                );
                ui.add_space(8.0);

                if resp.drag_started() {
                    self.dragging = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if self.dragging && !resp.dragged() && ctx.input(|i| i.pointer.any_released()) {
                    // Drag finished: store new offset vs. taskbar left.
                    self.dragging = false;
                    if let (Some(b), Some(outer)) =
                        (bar, ctx.input(|i| i.viewport().outer_rect))
                    {
                        let ppp = ctx.pixels_per_point();
                        self.cfg.offset_x = outer.left() - b.left as f32 / ppp;
                        config::save(&self.cfg);
                    }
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

        // keep polling + marquee animating
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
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

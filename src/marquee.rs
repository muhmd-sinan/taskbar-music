use eframe::egui::{self, Color32, FontId, Painter, Rect};

/// A single line of text that scrolls only when it is wider than its row.
/// `paint` returns whether it is scrolling.
#[derive(Default)]
pub struct Marquee {
    time: f32,
    last_text: String,
}

const SPEED: f32 = 30.0; // points per second
const GAP: f32 = 40.0;
const HOLD: f32 = 2.0; // seconds at rest before each pass

impl Marquee {
    pub fn paint(
        &mut self,
        painter: &Painter,
        row: Rect,
        text: &str,
        font: FontId,
        color: Color32,
        dt: f32,
    ) -> bool {
        if text != self.last_text {
            self.time = 0.0;
            self.last_text = text.to_string();
        }

        let painter = painter.with_clip_rect(row);
        let galley = painter.layout_no_wrap(text.to_string(), font, color);
        let y = row.center().y - galley.size().y / 2.0;

        if galley.size().x <= row.width() {
            painter.galley(egui::pos2(row.left(), y), galley, color);
            return false;
        }

        let period = galley.size().x + GAP;
        self.time = (self.time + dt) % (HOLD + period / SPEED);
        let x = row.left() - (self.time - HOLD).max(0.0) * SPEED;
        painter.galley(egui::pos2(x, y), galley.clone(), color);
        painter.galley(egui::pos2(x + period, y), galley, color);
        true
    }
}

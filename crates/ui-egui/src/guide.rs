//! Guided walkthrough overlay: a caption saying which step an automation client is on, and a
//! drawn pointer that follows its synthetic pointer input.
//!
//! A client that builds an edit through the control channel (`ui.click`, `ui.drag`) is invisible
//! to a person watching: the OS cursor does not move and nothing says what is happening. With
//! `ui.set {"guide": {"title", "text", "step", "total", "pointer"}}` the window shows the step in
//! a banner and, when `pointer` is true, an arrow where the synthetic pointer is, with a ring
//! while its button is down. `ui.set {"guide": null}` removes both. The caption text is the
//! client's own, already in the viewer's language; it is not looked up in the catalogs.

use egui::{Align2, Color32, Context, Id, LayerId, Order, Pos2, Rect, Shape, Stroke, pos2, vec2};

use crate::theme::Tokens;

/// How long the pointer stays after its last synthetic event, and how much of that is the fade.
const POINTER_LINGER: f64 = 2.5;
const POINTER_FADE: f64 = 0.6;

/// One step of a walkthrough, as set by `ui.set {"guide": …}` and read back in `ui.inspect`.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Guide {
    /// What is being made, shown above the step text ("The Falcon's Way Home").
    pub title: String,
    /// What this step does ("Placing shot 3 on the timeline").
    pub text: String,
    /// This step's number, from 1; 0 hides the counter.
    pub step: u32,
    /// How many steps there are; 0 hides the counter.
    pub total: u32,
    /// Draw a pointer where synthetic pointer input happens.
    pub pointer: bool,
}

/// The synthetic pointer as last seen: where, whether its button is down, and when.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pointer {
    pos: Pos2,
    pressed: bool,
    at: f64,
}

/// The overlay's state: the step being shown and the synthetic pointer to draw.
#[derive(Debug, Default)]
pub struct State {
    pub guide: Option<Guide>,
    pointer: Option<Pointer>,
}

impl State {
    /// Follow one batch of synthetic input handed to egui at time `now` (seconds).
    pub(crate) fn note_input(&mut self, events: &[egui::Event], now: f64) {
        for event in events {
            match event {
                egui::Event::PointerMoved(pos) => {
                    let pressed = self.pointer.is_some_and(|p| p.pressed);
                    self.pointer = Some(Pointer { pos: *pos, pressed, at: now });
                }
                egui::Event::PointerButton { pos, pressed, button: egui::PointerButton::Primary | egui::PointerButton::Secondary, .. } => {
                    self.pointer = Some(Pointer { pos: *pos, pressed: *pressed, at: now });
                }
                _ => {}
            }
        }
    }

    /// The pointer to draw at `now` and how opaque (0 to 1), when the guide asks for one.
    fn visible_pointer(&self, now: f64) -> Option<(Pointer, f32)> {
        let pointer = self.pointer.filter(|_| self.guide.as_ref().is_some_and(|g| g.pointer))?;
        let left = POINTER_LINGER - (now - pointer.at);
        (left > 0.0 || pointer.pressed).then(|| (pointer, if pointer.pressed { 1.0 } else { (left / POINTER_FADE).clamp(0.0, 1.0) as f32 }))
    }
}

fn fade(color: Color32, opacity: f32) -> Color32 {
    color.gamma_multiply(opacity)
}

/// An arrow with its tip at `tip`, and a ring around the tip while the button is down.
fn paint_pointer(painter: &egui::Painter, t: &Tokens, pointer: Pointer, opacity: f32) {
    let tip = pointer.pos;
    let outline = [(0.0, 0.0), (0.0, 22.0), (5.5, 17.0), (9.5, 26.0), (13.0, 24.5), (9.0, 15.5), (16.0, 15.5)];
    let points: Vec<Pos2> = outline.iter().map(|(x, y)| tip + vec2(*x, *y)).collect();
    if pointer.pressed {
        painter.circle_stroke(tip, 15.0, Stroke::new(3.0, fade(t.accent, opacity)));
    }
    // a concave outline: fill it as two convex pieces (the head and the tail)
    let head = vec![points[0], points[1], points[2], points[5], points[6]];
    let tail = vec![points[2], points[3], points[4], points[5]];
    for piece in [head, tail] {
        painter.add(Shape::convex_polygon(piece, fade(t.text, opacity), Stroke::NONE));
    }
    painter.add(Shape::closed_line(points, Stroke::new(1.5, fade(t.app_bg, opacity))));
}

/// The step banner, top centre under the header, clear of the timeline where the work happens.
/// Returns its rectangle.
fn paint_banner(painter: &egui::Painter, t: &Tokens, guide: &Guide, screen: Rect, rtl: bool) -> Rect {
    let counter = if guide.step > 0 && guide.total > 0 { format!("{} / {}", guide.step, guide.total) } else { String::new() };
    let width = (screen.width() - 80.0).clamp(160.0, 760.0);
    let pad = vec2(18.0, 12.0);
    let chip = if counter.is_empty() { None } else { Some(painter.layout_no_wrap(counter, Tokens::ui(13.0), t.text)) };
    let chip_w = chip.as_ref().map_or(0.0, |g| g.size().x + 20.0 + 14.0);
    let wrap = width - pad.x * 2.0 - chip_w;
    let title = (!guide.title.is_empty()).then(|| painter.layout(guide.title.clone(), Tokens::ui(12.0), t.text_dim, wrap));
    let text = painter.layout(guide.text.clone(), Tokens::ui(17.0), t.text, wrap);
    let title_h = title.as_ref().map_or(0.0, |g| g.size().y + 3.0);
    let height = (title_h + text.size().y).max(26.0) + pad.y * 2.0;
    let rect = Rect::from_center_size(pos2(screen.center().x, screen.min.y + 58.0 + height / 2.0), vec2(width, height));
    painter.rect_filled(rect.expand(1.0), 12.0, t.accent);
    painter.rect_filled(rect, 11.0, t.header_bg);
    let m = crate::rtl::Mirror::new(rect, rtl);
    if let Some(chip) = chip {
        let size = chip.size() + vec2(20.0, 8.0);
        let pill = m.rect(Rect::from_min_size(pos2(rect.min.x + pad.x, rect.center().y - size.y / 2.0), size));
        painter.rect_filled(pill, size.y / 2.0, t.pill_active_bg);
        painter.galley(pill.center() - chip.size() / 2.0, chip, t.text);
    }
    // each line starts at the reading side: after the counter, left to right or right to left
    let lines = m.rect(Rect::from_min_max(pos2(rect.min.x + pad.x + chip_w, rect.min.y + pad.y), pos2(rect.max.x - pad.x, rect.max.y - pad.y)));
    let (anchor, x) = if rtl { (Align2::RIGHT_TOP, lines.max.x) } else { (Align2::LEFT_TOP, lines.min.x) };
    let mut y = lines.min.y + ((lines.height() - title_h - text.size().y) / 2.0).max(0.0);
    for (galley, color) in title.map(|g| (g, t.text_dim)).into_iter().chain(std::iter::once((text, t.text))) {
        let h = galley.size().y;
        painter.galley(anchor.anchor_size(pos2(x, y), galley.size()).min, galley, color);
        y += h + 3.0;
    }
    rect
}

/// Draw the guide over everything else. Returns the banner's rectangle and text, for the
/// automation registry.
pub(crate) fn paint(ctx: &Context, state: &State, t: &Tokens, rtl: bool) -> Option<(Rect, String)> {
    let guide = state.guide.as_ref()?;
    let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("filmcraft-guide")));
    let banner = (!guide.text.is_empty() || !guide.title.is_empty()).then(|| paint_banner(&painter, t, guide, ctx.content_rect(), rtl));
    let now = ctx.input(|i| i.time);
    if let Some((pointer, opacity)) = state.visible_pointer(now) {
        paint_pointer(&painter, t, pointer, opacity);
        ctx.request_repaint(); // the fade, and the next step of a drag
    }
    banner.map(|rect| (rect, guide.text.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(x: f32, y: f32) -> egui::Event {
        egui::Event::PointerMoved(pos2(x, y))
    }

    fn button(x: f32, y: f32, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos: pos2(x, y), button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
    }

    /// The drawn pointer follows a synthetic drag, stays pressed between press and release, fades
    /// out afterwards, and is drawn only while a guide asks for it.
    #[test]
    fn the_pointer_follows_a_drag_and_shows_only_when_the_guide_asks() {
        let mut state = State::default();
        state.note_input(&[moved(10.0, 10.0), button(10.0, 10.0, true)], 1.0);
        state.note_input(&[moved(60.0, 40.0)], 1.1);
        assert_eq!(state.visible_pointer(1.1), None, "no guide, no pointer");

        state.guide = Some(Guide { pointer: true, ..Guide::default() });
        let (during, opacity) = state.visible_pointer(1.1 + POINTER_LINGER * 4.0).expect("a held button keeps the pointer");
        assert!(during.pressed && during.pos == pos2(60.0, 40.0) && opacity >= 1.0);

        state.note_input(&[button(60.0, 40.0, false)], 2.0);
        let (after, solid) = state.visible_pointer(2.1).expect("still there just after release");
        assert!(!after.pressed);
        let (_, fading) = state.visible_pointer(2.0 + POINTER_LINGER - POINTER_FADE / 2.0).expect("fading");
        assert!(fading < solid);
        assert_eq!(state.visible_pointer(2.0 + POINTER_LINGER + 0.1), None);

        state.guide = Some(Guide { pointer: false, ..Guide::default() });
        state.note_input(&[moved(5.0, 5.0)], 9.0);
        assert_eq!(state.visible_pointer(9.0), None, "a caption-only guide draws no pointer");
    }
}

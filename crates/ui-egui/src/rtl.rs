//! Right-to-left scripts (Arabic, Hebrew) in the interface: fallback fonts and reading order.
//!
//! Fonts: like [`crate::cjk`], the craft-fonts faces for these scripts (`Arab`, `Hebr`) become the
//! last fallbacks of every UI font family. A build without them looks up one installed face per
//! script once (Noto Sans Arabic, SF Arabic, Segoe UI…) and reuses it across theme changes.
//!
//! Reading order: the egui 0.37 fork performs UAX #9 shaping, run ordering and bracket mirroring.
//! [`Lines`] lays out document text (captions) with one logical `LayoutJob` and
//! `TextDirection::Auto`, so the text engine produces visual order itself. Keeping the old
//! word-by-word reversal would reverse Arabic/Hebrew twice. Text being edited keeps egui's logical
//! order: `TextEdit` maps the caret by character index.

use std::sync::{Arc, OnceLock};

use egui::epaint::text::{LayoutJob, TextDirection, TextFormat};
use egui::{Align, Color32, FontData, FontDefinitions, FontId, Galley, Painter, Rect, Vec2, pos2};
use filmcraft_text::fonts::{CraftFont, Face};
use unicode_bidi::{BidiClass, BidiInfo, bidi_class};

/// A right-to-left script: its ISO 15924 code (as in the craft-fonts manifest), letters a face
/// must cover, and installed families to prefer, best first.
struct Script {
    code: &'static str,
    sample: &'static str,
    preferred: &'static [&'static str],
}

const SCRIPTS: &[Script] = &[
    Script {
        code: "Arab",
        sample: "ابتثجحخدذرزسشصضطظعغفقكلمنهويءآأؤإئةى،؟",
        preferred: &[
            "Noto Sans Arabic UI",
            "Noto Sans Arabic",
            "SF Arabic",
            "Geeza Pro",
            "Segoe UI",
            "Noto Naskh Arabic UI",
            "Noto Naskh Arabic",
            "Tahoma",
            "Arial",
            "DejaVu Sans",
        ],
    },
    Script {
        code: "Hebr",
        sample: "אבגדהוזחטיכךלמםנןסעפףצץקרשת",
        preferred: &["Noto Sans Hebrew", "SF Hebrew", "Arial Hebrew", "Segoe UI", "Arial", "Tahoma", "DejaVu Sans"],
    },
];

/// The craft-fonts faces for right-to-left scripts (empty unless built with `CRAFT_FONTS_DIR`).
pub(crate) fn craft_fonts() -> impl Iterator<Item = &'static CraftFont> {
    filmcraft_text::fonts::CRAFT_FONTS.iter().filter(|f| f.scripts.iter().any(|s| SCRIPTS.iter().any(|x| x.code == *s)))
}

/// Installed faces for the scripts craft-fonts does not cover, looked up once per process (native
/// builds only). A face that covers several scripts (Segoe UI) is added once.
fn system_fonts() -> &'static [(String, Arc<FontData>)] {
    static FONTS: OnceLock<Vec<(String, Arc<FontData>)>> = OnceLock::new();
    FONTS.get_or_init(|| {
        if cfg!(target_arch = "wasm32") {
            return Vec::new();
        }
        let missing: Vec<&Script> = SCRIPTS.iter().filter(|s| !craft_fonts().any(|f| f.scripts.contains(&s.code))).collect();
        if missing.is_empty() {
            return Vec::new();
        }
        filmcraft_text::fonts::scan_system();
        let faces: Vec<_> = filmcraft_text::fonts::all_faces().into_iter().filter(|f| f.info.origin == "system" && !f.info.italic).collect();
        let by_weight = |f: &&Arc<Face>| f.info.weight.abs_diff(400);
        let mut chosen: Vec<&Arc<Face>> = Vec::new();
        let mut out = Vec::new();
        for s in missing {
            if chosen.iter().any(|f| f.covers_text(s.sample)) {
                continue;
            }
            let covers = |f: &&Arc<Face>| f.covers_text(s.sample);
            let preferred =
                s.preferred.iter().find_map(|name| faces.iter().filter(|f| f.info.family.eq_ignore_ascii_case(name)).filter(covers).min_by_key(by_weight));
            let Some(face) = preferred.or_else(|| faces.iter().filter(covers).min_by_key(by_weight)) else {
                continue;
            };
            let Some(data) = face.data() else {
                continue;
            };
            let font = FontData::from_blob(Arc::new(data), face.info.index);
            out.push((format!("system-{}", s.code.to_lowercase()), Arc::new(font)));
            chosen.push(face);
        }
        out
    })
}

/// Append the right-to-left faces (craft-fonts, else installed ones) after the other fallbacks of
/// every font family. Their letters are in no other UI font, so their place among the fallbacks
/// does not matter, and Latin text keeps the interface fonts. Installed faces come last, after
/// the craft-fonts faces: one may be a broad face (DejaVu Sans, Segoe UI) that should not take
/// symbols the craft-fonts faces draw.
pub(crate) fn install(fonts: &mut FontDefinitions) {
    let mut names = Vec::new();
    for f in craft_fonts() {
        let name = format!("craft:{} {}", f.family, f.style);
        fonts.font_data.insert(name.clone(), Arc::new(FontData::from_static(f.bytes)));
        names.push(name);
    }
    for (name, font) in system_fonts() {
        fonts.font_data.insert(name.clone(), font.clone());
        names.push(name.clone());
    }
    for stack in fonts.families.values_mut() {
        for name in &names {
            if !stack.contains(name) {
                stack.push(name.clone());
            }
        }
    }
}

/// Whether [`install`] has a face that draws Arabic (craft-fonts, else an installed one). The
/// Arabic interface languages need one.
pub(crate) fn arabic_available() -> bool {
    let Some(arabic) = SCRIPTS.iter().find(|s| s.code == "Arab") else {
        return false;
    };
    craft_fonts().any(|f| f.scripts.contains(&arabic.code)) || system_fonts().iter().any(|(name, _)| *name == format!("system-{}", arabic.code.to_lowercase()))
}

/// Whether the interface is laid out right to left (the language being drawn is Arabic).
pub(crate) fn interface() -> bool {
    crate::i18n::current().is_rtl()
}

/// Panels whose content is laid out along time, or mirrors hardware (mixer strips, meters, scopes,
/// colour wheels and curves): they read left to right in every language, as timecode does, so a
/// right-to-left interface moves them in the dock but does not reflow what is inside them.
pub(crate) fn keeps_left_to_right(panel: crate::dock::PanelKind) -> bool {
    use crate::dock::PanelKind as P;
    matches!(
        panel,
        P::Timeline
            | P::Program
            | P::Source
            | P::ReferenceMonitor
            | P::Timecode
            | P::Tools
            | P::EffectControls
            | P::AudioMeters
            | P::AudioTrackMixer
            | P::AudioClipMixer
            | P::LumetriColor
            | P::LumetriScopes
    )
}

/// How a panel body flows: right to left (rows start at the right edge, columns align to it) when
/// the interface is and the panel is not one that [`keeps_left_to_right`]; otherwise egui's default.
pub(crate) fn body_layout(panel: crate::dock::PanelKind, right_to_left: bool) -> egui::Layout {
    let start = if right_to_left && !keeps_left_to_right(panel) { Align::Max } else { Align::Min };
    egui::Layout::top_down(start)
}

/// The flow of a dialog or popup body in the interface direction: a column whose rows
/// (`ui.horizontal`) start at the right edge when the interface is right to left. Wrap a body in
/// `ui.with_layout(rtl::column(), …)`; left to right it is egui's default column.
pub(crate) fn column() -> egui::Layout {
    egui::Layout::top_down(if interface() { Align::Max } else { Align::Min })
}

/// A row that packs from the trailing edge (the dialog buttons, a value at the end of a row): from
/// the right edge left to right, from the left edge right to left. Use it where the code would
/// otherwise say `Layout::right_to_left`.
pub(crate) fn trailing(valign: Align) -> egui::Layout {
    if interface() { egui::Layout::left_to_right(valign) } else { egui::Layout::right_to_left(valign) }
}

/// Where to paint something `width` wide that sits `inset` in from the leading edge of `rect`:
/// its left edge.
pub(crate) fn leading_x(rect: Rect, inset: f32, width: f32) -> f32 {
    if interface() { rect.right() - inset - width } else { rect.left() + inset }
}

/// Places hand-positioned chrome (the header bar, the status bar) for the interface direction.
/// The caller works out every position left to right, as for English, and passes each one
/// through here on its way to egui: right to left, positions are reflected about the centre of
/// `bounds`, so the leading edge and the reading order swap sides and nothing overlaps that did
/// not overlap before. Left to right, everything comes back unchanged.
#[derive(Clone, Copy)]
pub(crate) struct Mirror {
    flip: bool,
    /// `bounds.left() + bounds.right()`: a point `x` reflects to `sum - x`.
    sum: f32,
}

impl Mirror {
    pub(crate) fn new(bounds: Rect, flip: bool) -> Self {
        Self { flip, sum: bounds.left() + bounds.right() }
    }

    /// `ltr` left to right, `rtl` right to left: for the few values that differ, not just reflect.
    pub(crate) fn pick<T>(self, ltr: T, rtl: T) -> T {
        if self.flip { rtl } else { ltr }
    }

    /// A row that starts at the leading edge.
    pub(crate) fn row(self, valign: Align) -> egui::Layout {
        self.pick(egui::Layout::left_to_right(valign), egui::Layout::right_to_left(valign))
    }

    /// Where the point `x` is drawn.
    pub(crate) fn x(self, x: f32) -> f32 {
        if self.flip { self.sum - x } else { x }
    }

    /// The left edge to draw something `width` wide at, whose left edge is `x` left to right.
    pub(crate) fn left(self, x: f32, width: f32) -> f32 {
        if self.flip { self.sum - x - width } else { x }
    }

    /// Where `rect` is drawn.
    pub(crate) fn rect(self, rect: Rect) -> Rect {
        if self.flip { Rect::from_min_max(pos2(self.sum - rect.max.x, rect.min.y), pos2(self.sum - rect.min.x, rect.max.y)) } else { rect }
    }
}

/// Whether `name` is an installed right-to-left face added by [`install`].
#[cfg(test)]
pub(crate) fn is_system_face(name: &str) -> bool {
    system_fonts().iter().any(|(n, _)| n == name)
}

/// Whether `text` has a right-to-left letter (Arabic, Hebrew…), the only text [`Lines`] reorders.
pub(crate) fn has_rtl(text: &str) -> bool {
    text.chars().any(|c| matches!(bidi_class(c), BidiClass::R | BidiClass::AL))
}

/// Document text laid out for display in reading order by the fork's bidi pass.
pub(crate) struct Lines {
    rows: Vec<Arc<Galley>>,
    /// The text starts right to left (its first strong letter is Arabic or Hebrew): lines align right.
    pub rtl: bool,
    pub size: Vec2,
}

impl Lines {
    /// Lay out `text` in `font`, wrapped at `wrap_width` (`f32::INFINITY`: only at `\n`). Text
    /// without right-to-left letters is laid out as egui always does, in one galley.
    pub fn new(painter: &Painter, text: &str, font: FontId, color: Color32, wrap_width: f32) -> Self {
        // The egui fork performs UAX #9 paragraph direction, bidi runs, visual ordering and
        // bracket mirroring itself (`TextDirection::Auto`). Reversing words here as well would
        // reverse them twice; document text keeps one logical section and one layout job.
        let rtl = has_rtl(text) && BidiInfo::new(text, None).paragraphs.first().is_some_and(|p| p.level.is_rtl());
        let mut job = LayoutJob::default();
        job.wrap.max_width = wrap_width;
        job.direction = TextDirection::Auto;
        job.halign = if rtl { Align::RIGHT } else { Align::LEFT };
        job.halign_min_is_start = true;
        job.append(text, 0.0, TextFormat::simple(font, color));
        let galley = painter.layout_job(job);
        let size = galley.size();
        Self { rows: vec![galley], rtl, size }
    }

    /// Paint the lines down from the top of `rect`: from its left edge, or from its right edge when
    /// [`Self::rtl`].
    pub fn paint(&self, painter: &Painter, rect: Rect, color: Color32) {
        let mut y = rect.min.y;
        for g in &self.rows {
            let x = if self.rtl { rect.max.x - g.size().x } else { rect.min.x };
            painter.galley(pos2(x, y), g.clone(), color);
            y += g.size().y;
        }
    }
}

/// Paint one line of document text vertically centred in `rect`, in reading order: from the left
/// edge, or from the right edge when it reads right to left, so a clipped line still shows its start.
pub(crate) fn paint_line(painter: &Painter, rect: Rect, text: &str, font: FontId, color: Color32) {
    let lines = Lines::new(painter, text, font, color, f32::INFINITY);
    let top = rect.center().y - lines.size.y / 2.0;
    lines.paint(painter, Rect::from_min_max(pos2(rect.min.x, top), pos2(rect.max.x, top + lines.size.y)), color);
}

#[cfg(test)]
mod tests {
    /// Right to left, hand-placed chrome swaps sides without changing size or overlap, and the
    /// time-based panels keep their left-to-right flow; left to right, nothing moves.
    #[test]
    fn mirror_swaps_sides_and_time_based_panels_keep_their_flow() {
        use crate::dock::PanelKind;
        let bounds = Rect::from_min_max(pos2(100.0, 0.0), pos2(900.0, 38.0));
        let (first, second) = (Rect::from_min_max(pos2(110.0, 5.0), pos2(140.0, 30.0)), Rect::from_min_max(pos2(150.0, 5.0), pos2(260.0, 30.0)));
        let ltr = Mirror::new(bounds, false);
        assert_eq!((ltr.rect(first), ltr.x(120.0), ltr.left(150.0, 110.0)), (first, 120.0, 150.0));
        let rtl = Mirror::new(bounds, true);
        let (a, b) = (rtl.rect(first), rtl.rect(second));
        assert!(a.left() > b.right(), "the first item is now right of the second");
        assert!(bounds.contains_rect(a) && bounds.contains_rect(b));
        assert_eq!((a.size(), b.size(), a.top()), (first.size(), second.size(), first.top()));
        assert_eq!(rtl.rect(a), first, "reflecting twice is the identity");
        assert_eq!(rtl.left(second.left(), second.width()), b.left());
        assert_eq!(bounds.right() - a.right(), first.left() - bounds.left(), "the leading inset is kept");

        for panel in PanelKind::ALL {
            assert!(!body_layout(panel, false).prefer_right_to_left(), "{panel:?}");
            assert_eq!(body_layout(panel, true).prefer_right_to_left(), !keeps_left_to_right(panel), "{panel:?}");
        }
        assert!(keeps_left_to_right(PanelKind::Timeline) && keeps_left_to_right(PanelKind::Program));
        assert!(!keeps_left_to_right(PanelKind::Project) && !keeps_left_to_right(PanelKind::Effects));
    }

    use super::*;

    /// Diagnostic helper: glyph characters in visual order, with control characters filtered out.
    fn drawn_chars(row: &egui::epaint::text::Row) -> Vec<char> {
        row.visual_order().map(|i| row.glyphs[i].chr).filter(|c| !c.is_control()).collect()
    }

    /// A right-to-left paragraph sets both RTL flags and draws the second logical word first.
    #[test]
    fn rtl_paragraph_is_flagged_and_visually_ordered() {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        let painter = Painter::new(ctx.clone(), egui::LayerId::background(), Rect::EVERYTHING);
        let lines = Lines::new(&painter, "كلمة أخرى", FontId::proportional(13.0), Color32::WHITE, f32::INFINITY);
        assert!(lines.rtl);
        let row = lines.rows.first().and_then(|g| g.rows.first()).expect("one row");
        assert!(row.rtl_paragraph);
        let order: String = drawn_chars(row).into_iter().collect();
        // Glyphs retain logical characters; the visual iterator walks them left to right.
        // Both Arabic words therefore appear reversed in this diagnostic string.
        assert_eq!(order, "ىرخأ ةملك", "the second logical word must draw first");
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
    }

    /// Paragraph direction follows the first strong character; an embedded RTL phrase must not flip the line.
    #[test]
    fn ltr_paragraph_with_an_rtl_phrase_keeps_its_direction() {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        let painter = Painter::new(ctx.clone(), egui::LayerId::background(), Rect::EVERYTHING);
        let lines = Lines::new(&painter, "Lesson كلمة أخرى end", FontId::proportional(13.0), Color32::WHITE, f32::INFINITY);
        assert!(!lines.rtl);
        assert!(has_rtl("Lesson كلمة"));
        let row = lines.rows.first().and_then(|g| g.rows.first()).expect("one row");
        assert!(!row.rtl_paragraph);
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
    }

    /// Bidi classification remains total for Latin, punctuation and Arabic input.
    #[test]
    fn hostile_ranges_do_not_panic() {
        assert!(!has_rtl("Lesson 3: (draft)"));
        assert!(has_rtl("كلمة"));
    }

    /// With an Arabic face installed, captions lay out with real glyphs in reading order: in
    /// "كلمة أخرى" the whole second word draws left of the first, its last letter leftmost.
    #[test]
    fn lines_draw_arabic_in_reading_order() {
        let ctx = egui::Context::default();
        let mut fonts = FontDefinitions::default();
        install(&mut fonts);
        if !craft_fonts().any(|f| f.scripts.contains(&"Arab")) && !system_fonts().iter().any(|(name, _)| name == "system-arab") {
            eprintln!("SKIPPED: no craft-fonts or installed Arabic font");
            return;
        }
        craft_ui::fonts::load(&ctx, fonts);
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        let painter = Painter::new(ctx.clone(), egui::LayerId::background(), Rect::EVERYTHING);
        let font = FontId::proportional(13.0);
        let lines = Lines::new(&painter, "كلمة أخرى", font.clone(), Color32::WHITE, f32::INFINITY);
        assert!(lines.rtl);
        let row = lines.rows.first().and_then(|g| g.rows.first()).expect("one row");
        let drawn: Vec<_> = row.visual_order().map(|i| &row.glyphs[i]).filter(|g| !g.uv_rect.is_nothing()).collect();
        assert!(!drawn.is_empty(), "Arabic text must draw some glyphs");
        let xs = |word: &str| drawn.iter().filter(|g| word.contains(g.chr)).map(|g| g.pos.x).collect::<Vec<f32>>();
        let (first, second) = (xs("كلمة"), xs("أخرى"));
        assert!(!first.is_empty() && !second.is_empty());
        assert!(second.iter().fold(f32::MIN, |a, &b| a.max(b)) < first.iter().fold(f32::MAX, |a, &b| a.min(b)));
        let missing = painter.layout_no_wrap("\u{fffd}".into(), font, Color32::WHITE);
        let missing_uv = missing.rows.first().and_then(|r| r.glyphs.first()).map(|g| g.uv_rect);
        assert!(drawn.iter().all(|g| Some(g.uv_rect) != missing_uv), "an Arabic letter drew as a missing glyph");
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
    }
}

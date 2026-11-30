//! Painting a [`Frame`] through a [`Painter`].
//!
//! A frontend implements [`Painter`] (rectangles, glyph runs with a style id, clipping) and
//! calls [`paint_frame`], which draws the whole frame back to front with the colours of a
//! [`Palette`]: background, current line, selections, text, carets, gutter with line numbers
//! and fold markers, sticky lines, minimap and scrollbar thumbs. A frontend that draws more
//! than the frame holds (decorations, find matches, indent guides) hooks into
//! [`paint_frame_with`], which calls back at the [`Layer`] boundaries.
//!
//! Colours are `0xRRGGBBAA`, the format of the theme tables. Coordinates are logical
//! pixels, as in the frame; a painter multiplies by its own scale.

use crate::{Frame, FrameLine, INLAY_STYLE, Metrics, Rect};

/// A colour as `0xRRGGBBAA`.
pub type Rgba = u32;

/// Style id of a monospace label (line number, fold ellipsis, whitespace mark) drawn in the
/// run's own colour with the regular face. A painter that looks styles up in a table of its
/// own must not look this one up.
pub const LABEL_STYLE: u32 = u32::MAX - 2;

/// Where a glyph run's `x` sits in the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Looks of one style id: colour and face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextStyle {
    pub color: Rgba,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

impl TextStyle {
    pub const fn plain(color: Rgba) -> Self {
        Self { color, bold: false, italic: false, underline: false }
    }
}

/// The colours [`paint_frame`] draws with. `rustaco-syntax` builds one from a theme
/// (`Theme::palette`).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Palette {
    pub background: Rgba,
    pub foreground: Rgba,
    pub selection: Rgba,
    pub current_line: Rgba,
    pub caret: Rgba,
    pub line_number: Rgba,
    pub line_number_active: Rgba,
    pub gutter: Rgba,
    pub scrollbar: Rgba,
    /// Separator under sticky lines.
    pub indent_guide: Rgba,
    /// Looks per style id (index 0 is plain text). Ids past the end draw in `foreground`.
    pub styles: Vec<TextStyle>,
}

impl Palette {
    /// The look of style `id`: from the table, muted italic for inlay hints, else plain
    /// foreground.
    pub fn style(&self, id: u32) -> TextStyle {
        if let Some(s) = self.styles.get(id as usize) {
            return *s;
        }
        if id == INLAY_STYLE {
            return TextStyle { italic: true, ..TextStyle::plain(self.line_number) };
        }
        TextStyle::plain(self.foreground)
    }
}

impl Default for Palette {
    /// The dark theme's colours, with no style table.
    fn default() -> Self {
        Self {
            background: 0x1e1e1eff,
            foreground: 0xd4d4d4ff,
            selection: 0x264f78ff,
            current_line: 0x2a2d2eff,
            caret: 0xaeafadff,
            line_number: 0x6e7681ff,
            line_number_active: 0xccccccff,
            gutter: 0x1e1e1eff,
            scrollbar: 0x79797966,
            indent_guide: 0x404040ff,
            styles: Vec::new(),
        }
    }
}

/// A run of text on one row: `text` starts at `x` (or ends or centres there, by `align`)
/// and is centred vertically on `y`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GlyphRun<'a> {
    pub x: f32,
    pub y: f32,
    pub text: &'a str,
    /// Style id from the highlighter, [`INLAY_STYLE`], or [`LABEL_STYLE`].
    pub style: u32,
    /// What the palette says for `style` (or the label's colour). A painter with its own
    /// style table may ignore it.
    pub color: Rgba,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub align: Align,
}

/// A block of the minimap.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Block {
    pub rect: Rect,
    pub style: u32,
    pub color: Rgba,
}

/// What a frontend draws with.
///
/// The required methods are the whole contract; the others have defaults built from them
/// and can be overridden when a backend draws them better (a canvas with strokes, a GPU
/// backend with a batch).
pub trait Painter {
    /// Fills a rectangle, blending by the colour's alpha.
    fn rect(&mut self, rect: &Rect, color: Rgba);

    /// Draws a glyph run on the fixed cell grid, one cell per char (two for wide chars).
    fn glyph_run(&mut self, run: &GlyphRun<'_>);

    /// Limits drawing to a rectangle until [`Painter::unclip`]. Not nested.
    fn clip(&mut self, rect: &Rect);

    fn unclip(&mut self);

    /// Physical pixels per logical pixel, for lines that must land on whole pixels.
    fn scale(&self) -> f32 {
        1.0
    }

    /// Draws the runs of `lines`, styled from `palette`.
    fn glyph_runs(&mut self, lines: &[FrameLine], palette: &Palette) {
        for line in lines {
            let y = line.y + line.height / 2.0;
            for run in &line.runs {
                let s = palette.style(run.style);
                self.glyph_run(&GlyphRun {
                    x: run.x,
                    y,
                    text: &run.text,
                    style: run.style,
                    color: s.color,
                    bold: s.bold,
                    italic: s.italic,
                    underline: s.underline,
                    align: Align::Left,
                });
            }
        }
    }

    /// Minimap blocks, drawn at `alpha` (0 to 1) over what is there.
    fn blocks(&mut self, blocks: &[Block], alpha: f32) {
        for b in blocks {
            let a = ((b.color & 0xff) as f32 * alpha).round() as u32;
            self.rect(&b.rect, (b.color & !0xff) | a);
        }
    }

    /// A small triangle in the gutter: pointing right when `folded`, down when open.
    fn triangle(&mut self, color: Rgba, cx: f32, cy: f32, r: f32, folded: bool) {
        // Rows one device pixel high, as wide as the triangle at the row's middle.
        let d = self.scale().max(f32::EPSILON);
        let (top, bottom) = if folded { (cy - r, cy + r) } else { (cy - r * 0.6, cy + r * 0.6) };
        let mut y = (top * d).round();
        let end = (bottom * d).round();
        while y < end {
            let mid = (y + 0.5) / d;
            let (x0, x1) = if folded {
                let t = 1.0 - ((mid - cy).abs() / r);
                (cx - r * 0.6, cx - r * 0.6 + t * r * 1.2)
            } else {
                let half = r * (1.0 - (mid - (cy - r * 0.6)) / (r * 1.2));
                (cx - half, cx + half)
            };
            if x1 > x0 {
                self.rect(&Rect { x: x0, y: y / d, width: x1 - x0, height: 1.0 / d }, color);
            }
            y += 1.0;
        }
    }

    /// An underline along the bottom of `r`: 1 solid, 2 wavy, 3 dotted.
    fn underline(&mut self, r: &Rect, style: u8, color: Rgba) {
        let (x0, x1) = (r.x, r.x + r.width);
        let y = r.y + r.height - 2.0;
        let dot = |p: &mut Self, x: f32, dy: f32| p.rect(&Rect { x, y: y - dy - 0.5, width: 1.0, height: 1.0 }, color);
        match style {
            2 => {
                // A zigzag with a 4 px period, the usual squiggle under diagnostics.
                let mut x = x0;
                while x < x1 {
                    let phase = (x - x0) % 4.0;
                    dot(self, x, if phase < 2.0 { phase } else { 4.0 - phase });
                    x += 1.0;
                }
            }
            3 => {
                let mut x = x0;
                while x < x1 {
                    dot(self, x, 0.0);
                    x += 3.0;
                }
            }
            _ => self.rect(&Rect { x: x0, y: y - 0.5, width: x1 - x0, height: 1.0 }, color),
        }
    }

    /// A one-pixel outline just inside `r`.
    fn outline(&mut self, color: Rgba, r: &Rect) {
        let one = 1.0 / self.scale().max(f32::EPSILON);
        let Rect { x, y, width: w, height: h } = *r;
        self.rect(&Rect { x, y, width: w, height: one }, color);
        self.rect(&Rect { x, y: y + h - one, width: w, height: one }, color);
        self.rect(&Rect { x, y, width: one, height: h }, color);
        self.rect(&Rect { x: x + w - one, y, width: one, height: h }, color);
    }
}

/// Draws a short label (line number, mark) centred vertically on `y`, in `color`.
pub fn label(p: &mut dyn Painter, text: &str, x: f32, y: f32, align: Align, color: Rgba) {
    p.glyph_run(&GlyphRun {
        x,
        y,
        text,
        style: LABEL_STYLE,
        color,
        bold: false,
        italic: false,
        underline: false,
        align,
    });
}

/// What [`paint_frame`] needs besides the frame.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Scene<'a> {
    pub frame: &'a Frame,
    pub palette: &'a Palette,
    pub metrics: Metrics,
    /// Viewport size, from the view.
    pub width: f32,
    pub height: f32,
    /// The line of the primary caret (its number is drawn active).
    pub primary_line: usize,
    /// False in the off phase of a blinking caret.
    pub caret_visible: bool,
    /// Top and height of the vertical scrollbar thumb, when the text is taller than the view.
    pub vertical_thumb: Option<(f32, f32)>,
    /// Left and width of the horizontal thumb.
    pub horizontal_thumb: Option<(f32, f32)>,
}

impl<'a> Scene<'a> {
    /// A scene with the caret shown, the primary caret on line 0 and no scrollbar thumbs.
    pub fn new(frame: &'a Frame, palette: &'a Palette, metrics: Metrics, width: f32, height: f32) -> Self {
        Self {
            frame,
            palette,
            metrics,
            width,
            height,
            primary_line: 0,
            caret_visible: true,
            vertical_thumb: None,
            horizontal_thumb: None,
        }
    }
}

/// Where in the painting order [`paint_frame_with`] calls back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Layer {
    /// After the current line band, before the text area's clip: whole-line backgrounds.
    LineBands,
    /// Clipped to the text area, before selections: guides, rulers, match highlights.
    Underlay,
    /// Clipped to the text area, after the selections and before the text.
    UnderText,
    /// Clipped to the text area, after the text and before the carets: underlines, brackets.
    OverText,
    /// After the gutter background, before line numbers: marks in the gutter.
    Gutter,
    /// After the minimap, before the scrollbar thumbs: overview ruler marks.
    Overview,
    /// Last: anything over the finished frame, for example a drop caret.
    Top,
}

/// Paints `scene` into `p` with nothing added.
pub fn paint_frame(p: &mut dyn Painter, scene: &Scene<'_>) {
    paint_frame_with(p, scene, &mut |_, _| {});
}

/// Paints `scene` into `p`, back to front, calling `extra` at each [`Layer`] so the caller
/// can draw what the frame does not hold.
pub fn paint_frame_with(p: &mut dyn Painter, scene: &Scene<'_>, extra: &mut dyn FnMut(Layer, &mut dyn Painter)) {
    let Scene { frame, palette: c, metrics, width: w, height: h, .. } = *scene;
    let cw = metrics.char_width;
    let gutter = frame.gutter_width;
    let minimap_width = frame.minimap.as_ref().map_or(0.0, |m| m.width);
    let whole = Rect { x: 0.0, y: 0.0, width: w, height: h };

    p.rect(&whole, c.background);
    if let Some(band) = &frame.current_line {
        p.rect(band, c.current_line);
    }
    extra(Layer::LineBands, p);

    p.clip(&Rect { x: gutter, y: 0.0, width: w - gutter - minimap_width, height: h });
    extra(Layer::Underlay, p);
    for r in &frame.selections {
        p.rect(r, c.selection);
    }
    extra(Layer::UnderText, p);
    p.glyph_runs(&frame.lines, c);
    extra(Layer::OverText, p);
    if scene.caret_visible {
        for r in &frame.carets {
            p.rect(r, c.caret);
        }
    }
    p.unclip();

    p.rect(&Rect { x: 0.0, y: 0.0, width: gutter, height: h }, c.gutter);
    extra(Layer::Gutter, p);
    for line in frame.lines.iter().filter(|l| l.row == 0) {
        let color = if line.line == scene.primary_line { c.line_number_active } else { c.line_number };
        label(p, &(line.line + 1).to_string(), gutter - 3.5 * cw, line.y + line.height / 2.0, Align::Right, color);
    }
    for m in &frame.fold_markers {
        p.triangle(c.line_number, gutter - 1.5 * cw, m.y + m.height / 2.0, (cw * 0.35).max(3.0), m.folded);
    }

    if !frame.sticky.is_empty() {
        let text_right = w - minimap_width;
        let bottom = frame.sticky.iter().map(|l| l.y + l.height).fold(0.0f32, f32::max);
        p.rect(&Rect { x: 0.0, y: 0.0, width: text_right, height: bottom }, c.background);
        p.clip(&Rect { x: gutter, y: 0.0, width: text_right - gutter, height: bottom });
        p.glyph_runs(&frame.sticky, c);
        p.unclip();
        for l in &frame.sticky {
            label(p, &(l.line + 1).to_string(), gutter - 3.5 * cw, l.y + l.height / 2.0, Align::Right, c.line_number);
        }
        p.rect(&Rect { x: 0.0, y: bottom - 1.0, width: text_right, height: 1.0 }, c.indent_guide);
    }

    if let Some(m) = &frame.minimap {
        p.rect(&Rect { x: m.x, y: 0.0, width: m.width, height: h }, c.background);
        let row = (m.row_height - 0.5).max(1.0);
        let blocks: Vec<Block> = m
            .blocks
            .iter()
            .map(|b| Block {
                rect: Rect { x: b.x, y: b.y, width: b.width, height: row },
                style: b.style,
                color: c.styles.get(b.style as usize).or(c.styles.first()).map_or(c.foreground, |s| s.color),
            })
            .collect();
        p.blocks(&blocks, 0.7);
        p.rect(&m.slider, c.scrollbar);
    }
    extra(Layer::Overview, p);
    if let Some((top, thumb)) = scene.vertical_thumb {
        p.rect(&Rect { x: w - 10.0, y: top, width: 10.0, height: thumb }, c.scrollbar);
    }
    if let Some((left, thumb)) = scene.horizontal_thumb {
        p.rect(&Rect { x: left, y: h - 10.0, width: thumb, height: 10.0 }, c.scrollbar);
    }
    extra(Layer::Top, p);
}

#[cfg(test)]
mod tests {
    use rustaco_core::{Selection, Selections, TextModel};

    use super::*;
    use crate::{Plain, View};

    #[derive(Debug, PartialEq)]
    enum Op {
        Rect(Rect, Rgba),
        Run(String, u32, Rgba, Align),
        Clip(Rect),
        Unclip,
    }

    #[derive(Default)]
    struct Recorder {
        ops: Vec<Op>,
    }

    impl Painter for Recorder {
        fn rect(&mut self, r: &Rect, c: Rgba) {
            self.ops.push(Op::Rect(*r, c));
        }
        fn glyph_run(&mut self, run: &GlyphRun<'_>) {
            self.ops.push(Op::Run(run.text.to_owned(), run.style, run.color, run.align));
        }
        fn clip(&mut self, r: &Rect) {
            self.ops.push(Op::Clip(*r));
        }
        fn unclip(&mut self) {
            self.ops.push(Op::Unclip);
        }
    }

    fn scene_ops(text: &str, selection: Selection, caret_visible: bool) -> (Vec<Op>, Palette) {
        let model = TextModel::new(text);
        let mut view = View::new(Metrics::new(8.0, 16.0), 400.0, 200.0);
        view.sync(&model);
        let frame = view.layout(&model, &Selections::single(selection), &Plain);
        let palette = Palette::default();
        let scene = Scene {
            frame: &frame,
            palette: &palette,
            metrics: view.metrics,
            width: view.width,
            height: view.height,
            primary_line: 0,
            caret_visible,
            vertical_thumb: None,
            horizontal_thumb: None,
        };
        let mut rec = Recorder::default();
        paint_frame(&mut rec, &scene);
        (rec.ops, palette)
    }

    #[test]
    fn paints_back_to_front() {
        let (ops, p) = scene_ops("let a = 1;\nlet b = 2;", Selection::new(0, 3), true);
        // Background first.
        assert_eq!(ops[0], Op::Rect(Rect { x: 0.0, y: 0.0, width: 400.0, height: 200.0 }, p.background));
        let pos = |f: &dyn Fn(&Op) -> bool| ops.iter().position(f).unwrap();
        let clip = pos(&|o| matches!(o, Op::Clip(_)));
        let selection = pos(&|o| matches!(o, Op::Rect(_, c) if *c == p.selection));
        let text = pos(&|o| matches!(o, Op::Run(t, ..) if t == "let a = 1;"));
        let caret = pos(&|o| matches!(o, Op::Rect(_, c) if *c == p.caret));
        let unclip = pos(&|o| matches!(o, Op::Unclip));
        let gutter =
            unclip + 1 + ops[unclip + 1..].iter().position(|o| matches!(o, Op::Rect(_, c) if *c == p.gutter)).unwrap();
        let number = pos(&|o| matches!(o, Op::Run(t, s, ..) if t == "1" && *s == LABEL_STYLE));
        assert!(
            clip < selection
                && selection < text
                && text < caret
                && caret < unclip
                && unclip < gutter
                && gutter < number
        );
    }

    #[test]
    fn line_numbers_are_right_aligned_labels_with_the_active_colour() {
        let (ops, p) = scene_ops("a\nb", Selection::cursor(0), true);
        let numbers: Vec<_> = ops
            .iter()
            .filter_map(|o| match o {
                Op::Run(t, s, c, a) if *s == LABEL_STYLE => Some((t.as_str(), *c, *a)),
                _ => None,
            })
            .collect();
        assert_eq!(numbers, [("1", p.line_number_active, Align::Right), ("2", p.line_number, Align::Right)]);
    }

    #[test]
    fn the_current_line_band_follows_the_background() {
        let (ops, p) = scene_ops(
            "a
b",
            Selection::cursor(0),
            true,
        );
        assert!(matches!(ops[1], Op::Rect(_, c) if c == p.current_line));
    }

    #[test]
    fn a_hidden_caret_is_not_drawn() {
        let (shown, p) = scene_ops("abc", Selection::cursor(1), true);
        let (hidden, _) = scene_ops("abc", Selection::cursor(1), false);
        let carets = |ops: &[Op]| ops.iter().filter(|o| matches!(o, Op::Rect(_, c) if *c == p.caret)).count();
        assert_eq!((carets(&shown), carets(&hidden)), (1, 0));
    }

    #[test]
    fn runs_use_palette_styles_and_fall_back_to_the_foreground() {
        let p = Palette {
            styles: vec![TextStyle::plain(1), TextStyle { bold: true, ..TextStyle::plain(2) }],
            ..Palette::default()
        };
        assert_eq!(p.style(1).color, 2);
        assert_eq!(p.style(9).color, p.foreground);
        assert!(p.style(INLAY_STYLE).italic);
    }

    #[test]
    fn hooks_run_in_order() {
        let model = TextModel::new("x");
        let mut view = View::new(Metrics::new(8.0, 16.0), 100.0, 50.0);
        view.sync(&model);
        let frame = view.layout(&model, &Selections::single(Selection::cursor(0)), &Plain);
        let palette = Palette::default();
        let scene = Scene {
            frame: &frame,
            palette: &palette,
            metrics: view.metrics,
            width: 100.0,
            height: 50.0,
            primary_line: 0,
            caret_visible: true,
            vertical_thumb: Some((0.0, 20.0)),
            horizontal_thumb: None,
        };
        let mut seen = Vec::new();
        paint_frame_with(&mut Recorder::default(), &scene, &mut |l, _| seen.push(l));
        assert_eq!(
            seen,
            [
                Layer::LineBands,
                Layer::Underlay,
                Layer::UnderText,
                Layer::OverText,
                Layer::Gutter,
                Layer::Overview,
                Layer::Top
            ]
        );
    }

    #[test]
    fn default_helpers_draw_with_rects() {
        let mut rec = Recorder::default();
        rec.outline(1, &Rect { x: 0.0, y: 0.0, width: 10.0, height: 10.0 });
        assert_eq!(rec.ops.len(), 4);
        rec.ops.clear();
        rec.underline(&Rect { x: 0.0, y: 0.0, width: 6.0, height: 10.0 }, 3, 1);
        assert_eq!(rec.ops.len(), 2);
        rec.ops.clear();
        rec.triangle(1, 10.0, 10.0, 4.0, true);
        assert!(rec.ops.len() >= 8);
        rec.ops.clear();
        rec.blocks(&[Block { rect: Rect::default(), style: 0, color: 0xff0000ff }], 0.5);
        assert_eq!(rec.ops, [Op::Rect(Rect::default(), 0xff000080)]);
    }
}

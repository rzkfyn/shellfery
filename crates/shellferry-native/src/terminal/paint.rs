//! Fonts, shaping (cached by row content) and painting of the grid.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::Term;
use alacritty_terminal::vte::ansi::CursorShape;
use gpui_kit::*;

use super::screen::{Cursor, Segment, Style};

/// Font and cell size the grid is drawn with.
#[derive(Clone, PartialEq)]
pub struct Metrics {
    pub font: Font,
    pub size: Pixels,
    pub cell: Pixels,
    pub line: Pixels,
}

/// The first installed family of a CSS font list.
pub fn pick_family(stack: &str, installed: &[String]) -> String {
    stack
        .split(',')
        .map(|name| name.trim().trim_matches(['\'', '"']))
        .find_map(|name| installed.iter().find(|i| i.eq_ignore_ascii_case(name)))
        .cloned()
        .unwrap_or_else(|| {
            if cfg!(windows) {
                "Consolas"
            } else if cfg!(target_os = "macos") {
                "Menlo"
            } else {
                "DejaVu Sans Mono"
            }
            .to_string()
        })
}

impl Metrics {
    pub fn new(family: &str, size: f32, line_height: f32, window: &Window) -> Self {
        let text = window.text_system();
        let mut font = font(SharedString::from(family.to_string()));
        font.features = FontFeatures::disable_ligatures();
        let id = text.resolve_font(&font);
        let size = px(size);
        let natural = text.ascent(id, size) + text.descent(id, size).abs();
        Self {
            cell: text.em_advance(id, size).unwrap_or(size * 0.6),
            line: px((f32::from(natural) * line_height).ceil()),
            font,
            size,
        }
    }

    pub fn shape(&self, text: String, style: Style, grid: bool, window: &Window) -> ShapedLine {
        let mut font = self.font.clone();
        if style.bold {
            font.weight = FontWeight::BOLD;
        }
        if style.italic {
            font.style = FontStyle::Italic;
        }
        let colour: Hsla = rgb(style.fg).into();
        let run = TextRun {
            len: text.len(),
            font,
            color: colour,
            background_color: None,
            underline: style.underline.then(|| UnderlineStyle {
                thickness: px(1.),
                color: Some(colour),
                wavy: false,
            }),
            strikethrough: style.strike.then(|| StrikethroughStyle {
                thickness: px(1.),
                color: Some(colour),
            }),
        };
        window
            .text_system()
            .shape_line(text.into(), self.size, &[run], grid.then_some(self.cell))
    }
}

pub type ShapedRow = Rc<Vec<(usize, ShapedLine)>>;

/// Shaped rows keyed by content, so unchanged and scrolled rows are not shaped again.
#[derive(Default)]
pub struct RowCache {
    metrics: Option<Metrics>,
    rows: HashMap<Vec<Segment>, ShapedRow>,
}

impl RowCache {
    pub fn shape(
        &mut self,
        rows: Vec<Vec<Segment>>,
        metrics: &Metrics,
        window: &Window,
    ) -> Vec<ShapedRow> {
        if self.metrics.as_ref() != Some(metrics) {
            self.metrics = Some(metrics.clone());
            self.rows.clear();
        }
        // Only rows on screen now are kept.
        let mut used = HashMap::with_capacity(rows.len());
        let shaped = rows
            .into_iter()
            .map(|row| {
                let line = used.get(&row).or_else(|| self.rows.get(&row)).cloned();
                let line = line.unwrap_or_else(|| {
                    Rc::new(
                        row.iter()
                            .map(|s| {
                                let line = metrics.shape(s.text.clone(), s.style, s.grid, window);
                                (s.col, line)
                            })
                            .collect(),
                    )
                });
                used.insert(row, line.clone());
                line
            })
            .collect();
        self.rows = used;
        shaped
    }
}

/// Everything one paint needs.
pub struct Frame {
    pub rows: Vec<ShapedRow>,
    pub backgrounds: Vec<(usize, Range<usize>, u32)>,
    pub underlines: Vec<(usize, usize)>,
    pub cursor: Option<Cursor>,
    pub cursor_colour: u32,
    pub foreground: u32,
    /// The character under a block cursor, in the background colour.
    pub cursor_text: Option<ShapedLine>,
    /// IME composition and the background it covers the grid with.
    pub marked: Option<(ShapedLine, u32)>,
    pub caret: (usize, usize),
    pub metrics: Metrics,
}

impl Frame {
    pub fn paint(self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let Metrics { cell, line, .. } = self.metrics;
        let at = |row: usize, col: usize| {
            point(origin.x + cell * col as f32, origin.y + line * row as f32)
        };
        for (row, cols, colour) in &self.backgrounds {
            let area = size(cell * cols.len() as f32, line);
            window.paint_quad(fill(Bounds::new(at(*row, cols.start), area), rgba(*colour)));
        }
        if let Some(c) = self.cursor {
            let mut pos = at(c.row, c.col);
            let mut area = size(cell * c.width as f32, line);
            match c.shape {
                CursorShape::Beam => area.width = px(2.),
                CursorShape::Underline => {
                    pos.y += line - px(2.);
                    area.height = px(2.);
                }
                _ => {}
            }
            let bounds = Bounds::new(pos, area);
            if c.shape == CursorShape::HollowBlock {
                let colour = rgb(self.cursor_colour);
                window.paint_quad(outline(bounds, colour, BorderStyle::Solid));
            } else {
                window.paint_quad(fill(bounds, rgb(self.cursor_colour)));
            }
        }
        let draw = |shaped: &ShapedLine, pos, window: &mut Window, cx: &mut App| {
            let _ = shaped.paint(pos, line, TextAlign::Left, None, window, cx);
        };
        for (row, segments) in self.rows.iter().enumerate() {
            for (col, shaped) in segments.iter() {
                draw(shaped, at(row, *col), window, cx);
            }
        }
        if let (Some(c), Some(shaped)) = (self.cursor, &self.cursor_text) {
            draw(shaped, at(c.row, c.col), window, cx);
        }
        for (row, col) in &self.underlines {
            let mut pos = at(*row, *col);
            pos.y += line - px(2.);
            window.paint_quad(fill(
                Bounds::new(pos, size(cell, px(1.))),
                rgb(self.foreground),
            ));
        }
        if let Some((shaped, background)) = &self.marked {
            let pos = at(self.caret.0, self.caret.1);
            let area = size(shaped.width, line);
            window.paint_quad(fill(Bounds::new(pos, area), rgb(*background)));
            draw(shaped, pos, window, cx);
        }
    }
}

/// Columns and rows that fit in `area`.
pub fn grid_size(area: Size<Pixels>, metrics: &Metrics) -> (usize, usize) {
    (
        ((area.width / metrics.cell) as usize).max(2),
        ((area.height / metrics.line) as usize).max(1),
    )
}

/// Grid cell under a position relative to the grid's origin, and whether it is the left half.
pub fn cell_at<T>(
    term: &Term<T>,
    offset: Point<Pixels>,
    metrics: &Metrics,
) -> (usize, usize, bool) {
    let x = (offset.x / metrics.cell).max(0.);
    let y = (offset.y / metrics.line).max(0.);
    (
        (y as usize).min(term.screen_lines() - 1),
        (x as usize).min(term.columns() - 1),
        x.fract() < 0.5,
    )
}

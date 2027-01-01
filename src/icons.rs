//! The pictures the sidebar menu and the buttons show.
//!
//! Nothing here is loaded from a file: every icon is a handful of lines,
//! circles and polygons drawn inside the rectangle it is given, so it takes the
//! theme colour and stays sharp at every font size and display scale.

use eframe::egui::{self, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, TextStyle, Vec2, WidgetInfo, WidgetType};

/// One picture for the menu or a button.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    /// Two sheets, one behind the other: a copy of every wood found.
    Copies,
    /// A log seen end on: one wood for every shape.
    Log,
    /// A palette: one wood for the structure, another for the leaves.
    Palette,
    /// Four tiles: a wood for each shape.
    Shapes,
    /// An arrow each way: one block swapped for another.
    Swap,
    /// A rubber with its working end filled in: blocks taken away.
    Eraser,
    /// A brick wall: the stone families.
    Bricks,
    /// A sheet with the arrow going down: writing a schematic out.
    Export,
    /// A sheet with the arrow going up: reading a schematic in.
    Import,
    /// A cube in three-quarter view: the 3D preview.
    Cube,
    /// A triangle pointing right: start the run.
    Play,
    /// A folder: pick a directory.
    Folder,
    /// A picture: a resource pack.
    Picture,
    /// A magnifier: look through the blueprints.
    Search,
    /// A ring with the arrow going back: reset the look, turn left.
    Undo,
    /// A ring with the arrow going on: refresh the list, turn right.
    Redo,
    /// An arrow down into a tray: save.
    Save,
    /// An arrow up out of a tray: load.
    Load,
    /// A cross: close, clear.
    Cross,
    /// A plus: add.
    Plus,
    /// A tick: take them all.
    Check,
    /// A magnifier with a plus: zoom in.
    ZoomIn,
    /// A magnifier with a minus: zoom out.
    ZoomOut,
}

impl Icon {
    /// Every icon, so the tests can draw them all.
    #[cfg(test)]
    pub const ALL: [Icon; 23] = [
        Icon::Copies,
        Icon::Log,
        Icon::Palette,
        Icon::Shapes,
        Icon::Swap,
        Icon::Eraser,
        Icon::Bricks,
        Icon::Export,
        Icon::Import,
        Icon::Cube,
        Icon::Play,
        Icon::Folder,
        Icon::Picture,
        Icon::Search,
        Icon::Undo,
        Icon::Redo,
        Icon::Save,
        Icon::Load,
        Icon::Cross,
        Icon::Plus,
        Icon::Check,
        Icon::ZoomIn,
        Icon::ZoomOut,
    ];
}

/// Where a point of the 0..1 square lands inside `unit`.
fn at(unit: Rect, u: f32, v: f32) -> Pos2 {
    Pos2::new(unit.left() + u * unit.width(), unit.top() + v * unit.height())
}

/// The part of `unit` between two corners of the 0..1 square.
fn area(unit: Rect, u0: f32, v0: f32, u1: f32, v1: f32) -> Rect {
    Rect::from_min_max(at(unit, u0, v0), at(unit, u1, v1))
}

/// Points along an arc; `from` and `to` are turns, so 0.25 is a quarter turn.
fn arc(centre: Pos2, radius: f32, from: f32, to: f32) -> Vec<Pos2> {
    let steps = 28;
    (0..=steps)
        .map(|step| {
            let turn = from + (to - from) * step as f32 / steps as f32;
            let angle = turn * std::f32::consts::TAU;
            Pos2::new(centre.x + radius * angle.cos(), centre.y + radius * angle.sin())
        })
        .collect()
}

/// A two-stroke arrowhead on the end of an arc, pointing the way the arc travels.
fn head(painter: &egui::Painter, centre: Pos2, radius: f32, turn: f32, forwards: bool, stroke: Stroke) {
    let angle = turn * std::f32::consts::TAU;
    let tip = Pos2::new(centre.x + radius * angle.cos(), centre.y + radius * angle.sin());
    // The way the arc is heading at the tip; the barbs sit behind it.
    let heading = angle + if forwards { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 };
    let length = radius * 0.55;
    for bend in [-0.9_f32, 0.9] {
        let back = heading + std::f32::consts::PI + bend;
        painter.line_segment([tip, Pos2::new(tip.x + length * back.cos(), tip.y + length * back.sin())], stroke);
    }
}

/// A ring with an arrowhead: clockwise for refresh and turn right, the other
/// way round for reset and turn left.
fn ring_arrow(painter: &egui::Painter, unit: Rect, stroke: Stroke, clockwise: bool) {
    let radius = unit.width().min(unit.height()) * 0.31;
    let (from, to) = if clockwise { (0.05, 0.80) } else { (0.95, 0.20) };
    painter.add(egui::Shape::line(arc(unit.center(), radius, from, to), stroke));
    head(painter, unit.center(), radius, to, clockwise, stroke);
}

/// Draws `icon` inside `rect`, in one colour.
pub fn draw(painter: &egui::Painter, rect: Rect, icon: Icon, colour: Color32) {
    // Every icon is drawn in a 0..1 square, so one set of numbers fits every size.
    let side = rect.width().min(rect.height());
    let unit = Rect::from_center_size(rect.center(), Vec2::splat(side));
    let line = Stroke::new((side * 0.11).clamp(1.3, 2.6), colour);
    let round = side * 0.09;
    let centre = unit.center();
    match icon {
        Icon::Copies => {
            painter.rect_stroke(area(unit, 0.10, 0.10, 0.60, 0.60), round, line);
            painter.rect_stroke(area(unit, 0.40, 0.40, 0.90, 0.90), round, line);
        }
        Icon::Log => {
            painter.rect_stroke(area(unit, 0.20, 0.10, 0.80, 0.90), round * 2.0, line);
            painter.circle_stroke(centre, side * 0.18, line);
            painter.circle_filled(centre, side * 0.06, colour);
        }
        Icon::Palette => {
            painter.circle_stroke(centre, side * 0.36, line);
            for (u, v) in [(0.33, 0.36), (0.62, 0.32), (0.31, 0.63)] {
                painter.circle_filled(at(unit, u, v), side * 0.065, colour);
            }
        }
        Icon::Shapes => {
            let tiles = [(0.10, 0.10), (0.52, 0.10), (0.10, 0.52), (0.52, 0.52)];
            for (index, (u, v)) in tiles.into_iter().enumerate() {
                let tile = area(unit, u, v, u + 0.38, v + 0.38);
                if index == 0 {
                    painter.rect_filled(tile, round, colour);
                } else {
                    painter.rect_stroke(tile, round, line);
                }
            }
        }
        Icon::Swap => {
            painter.arrow(at(unit, 0.14, 0.32), Vec2::new(side * 0.70, 0.0), line);
            painter.arrow(at(unit, 0.86, 0.68), Vec2::new(-side * 0.70, 0.0), line);
        }
        Icon::Eraser => {
            // The rubber is tipped: a tilted block, the working end filled in.
            let body = vec![at(unit, 0.14, 0.60), at(unit, 0.50, 0.24), at(unit, 0.86, 0.60), at(unit, 0.50, 0.96)];
            let rubber = vec![at(unit, 0.14, 0.60), at(unit, 0.32, 0.42), at(unit, 0.68, 0.78), at(unit, 0.50, 0.96)];
            painter.add(egui::Shape::convex_polygon(rubber, colour, Stroke::NONE));
            painter.add(egui::Shape::closed_line(body, line));
        }
        Icon::Bricks => {
            painter.rect_stroke(area(unit, 0.08, 0.16, 0.92, 0.84), round, line);
            for v in [0.39, 0.61] {
                painter.line_segment([at(unit, 0.08, v), at(unit, 0.92, v)], line);
            }
            painter.line_segment([at(unit, 0.50, 0.16), at(unit, 0.50, 0.39)], line);
            for u in [0.32, 0.68] {
                painter.line_segment([at(unit, u, 0.39), at(unit, u, 0.61)], line);
            }
            painter.line_segment([at(unit, 0.50, 0.61), at(unit, 0.50, 0.84)], line);
        }
        Icon::Export => {
            painter.rect_stroke(area(unit, 0.20, 0.10, 0.80, 0.90), round, line);
            painter.arrow(at(unit, 0.50, 0.26), Vec2::new(0.0, side * 0.38), line);
        }
        Icon::Import => {
            painter.rect_stroke(area(unit, 0.20, 0.10, 0.80, 0.90), round, line);
            painter.arrow(at(unit, 0.50, 0.64), Vec2::new(0.0, -side * 0.38), line);
        }
        Icon::Cube => {
            let corners = [(0.50, 0.10), (0.88, 0.31), (0.88, 0.69), (0.50, 0.90), (0.12, 0.69), (0.12, 0.31)];
            let outline = corners.iter().map(|(u, v)| at(unit, *u, *v)).collect();
            painter.add(egui::Shape::closed_line(outline, line));
            for (u, v) in [(0.50, 0.10), (0.12, 0.69), (0.88, 0.69)] {
                painter.line_segment([centre, at(unit, u, v)], line);
            }
        }
        Icon::Play => {
            let triangle = vec![at(unit, 0.30, 0.16), at(unit, 0.84, 0.50), at(unit, 0.30, 0.84)];
            painter.add(egui::Shape::convex_polygon(triangle, colour, Stroke::NONE));
        }
        Icon::Folder => {
            let outline = vec![
                at(unit, 0.08, 0.24),
                at(unit, 0.40, 0.24),
                at(unit, 0.48, 0.36),
                at(unit, 0.92, 0.36),
                at(unit, 0.92, 0.80),
                at(unit, 0.08, 0.80),
            ];
            painter.add(egui::Shape::closed_line(outline, line));
        }
        Icon::Picture => {
            painter.rect_stroke(area(unit, 0.08, 0.16, 0.92, 0.84), round * 1.5, line);
            painter.circle_filled(at(unit, 0.32, 0.36), side * 0.07, colour);
            let hills = vec![
                at(unit, 0.16, 0.78),
                at(unit, 0.42, 0.50),
                at(unit, 0.60, 0.66),
                at(unit, 0.72, 0.54),
                at(unit, 0.86, 0.78),
            ];
            painter.add(egui::Shape::line(hills, line));
        }
        Icon::Search => {
            painter.circle_stroke(at(unit, 0.42, 0.42), side * 0.25, line);
            painter.line_segment([at(unit, 0.61, 0.61), at(unit, 0.88, 0.88)], line);
        }
        Icon::Undo => ring_arrow(painter, unit, line, false),
        Icon::Redo => ring_arrow(painter, unit, line, true),
        Icon::Save | Icon::Load => {
            let (start, reach) = if icon == Icon::Save { (0.10, 0.44) } else { (0.54, -0.44) };
            painter.arrow(at(unit, 0.50, start), Vec2::new(0.0, side * reach), line);
            let tray = vec![at(unit, 0.14, 0.64), at(unit, 0.14, 0.88), at(unit, 0.86, 0.88), at(unit, 0.86, 0.64)];
            painter.add(egui::Shape::line(tray, line));
        }
        Icon::Cross => {
            painter.line_segment([at(unit, 0.20, 0.20), at(unit, 0.80, 0.80)], line);
            painter.line_segment([at(unit, 0.80, 0.20), at(unit, 0.20, 0.80)], line);
        }
        Icon::Plus => {
            painter.line_segment([at(unit, 0.18, 0.50), at(unit, 0.82, 0.50)], line);
            painter.line_segment([at(unit, 0.50, 0.18), at(unit, 0.50, 0.82)], line);
        }
        Icon::Check => {
            let tick = vec![at(unit, 0.16, 0.52), at(unit, 0.40, 0.76), at(unit, 0.84, 0.26)];
            painter.add(egui::Shape::line(tick, line));
        }
        Icon::ZoomIn | Icon::ZoomOut => {
            painter.circle_stroke(at(unit, 0.42, 0.42), side * 0.25, line);
            painter.line_segment([at(unit, 0.61, 0.61), at(unit, 0.88, 0.88)], line);
            painter.line_segment([at(unit, 0.29, 0.42), at(unit, 0.55, 0.42)], line);
            if icon == Icon::ZoomIn {
                painter.line_segment([at(unit, 0.42, 0.29), at(unit, 0.42, 0.55)], line);
            }
        }
    }
}

/// The icon beside a name is as tall as the line of text it sits next to.
fn icon_side(ui: &egui::Ui, font: &FontId) -> f32 {
    ui.fonts(|fonts| fonts.row_height(font))
}

/// A label laid out in the placeholder colour, so it can be painted in whatever
/// colour the row it lands on ends up with.
fn label_galley(ui: &egui::Ui, text: &str, font: &FontId) -> std::sync::Arc<egui::Galley> {
    ui.fonts(|fonts| fonts.layout_no_wrap(text.to_string(), font.clone(), Color32::PLACEHOLDER))
}

/// Width a menu entry needs for its icon and its name. Every row of the menu
/// takes the same width, so the icons line up down the side of the window.
pub fn menu_width(ui: &egui::Ui, labels: &[&str]) -> f32 {
    let padding = ui.spacing().button_padding;
    let font = TextStyle::Button.resolve(ui.style());
    let widest = labels
        .iter()
        .map(|label| label_galley(ui, label, &font).size().x)
        .fold(0.0_f32, f32::max);
    padding.x + icon_side(ui, &font) + ui.spacing().icon_spacing + widest + padding.x
}

/// One entry of the sidebar menu: an icon, the name, and a highlight when it is
/// the page on screen. `width` comes from [`menu_width`] so every row matches.
pub fn menu_row(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool, width: f32) -> Response {
    let padding = ui.spacing().button_padding;
    let font = TextStyle::Button.resolve(ui.style());
    let side = icon_side(ui, &font);
    let galley = label_galley(ui, label, &font);
    let height = (galley.size().y + 2.0 * padding.y).max(ui.spacing().interact_size.y);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, ui.is_enabled(), selected, label));
    let visuals = ui.style().interact_selectable(&response, selected);
    if selected || response.hovered() || response.has_focus() {
        let frame = rect.expand(visuals.expansion);
        ui.painter().rect(frame, visuals.rounding, visuals.weak_bg_fill, visuals.bg_stroke);
    }
    let colour = visuals.text_color();
    let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + padding.x + side / 2.0, rect.center().y), Vec2::splat(side));
    draw(ui.painter(), icon_rect, icon, colour);
    let text_pos = Pos2::new(icon_rect.right() + ui.spacing().icon_spacing, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(text_pos, galley, colour);
    response
}

/// A button with an icon in front of its name, laid out like egui's own buttons
/// so it sits happily next to them.
pub fn button(ui: &mut egui::Ui, icon: Icon, label: &str) -> Response {
    let padding = ui.spacing().button_padding;
    let font = TextStyle::Button.resolve(ui.style());
    let side = icon_side(ui, &font);
    let galley = label_galley(ui, label, &font);
    let gap = ui.spacing().icon_spacing;
    let size = Vec2::new(
        padding.x + side + gap + galley.size().x + padding.x,
        (galley.size().y + 2.0 * padding.y).max(ui.spacing().interact_size.y),
    );
    let (rect, response) = ui.allocate_at_least(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        let frame = rect.expand(visuals.expansion);
        ui.painter().rect(frame, visuals.rounding, visuals.weak_bg_fill, visuals.bg_stroke);
        let colour = visuals.text_color();
        let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + padding.x + side / 2.0, rect.center().y), Vec2::splat(side));
        draw(ui.painter(), icon_rect, icon, colour);
        let text_pos = Pos2::new(icon_rect.right() + gap, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(text_pos, galley, colour);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shapes one icon paints, and the square it was given.
    fn painted(icon: Icon, side: f32) -> (Rect, Vec<Rect>) {
        let ctx = egui::Context::default();
        let area = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::splat(side));
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            let screen = Rect::from_min_max(Pos2::ZERO, Pos2::new(200.0, 200.0));
            let painter = egui::Painter::new(ctx.clone(), egui::LayerId::background(), screen);
            draw(&painter, area, icon, Color32::WHITE);
        });
        let shapes = output.shapes.iter().map(|clipped| clipped.shape.visual_bounding_rect()).collect();
        (area, shapes)
    }

    #[test]
    fn every_icon_stays_inside_its_square() {
        for icon in Icon::ALL {
            for side in [12.0_f32, 16.0, 32.0, 64.0] {
                let (area, shapes) = painted(icon, side);
                assert!(!shapes.is_empty(), "{icon:?} at {side} should draw something");
                for rect in &shapes {
                    assert!(rect.min.is_finite() && rect.max.is_finite(), "{icon:?} at {side}: {rect:?}");
                    assert!(
                        area.expand(2.0).contains_rect(*rect),
                        "{icon:?} at {side} spills out of its square: {rect:?} in {area:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_longest_name_sets_the_menu_width() {
        let ctx = egui::Context::default();
        let mut narrow = f32::NAN;
        let mut wide = f32::NAN;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::SidePanel::left("menu").show(ctx, |ui| {
                narrow = menu_width(ui, &["Log"]);
                wide = menu_width(ui, &["Log", "Part-by-Part Styling"]);
            });
        });
        assert!(narrow > 0.0, "{narrow}");
        assert!(wide > narrow, "a longer name makes a wider row: {wide} vs {narrow}");
    }

    fn press(at: Pos2, down: bool) -> egui::Event {
        egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: egui::Modifiers::default() }
    }

    /// Runs one frame with a menu row and a button, and says which of them was clicked.
    fn pass(ctx: &egui::Context, events: Vec<egui::Event>, found: &mut (Rect, Rect)) -> (bool, bool) {
        let mut clicked = (false, false);
        let _ = ctx.run(egui::RawInput { events, ..Default::default() }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let row = menu_row(ui, Icon::Log, "Wood Unifier", false, 200.0);
                found.0 = row.rect;
                clicked.0 |= row.clicked();
                let start = button(ui, Icon::Play, "Start");
                found.1 = start.rect;
                clicked.1 |= start.clicked();
            });
        });
        clicked
    }

    #[test]
    fn a_menu_row_and_a_button_report_a_click() {
        let ctx = egui::Context::default();
        let mut found = (Rect::NOTHING, Rect::NOTHING);
        let _ = pass(&ctx, Vec::new(), &mut found);
        for slot in 0..2 {
            let at = if slot == 0 { found.0.center() } else { found.1.center() };
            let _ = pass(&ctx, vec![egui::Event::PointerMoved(at), press(at, true)], &mut found);
            let clicked = pass(&ctx, vec![press(at, false)], &mut found);
            let mine = if slot == 0 { clicked.0 } else { clicked.1 };
            let other = if slot == 0 { clicked.1 } else { clicked.0 };
            assert!(mine, "the widget under the pointer should report a click");
            assert!(!other, "the widget the pointer is not on should stay quiet");
        }
    }

    #[test]
    fn menu_rows_and_buttons_draw() {
        let ctx = egui::Context::default();
        let mut row = Rect::NOTHING;
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::SidePanel::left("menu").show(ctx, |ui| {
                let labels = ["Variant Studio", "Wood Unifier"];
                let width = menu_width(ui, &labels);
                for (i, label) in labels.iter().enumerate() {
                    let response = menu_row(ui, Icon::Copies, label, i == 0, width);
                    row = response.rect;
                    assert_eq!(response.rect.width(), width, "{label} should fill the menu");
                }
            });
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = button(ui, Icon::Play, "Start");
                // A button on a page that is not ready still lays out, it just cannot be clicked.
                let off = ui.add_enabled_ui(false, |ui| button(ui, Icon::Play, "Start")).inner;
                assert!(!off.clicked(), "a disabled button should not click");
            });
        });
        assert!(!output.shapes.is_empty(), "the menu and the buttons should draw");
        assert!(row.height() >= 18.0, "a menu row should be at least as tall as egui's buttons: {row:?}");
    }
}

//! Small isometric preview of a blueprint or schematic, drawn with egui.

use crate::engine;
use crate::icons::{self, Icon};
use crate::textures::Textures;
use eframe::egui::{self, Color32, Pos2, Sense, Stroke};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub struct Viewer {
    pub files: Vec<PathBuf>,
    pub picked: Option<usize>,
    pub size: Vec<usize>,
    pub blocks: Vec<([usize; 3], String)>,
    pub turn: u8,
    pub zoom: f32,
    pub layer: usize,
    pub note: String,
}

impl Viewer {
    pub fn new() -> Viewer {
        Viewer {
            files: Vec::new(),
            picked: None,
            size: Vec::new(),
            blocks: Vec::new(),
            turn: 0,
            zoom: 16.0,
            layer: 1,
            note: String::new(),
        }
    }

    /// Loads a blueprint or schematic file into the view.
    pub fn show(&mut self, data: &[u8], schem: bool) -> Result<(), String> {
        let (size, blocks) = engine::read_blocks(data, schem).map_err(|error| error.to_string())?;
        self.layer = size.get(1).copied().unwrap_or(1).max(1);
        self.zoom = 16.0;
        self.note.clear();
        self.size = size;
        self.blocks = blocks;
        Ok(())
    }

    pub fn draw(&mut self, ui: &mut egui::Ui, textures: &Textures) {
        ui.horizontal(|ui| {
            if icons::button(ui, Icon::Undo, "Rotate left").clicked() {
                self.turn = (self.turn + 3) % 4;
            }
            if icons::button(ui, Icon::Redo, "Rotate right").clicked() {
                self.turn = (self.turn + 1) % 4;
            }
            if icons::button(ui, Icon::ZoomIn, "Zoom +").clicked() {
                self.zoom = (self.zoom * 1.25).min(64.0);
            }
            if icons::button(ui, Icon::ZoomOut, "Zoom -").clicked() {
                self.zoom = (self.zoom * 0.8).max(2.0);
            }
            let top = self.size.get(1).copied().unwrap_or(1).max(1);
            ui.add(egui::Slider::new(&mut self.layer, 1..=top).text("Show up to layer"));
        });
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        painter.rect_filled(response.rect, 0.0, ui.visuals().extreme_bg_color);
        if self.blocks.is_empty() || self.size.len() < 3 {
            return;
        }
        let painter = painter.with_clip_rect(response.rect);
        let (zoom, centre) = (self.zoom, response.rect.center());
        let at = |px: f32, py: f32, pd: f32| {
            Pos2::new(centre.x + (px - pd) * zoom, centre.y + (px + pd) * zoom / 2.0 - py * zoom)
        };

        let (width, length) = (self.size[0], self.size[2]);
        let mut cells: HashMap<(usize, usize, usize), (String, (f32, f32, f32))> = HashMap::new();
        for (pos, name) in &self.blocks {
            if pos[1] >= self.layer {
                continue;
            }
            let (mut x, y, mut d) = (pos[0], pos[1], pos[2]);
            let (mut w, mut l) = (width, length);
            for _ in 0..self.turn {
                let turned = l - 1 - d;
                d = x;
                x = turned;
                std::mem::swap(&mut w, &mut l);
            }
            cells.insert((x, y, d), (name.clone(), block_box(name)));
        }
        let solid: HashSet<(usize, usize, usize)> = cells
            .iter()
            .filter(|(_, (_, shape))| *shape == (0.0, 0.0, 1.0))
            .map(|(key, _)| *key)
            .collect();
        let mut order: Vec<(usize, usize, usize)> = cells.keys().copied().collect();
        order.sort_by_key(|key| (key.0 + key.1 + key.2, key.1));

        let mut colours: HashMap<String, Color32> = HashMap::new();
        let mut faces = 0;
        for key in order {
            let (x, y, d) = key;
            let (name, (inset, low, high)) = &cells[&key];
            let (x0, x1) = (x as f32 + inset, x as f32 + 1.0 - inset);
            let (d0, d1) = (d as f32 + inset, d as f32 + 1.0 - inset);
            let (y0, y1) = (y as f32 + low, y as f32 + high);
            let mut sides: Vec<(f32, Vec<Pos2>)> = Vec::new();
            if *high < 1.0 || !solid.contains(&(x, y + 1, d)) {
                sides.push((1.0, vec![at(x0, y1, d0), at(x1, y1, d0), at(x1, y1, d1), at(x0, y1, d1)]));
            }
            if *inset > 0.0 || !solid.contains(&(x, y, d + 1)) {
                sides.push((0.75, vec![at(x0, y1, d1), at(x1, y1, d1), at(x1, y0, d1), at(x0, y0, d1)]));
            }
            if *inset > 0.0 || !solid.contains(&(x + 1, y, d)) {
                sides.push((0.55, vec![at(x1, y1, d0), at(x1, y1, d1), at(x1, y0, d1), at(x1, y0, d0)]));
            }
            if sides.is_empty() {
                continue;
            }
            let base = *colours.entry(name.clone()).or_insert_with(|| {
                let [r, g, b] = textures.block_colour(name);
                Color32::from_rgb(r, g, b)
            });
            for (shade, quad) in sides {
                let fill = Color32::from_rgb(
                    (base.r() as f32 * shade) as u8,
                    (base.g() as f32 * shade) as u8,
                    (base.b() as f32 * shade) as u8,
                );
                painter.add(egui::Shape::convex_polygon(quad, fill, Stroke::NONE));
            }
            faces += 3;
            if faces > 60_000 {
                self.note = "Large build: lower the layer slider to see it all.".to_string();
                break;
            }
        }
    }
}

/// Inset, bottom and top of the simplified shape drawn for a block.
fn block_box(state: &str) -> (f32, f32, f32) {
    let (name, props) = match state.split_once('[') {
        Some((name, rest)) => (name, rest.trim_end_matches(']')),
        None => (state, ""),
    };
    let prop = |wanted: &str| {
        props
            .split(',')
            .find_map(|pair| pair.split_once('='))
            .filter(|(key, _)| *key == wanted)
            .map(|(_, value)| value.to_string())
    };
    let ends = |list: &[&str]| list.iter().any(|end| name.ends_with(end));
    if name.ends_with("_slab") && prop("type").as_deref() != Some("double") {
        return if prop("type").as_deref() == Some("top") { (0.0, 0.5, 1.0) } else { (0.0, 0.0, 0.5) };
    }
    if ends(&["_fence", "_wall", "_pane", "_fence_gate", "chain", "_rod"]) {
        return (0.3, 0.0, 1.0);
    }
    if ends(&["_pressure_plate", "_carpet"]) {
        return (0.05, 0.0, 0.12);
    }
    if ends(&["_button", "torch", "_sapling", "_sign", "flower", "short_grass", "fern"]) {
        return (0.35, 0.0, 0.55);
    }
    (0.0, 0.0, 1.0)
}

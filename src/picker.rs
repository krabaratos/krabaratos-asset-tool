//! Card grids of block tiles, for picking woods and blocks.
//!
//! Every page uses the same cards: the picture sits on top, the name is written
//! underneath on up to two wrapped lines, and the whole card is clickable.

use crate::engine;
use crate::icons::{self, Icon};
use crate::textures::Textures;
use eframe::egui::{self, vec2, Align, Color32, FontId, Galley, Pos2, Rect, Sense, Stroke, TextStyle};
use std::sync::Arc;

pub const FILTERS: [&str; 5] = ["All", "Wood", "Stone", "Plants", "Other"];

/// Width of one card in every grid, so the layout looks the same everywhere.
pub const CARD: f32 = 104.0;
const ICON: f32 = 48.0;
const LINES: usize = 2;
const PAD: f32 = 10.0;
const GAP: f32 = 6.0;
/// Width of the card that shows the current pick.
const CHOICE: f32 = 300.0;

pub struct PickState {
    pub open: Option<String>,
    pub query: String,
    pub filter: usize,
    /// Which section of the wood picker is showing: 0 for woods, 1 for stripped logs.
    pub section: usize,
    pub from: String,
    pub to: String,
}

impl PickState {
    pub fn new() -> PickState {
        PickState { open: None, query: String::new(), filter: 0, section: 0, from: String::new(), to: String::new() }
    }
}

/// Which group a block belongs to, for the filter chips.
pub fn group(block: &str) -> &'static str {
    if crate::engine::suffix_of(block).is_some() {
        return "Wood";
    }
    let name = block.split(':').next_back().unwrap_or(block);
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if has(&["_leaves", "_sapling", "_grass", "flower", "dirt", "sand", "gravel", "moss", "snow", "ice", "vine", "fern", "coral"]) {
        return "Plants";
    }
    if has(&[
        "stone", "deepslate", "cobble", "granite", "diorite", "andesite", "tuff", "brick", "sandstone", "basalt",
        "blackstone", "calcite", "quartz", "prismarine", "purpur", "obsidian", "netherrack",
    ]) {
        return "Stone";
    }
    "Other"
}

/// `minecraft:mossy_stone_bricks` -> `Mossy Stone Bricks`. Choices in brackets,
/// such as `(keep original)`, are left exactly as they are.
pub fn pretty(name: &str) -> String {
    if name.starts_with('(') {
        return name.to_string();
    }
    let bare = name.split('[').next().unwrap_or(name);
    let bare = bare.split(':').next_back().unwrap_or(bare);
    bare.split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut letters = word.chars();
            match letters.next() {
                Some(first) => first.to_uppercase().chain(letters).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<String>>()
        .join(" ")
}

fn matches(choice: &str, query: &str) -> bool {
    query.is_empty() || choice.split(':').next_back().unwrap_or(choice).contains(query)
}

fn uv() -> Rect {
    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
}

/// One line of text, cut short with an ellipsis when it does not fit.
fn line(ui: &egui::Ui, text: &str, font: FontId, colour: Color32, width: f32) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, colour, width.max(1.0));
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.fonts(|fonts| fonts.layout_job(job))
}

/// Picture for a wood choice; `stripped_spruce` shows the stripped log.
fn wood_picture(textures: &mut Textures, ctx: &egui::Context, choice: &str, suffix: &str) -> Option<egui::TextureHandle> {
    if choice.is_empty() || choice.starts_with('(') {
        return None;
    }
    let (wood, stripped) = engine::split_choice(choice);
    let suffix = if stripped { "_log" } else { suffix };
    Some(textures.get(ctx, wood, suffix, stripped))
}

/// Picture for a block id.
fn block_picture(textures: &mut Textures, ctx: &egui::Context, block: &str) -> Option<egui::TextureHandle> {
    if block.is_empty() {
        return None;
    }
    textures.block_icon(ctx, block)
}

/// One card: picture on top, wrapped name underneath, the whole card clickable.
fn card(ui: &mut egui::Ui, texture: Option<&egui::TextureHandle>, caption: &str, selected: bool) -> egui::Response {
    let visuals = ui.visuals().clone();
    let font = TextStyle::Small.resolve(ui.style());
    let row = ui.fonts(|fonts| fonts.row_height(&font));
    let size = vec2(CARD, PAD + ICON + GAP + row * LINES as f32 + PAD);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = response.hovered();
    let fill = if selected {
        visuals.selection.bg_fill
    } else if hovered {
        visuals.widgets.hovered.bg_fill
    } else {
        visuals.widgets.inactive.bg_fill
    };
    let edge = if selected {
        Stroke::new(2.0_f32, visuals.selection.stroke.color)
    } else if hovered {
        Stroke::new(1.0_f32, visuals.widgets.hovered.bg_stroke.color)
    } else {
        Stroke::new(1.0_f32, visuals.widgets.inactive.bg_stroke.color)
    };
    let painter = ui.painter().clone();
    painter.rect(rect, 10.0, fill, edge);
    let icon = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + PAD + ICON / 2.0), vec2(ICON, ICON));
    match texture {
        Some(texture) => {
            painter.image(texture.id(), icon, uv(), Color32::WHITE);
        }
        None => {
            painter.rect(icon, 8.0, visuals.extreme_bg_color, Stroke::new(1.0_f32, visuals.widgets.inactive.bg_stroke.color));
        }
    }
    let colour = visuals.text_color();
    let mut job = egui::text::LayoutJob::simple(caption.to_string(), font, colour, CARD - 2.0 * PAD);
    job.halign = Align::Center;
    job.wrap.max_rows = LINES;
    let galley = ui.fonts(|fonts| fonts.layout_job(job));
    // Centred rows are laid out around x = 0, so the galley goes on the middle of the card.
    painter.galley(Pos2::new(rect.center().x, icon.bottom() + GAP), galley, colour);
    response
}

/// A card in a grid: the value it picks and what it shows.
struct Tile {
    value: String,
    caption: String,
    texture: Option<egui::TextureHandle>,
    selected: bool,
}

/// Wrapped grid of cards; returns the value of the card that was clicked.
fn card_grid(ui: &mut egui::Ui, id: &str, tiles: &[Tile], height: f32) -> Option<String> {
    let mut clicked = None;
    egui::ScrollArea::vertical().id_salt(id).max_height(height).auto_shrink([false, true]).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for tile in tiles {
                if card(ui, tile.texture.as_ref(), &tile.caption, tile.selected).clicked() {
                    clicked = Some(tile.value.clone());
                }
            }
        });
    });
    clicked
}

/// Card showing what is picked right now; clicking anywhere on it opens the grid.
fn choice_card(
    ui: &mut egui::Ui,
    title: &str,
    texture: Option<&egui::TextureHandle>,
    name: &str,
    subtitle: &str,
    open: bool,
) -> egui::Response {
    let visuals = ui.visuals().clone();
    let body = TextStyle::Body.resolve(ui.style());
    let small = TextStyle::Small.resolve(ui.style());
    let (body_row, small_row) = ui.fonts(|fonts| (fonts.row_height(&body), fonts.row_height(&small)));
    let icon = ICON * 0.75;
    let content = icon.max(body_row + small_row + 2.0);
    let height = PAD + small_row + 4.0 + content + PAD;
    let width = CHOICE.min(ui.available_width());
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = response.hovered();
    let fill = if open {
        visuals.selection.bg_fill
    } else if hovered {
        visuals.widgets.hovered.bg_fill
    } else {
        visuals.widgets.inactive.bg_fill
    };
    let edge = if open || hovered {
        Stroke::new(1.0_f32, visuals.widgets.hovered.bg_stroke.color)
    } else {
        Stroke::new(1.0_f32, visuals.widgets.inactive.bg_stroke.color)
    };
    let painter = ui.painter().clone();
    painter.rect(rect, 10.0, fill, edge);
    let dim = visuals.weak_text_color();
    let title_galley = line(ui, title, small.clone(), dim, width - 2.0 * PAD);
    painter.galley(Pos2::new(rect.left() + PAD, rect.top() + PAD), title_galley, dim);
    let top = rect.bottom() - PAD - content;
    let icon_rect = Rect::from_min_size(Pos2::new(rect.left() + PAD, top + (content - icon) / 2.0), vec2(icon, icon));
    match texture {
        Some(texture) => {
            painter.image(texture.id(), icon_rect, uv(), Color32::WHITE);
        }
        None => {
            painter.rect(icon_rect, 6.0, visuals.extreme_bg_color, Stroke::new(1.0_f32, visuals.widgets.inactive.bg_stroke.color));
        }
    }
    let left = icon_rect.right() + PAD;
    let room = rect.right() - PAD - 18.0 - left;
    let name_galley = line(ui, name, body.clone(), visuals.text_color(), room);
    painter.galley(Pos2::new(left, top), name_galley, visuals.text_color());
    if !subtitle.is_empty() {
        let sub_galley = line(ui, subtitle, small, dim, room);
        painter.galley(Pos2::new(left, top + body_row + 2.0), sub_galley, dim);
    }
    painter.text(Pos2::new(rect.right() - PAD, rect.center().y), egui::Align2::RIGHT_CENTER, "⏷", body, dim);
    response
}

/// Card showing the picked wood; clicking it opens a searchable grid of every wood.
/// With `stripped` on, every wood also offers its stripped logs.
pub fn wood_picker(
    ui: &mut egui::Ui,
    title: &str,
    value: &mut String,
    choices: &[&str],
    suffix: &str,
    stripped: bool,
    state: &mut PickState,
    textures: &mut Textures,
    ctx: &egui::Context,
) -> bool {
    let mut changed = false;
    let open = state.open.as_deref() == Some(title);
    let texture = wood_picture(textures, ctx, value, suffix);
    let name = if value.is_empty() { "(choose a wood)".to_string() } else { pretty(value) };
    let subtitle = if value.starts_with('(') { String::new() } else { value.clone() };
    if choice_card(ui, title, texture.as_ref(), &name, &subtitle, open).clicked() {
        state.open = (!open).then(|| title.to_string());
        state.query.clear();
        // Open on the section the current wood belongs to.
        state.section = usize::from(value.starts_with("stripped_"));
    }
    if !open {
        return false;
    }
    let mut picked = None;
    let mut close = false;
    egui::Window::new(title)
        .id(egui::Id::new(("wood picker", title)))
        .collapsible(false)
        .resizable(false)
        .default_width(620.0)
        .show(ctx, |ui| {
            let query = state.query.trim().to_lowercase().replace(' ', "_");
            let mut woods: Vec<Tile> = Vec::new();
            let mut logs: Vec<Tile> = Vec::new();
            for choice in choices {
                if matches(choice, &query) {
                    woods.push(Tile {
                        value: choice.to_string(),
                        caption: pretty(choice),
                        texture: wood_picture(textures, ctx, choice, suffix),
                        selected: *value == *choice,
                    });
                }
                if stripped && !choice.starts_with('(') {
                    let name = format!("stripped_{choice}");
                    if matches(&name, &query) {
                        logs.push(Tile {
                            caption: pretty(&name),
                            texture: wood_picture(textures, ctx, &name, suffix),
                            selected: *value == name,
                            value: name,
                        });
                    }
                }
            }
            ui.horizontal(|ui| {
                ui.label("Search:");
                ui.add(egui::TextEdit::singleline(&mut state.query).hint_text("Search woods...").desired_width(150.0));
                if icons::button(ui, Icon::Cross, "Close").clicked() {
                    close = true;
                }
                // The section switch sits in the corner, so only one grid takes up room.
                if stripped {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let chips = [(1, format!("Stripped {}", logs.len())), (0, format!("Woods {}", woods.len()))];
                        for (index, text) in chips {
                            if ui.selectable_label(state.section == index, text).clicked() {
                                state.section = index;
                            }
                        }
                    });
                }
            });
            ui.separator();
            let showing_logs = stripped && state.section == 1;
            let tiles = if showing_logs { &logs } else { &woods };
            if tiles.is_empty() {
                if stripped && !showing_logs && !logs.is_empty() {
                    ui.label("Nothing here - the Stripped section has matches.");
                } else if stripped && showing_logs && !woods.is_empty() {
                    ui.label("No stripped wood here - the Woods section has matches.");
                } else {
                    ui.label("No wood matches that search.");
                }
            } else if showing_logs {
                ui.label("Logs and wood come out stripped; planks and the rest stay as they are.");
                if let Some(choice) = card_grid(ui, "stripped log cards", tiles, 240.0) {
                    picked = Some(choice);
                }
            } else if let Some(choice) = card_grid(ui, "wood cards", tiles, 240.0) {
                picked = Some(choice);
            }
        });
    if let Some(choice) = picked {
        if *value != choice {
            *value = choice;
            changed = true;
        }
        close = true;
    }
    if close {
        state.open = None;
    }
    changed
}

/// Card showing the picked block; clicking it opens a searchable grid of every block.
pub fn block_picker(
    ui: &mut egui::Ui,
    title: &str,
    id: &str,
    value: &mut String,
    blocks: &[String],
    state: &mut PickState,
    textures: &mut Textures,
    ctx: &egui::Context,
) -> bool {
    let mut changed = false;
    let open = state.open.as_deref() == Some(id);
    let texture = block_picture(textures, ctx, value);
    let name = if value.is_empty() { "(choose a block)".to_string() } else { pretty(value) };
    let subtitle = if value.is_empty() { String::new() } else { value.clone() };
    if choice_card(ui, title, texture.as_ref(), &name, &subtitle, open).clicked() {
        state.open = (!open).then(|| id.to_string());
        state.query.clear();
    }
    if !open {
        return false;
    }
    let mut picked = None;
    let mut close = false;
    egui::Window::new(title)
        .id(egui::Id::new(("block picker", id)))
        .collapsible(false)
        .resizable(false)
        .default_width(620.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Search:");
                ui.add(egui::TextEdit::singleline(&mut state.query).hint_text("Search blocks...").desired_width(180.0));
                if icons::button(ui, Icon::Cross, "Close").clicked() {
                    close = true;
                }
                // The filter chips sit in the corner, so the grid gets the room.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (i, name) in FILTERS.iter().enumerate().rev() {
                        if ui.selectable_label(state.filter == i, *name).clicked() {
                            state.filter = i;
                        }
                    }
                });
            });
            ui.separator();
            let query = state.query.trim().to_lowercase().replace(' ', "_");
            let found: Vec<&String> = blocks
                .iter()
                .filter(|block| matches(block, &query) && (state.filter == 0 || group(block) == FILTERS[state.filter]))
                .collect();
            ui.label(format!("{} block(s)", found.len()));
            let tiles: Vec<Tile> = found
                .into_iter()
                .map(|block| Tile {
                    value: block.clone(),
                    caption: pretty(block),
                    texture: block_picture(textures, ctx, block),
                    selected: *value == *block,
                })
                .collect();
            if let Some(block) = card_grid(ui, "block cards", &tiles, 320.0) {
                picked = Some(block);
            }
        });
    if let Some(block) = picked {
        if *value != block {
            *value = block;
            changed = true;
        }
        close = true;
    }
    if close {
        state.open = None;
    }
    changed
}

/// Inline grid of block cards with search and filter chips; returns the block that was clicked.
/// Blocks listed in `chosen` are drawn as picked.
pub fn block_grid(
    ui: &mut egui::Ui,
    id: &str,
    blocks: &[String],
    chosen: &[String],
    state: &mut PickState,
    textures: &mut Textures,
    ctx: &egui::Context,
) -> Option<String> {
    ui.horizontal_wrapped(|ui| {
        ui.label("Search:");
        ui.add(egui::TextEdit::singleline(&mut state.query).hint_text("Search blocks...").desired_width(220.0));
        ui.separator();
        for (i, name) in FILTERS.iter().enumerate() {
            if ui.selectable_label(state.filter == i, *name).clicked() {
                state.filter = i;
            }
        }
    });
    let query = state.query.trim().to_lowercase().replace(' ', "_");
    let found: Vec<&String> = blocks
        .iter()
        .filter(|block| matches(block, &query) && (state.filter == 0 || group(block) == FILTERS[state.filter]))
        .collect();
    ui.label(format!("{} block(s) - click a card to pick it", found.len()));
    let tiles: Vec<Tile> = found
        .into_iter()
        .map(|block| Tile {
            value: block.clone(),
            caption: pretty(block),
            texture: block_picture(textures, ctx, block),
            selected: chosen.iter().any(|pick| pick == block),
        })
        .collect();
    card_grid(ui, id, &tiles, 230.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sit_on_the_middle_of_the_card() {
        // epaint lays centred rows out around x = 0, so the name is painted on the middle
        // of the card. Painting it at the card's left edge would push every name to the left.
        let ctx = egui::Context::default();
        let mut centre = f32::NAN;
        let mut left = f32::NAN;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut job = egui::text::LayoutJob::simple(
                    "Mossy Stone Bricks".to_string(),
                    TextStyle::Small.resolve(ui.style()),
                    Color32::WHITE,
                    CARD - 2.0 * PAD,
                );
                job.halign = Align::Center;
                job.wrap.max_rows = LINES;
                let galley = ui.fonts(|fonts| fonts.layout_job(job));
                centre = galley.rect.center().x;
                left = galley.rect.min.x;
            });
        });
        assert!(left < 0.0, "centred text starts left of zero, got {left}");
        assert!(centre.abs() < 1.0, "the middle of the text should be at zero, got {centre}");
    }

    #[test]
    fn names_read_like_titles() {
        assert_eq!(pretty("minecraft:mossy_stone_bricks"), "Mossy Stone Bricks");
        assert_eq!(pretty("stripped_pale_oak"), "Stripped Pale Oak");
        assert_eq!(pretty("oak_log[facing=north]"), "Oak Log");
        assert_eq!(pretty("(keep original)"), "(keep original)");
    }
}

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod engine;
mod icons;
mod picker;
mod textures;
mod theme;
mod viewer;

use eframe::egui;
use icons::Icon;
use picker::{block_grid, block_picker, pretty, wood_picker, PickState};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use textures::Textures;
use viewer::Viewer;

const PAGES: [&str; 10] = [
    "Variant Studio",
    "Wood Unifier",
    "Palette Mixer",
    "Part-by-Part Styling",
    "Block Replacer",
    "Block Eraser",
    "Stone Workshop",
    "Schematic Export",
    "Asset Viewer",
    "Blueprint Import",
];
const SUBTITLES: [&str; 10] = [
    "Make a copy of every wood found in your blueprints.",
    "Pick one wood; every log, plank, stair and door becomes that wood.",
    "Choose one wood for the structure and another for the leaves and saplings.",
    "Pick a wood for each shape: logs, planks, stairs, doors and so on.",
    "Click a block to replace, then pick what it becomes.",
    "Click the blocks you want removed; they become empty space.",
    "Pick a new stone material; every shape stays the same.",
    "Save your blueprints as Sponge .schem files.",
    "Look at your blueprints and schematics in 3D.",
    "Turn Sponge .schem files back into Axiom .bp blueprints.",
];
/// One picture per page, in the same order as PAGES.
const PAGE_ICONS: [Icon; 10] = [
    Icon::Copies,
    Icon::Log,
    Icon::Palette,
    Icon::Shapes,
    Icon::Swap,
    Icon::Eraser,
    Icon::Bricks,
    Icon::Export,
    Icon::Cube,
    Icon::Import,
];
const SHAPES: [&str; 8] = ["_log", "_planks", "_stairs", "_slab", "_fence", "_fence_gate", "_door", "_trapdoor"];
const FOLIAGE: [&str; 2] = ["_leaves", "_sapling"];
/// Wayland app id and desktop entry name; keep it the same as the launcher file.
const APP_ID: &str = "KrabaratosAssetTool";
const KEEP: &str = "(keep original)";
const MATCH: &str = "(match wood)";
const KEEP_NAME: &str = "(keep original name)";
const RULES_FILE: &str = "custom_palette.txt";

#[derive(Clone)]
struct Job {
    page: usize,
    input: PathBuf,
    output: PathBuf,
    wood: String,
    leaves: String,
    rules: String,
    category: BTreeMap<String, String>,
    material: String,
    stone: Vec<String>,
    schem_version: u8,
    rename: bool,
    also_schem: bool,
    rename_label: String,
    joined: bool,
    nest_v3: bool,
}

fn find_files(dir: &Path, skip: &Path, extension: &str, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            if path != skip {
                find_files(&path, skip, extension, found)?;
            }
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(extension)) {
            found.push(path);
        }
    }
    Ok(())
}

fn save(path: &Path, data: &[u8]) -> engine::Res<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, data)?;
    Ok(())
}

/// Keeps the folders, renames only the file itself.
fn rename_path(relative: &Path, label: &str, joined: bool) -> PathBuf {
    let stem = relative.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let mut name = engine::rename_wood(&stem, label, joined);
    if let Some(extension) = relative.extension() {
        name.push('.');
        name.push_str(&extension.to_string_lossy());
    }
    match relative.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(name),
        _ => PathBuf::from(name),
    }
}

fn process(job: &Job, file: &Path) -> engine::Res<()> {
    let data = std::fs::read(file)?;
    let relative = file.strip_prefix(&job.input)?;
    if job.page == 7 {
        let mut bp = engine::read_bp(&data)?;
        let label = (!job.rename_label.is_empty() && !job.rename_label.starts_with('('))
            .then_some(job.rename_label.as_str());
        if let Some(label) = label {
            bp.header = engine::rename_header(&bp.header, label, job.joined)?;
        }
        let relative = match label {
            Some(label) => rename_path(relative, label, job.joined),
            None => relative.to_path_buf(),
        };
        let schem = engine::to_schem(&bp, job.schem_version, job.nest_v3)?;
        return save(&job.output.join(relative).with_extension("schem"), &schem);
    }
    if job.page == 9 {
        let name = file.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let bp = engine::from_schem(&data, &name)?;
        let target = job.output.join(relative).with_extension("bp");
        if target == file {
            return Err("refusing to overwrite the original".into());
        }
        return save(&target, &engine::write_bp(&bp)?);
    }
    let versions: Vec<(String, HashMap<String, String>, Option<String>)> = match job.page {
        0 => engine::targets()
            .iter()
            .filter(|w| !["poplar", "azalea", "flowering_azalea"].contains(w))
            .map(|w| {
                let wood = if w.ends_with("_poplar") { "poplar" } else { w };
                (w.to_string(), engine::wood_rules(wood, w), Some(w.to_string()))
            })
            .collect(),
        1 => {
            let matched = job.leaves.is_empty() || job.leaves == MATCH;
            let leaves = if matched { job.wood.clone() } else { job.leaves.clone() };
            let folder = if matched { job.wood.clone() } else { format!("{}_{}_leaves", job.wood, leaves) };
            vec![(folder, engine::wood_rules(&job.wood, &leaves), Some(job.wood.clone()))]
        }
        2 => {
            let structure = (!job.wood.is_empty() && job.wood != KEEP).then_some(job.wood.as_str());
            let leaves = (!job.leaves.is_empty() && job.leaves != KEEP).then_some(job.leaves.as_str());
            if structure.is_none() && leaves.is_none() {
                return Err("pick a wood for the structure or for the foliage".into());
            }
            let mut shapes: BTreeMap<String, String> = BTreeMap::new();
            if let Some(wood) = structure {
                shapes.insert("_wood".to_string(), wood.to_string());
            }
            if let Some(wood) = leaves {
                shapes.insert("_leaves".to_string(), wood.to_string());
            }
            let label = engine::hierarchical_label(&shapes);
            vec![(format!("mix_{label}"), engine::mixed_rules(structure, leaves), Some(label))]
        }
        3 => {
            let choices: BTreeMap<String, String> = job
                .category
                .iter()
                .filter(|(_, wood)| *wood != KEEP)
                .map(|(suffix, wood)| (suffix.clone(), wood.clone()))
                .collect();
            if choices.is_empty() {
                return Err("pick at least one shape first".into());
            }
            let label = engine::hierarchical_label(&choices);
            vec![(format!("variant_{label}"), engine::category_rules(&choices), Some(label))]
        }
        4 => {
            let rules = engine::parse_rules(&job.rules);
            let mut shapes: BTreeMap<String, String> = BTreeMap::new();
            for target in rules.values() {
                if let (Some(suffix), Some(wood)) = (engine::suffix_of(target), engine::wood_in(target)) {
                    shapes.entry(suffix.to_string()).or_insert_with(|| wood.to_string());
                }
            }
            let label = (!shapes.is_empty()).then(|| engine::hierarchical_label(&shapes));
            vec![("swapped".into(), rules, label)]
        }
        5 => {
            let erase = job.rules.split_whitespace().map(|b| format!("{b} -> air")).collect::<Vec<_>>().join("\n");
            vec![("erased".into(), engine::parse_rules(&erase), None)]
        }
        6 => {
            let (swaps, kept) = engine::stone_swaps(&job.material, &job.stone);
            if swaps.is_empty() {
                return Err(format!("nothing to change: {} block(s) kept", kept.len()).into());
            }
            vec![(format!("stone_{}", job.material), swaps, None)]
        }
        _ => return Ok(()),
    };
    for (folder, rules, label) in versions {
        let mut bp = engine::read_bp(&data)?;
        engine::swap(&mut bp, &|name| rules.get(name).cloned());
        let label = if job.rename { label } else { None };
        if let Some(label) = label.as_deref() {
            bp.header = engine::rename_header(&bp.header, label, job.joined)?;
        }
        let relative = match label.as_deref() {
            Some(label) => rename_path(relative, label, job.joined),
            None => relative.to_path_buf(),
        };
        let target = job.output.join(&folder).join(&relative);
        if target == file {
            return Err("refusing to overwrite the original".into());
        }
        save(&target, &engine::write_bp(&bp)?)?;
        if job.also_schem {
            save(&target.with_extension("schem"), &engine::to_schem(&bp, job.schem_version, job.nest_v3)?)?;
        }
    }
    Ok(())
}

fn run(job: Job, log: Sender<String>) {
    let extension = if job.page == 9 { "schem" } else { "bp" };
    let mut files = Vec::new();
    if let Err(e) = find_files(&job.input, &job.output, extension, &mut files) {
        let _ = log.send(format!("Cannot read your blueprints: {e}"));
        return;
    }
    files.sort();
    if files.is_empty() {
        let _ = log.send(format!("No .{extension} files found in {}", job.input.display()));
        return;
    }
    let mut failed = 0;
    for file in &files {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let line = match process(&job, file) {
            Ok(()) => format!("Done: {name}"),
            Err(e) => {
                failed += 1;
                format!("FAILED {name}: {e}")
            }
        };
        let _ = log.send(line);
    }
    let _ = log.send(format!("Finished. {} files, {failed} failed.", files.len()));
}

struct App {
    job: Job,
    log: String,
    busy: Option<Receiver<String>>,
    textures: Textures,
    pack: String,
    viewer: Viewer,
    shapes: Vec<&'static str>,
    picks: PickState,
    blocks: Vec<String>,
    theme: String,
    font_size: f32,
    scale: f32,
    look_changed: bool,
}

fn folder_row(ui: &mut egui::Ui, label: &str, path: &mut PathBuf) {
    ui.horizontal(|ui| {
        ui.label(label);
        if icons::button(ui, Icon::Folder, "Browse...").clicked() {
            if let Some(picked) = rfd::FileDialog::new().pick_folder() {
                *path = picked;
            }
        }
        ui.monospace(path.display().to_string());
    });
}

fn icon(ui: &mut egui::Ui, textures: &mut Textures, ctx: &egui::Context, wood: &str, suffix: &str, size: f32) {
    if wood.starts_with('(') {
        return;
    }
    let handle = textures.get(ctx, wood, suffix, false);
    ui.add(egui::Image::new((handle.id(), egui::vec2(size, size))));
}

/// Captioned icons showing what a wood choice turns each shape into.
fn previews(ui: &mut egui::Ui, textures: &mut Textures, ctx: &egui::Context, wood: &str, suffixes: &[&str]) {
    ui.horizontal(|ui| {
        for suffix in suffixes {
            ui.vertical(|ui| {
                icon(ui, textures, ctx, wood, suffix, 32.0);
                ui.small(suffix.trim_start_matches('_').replace("fence_gate", "gate").replace("pressure_plate", "plate"));
            });
        }
    });
}

impl App {
    fn load_pack(&mut self, path: &Path) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        match std::fs::read(path) {
            Ok(data) => {
                let count = self.textures.load(data);
                if count > 0 {
                    self.log += &format!("Loaded {count} block textures from {name}\n");
                    self.pack = name;
                    self.blocks = self.textures.block_ids();
                } else {
                    self.log += "[WARN] No block textures found in that file.\n";
                }
            }
            Err(e) => self.log += &format!("[ERROR] Could not open textures: {e}\n"),
        }
    }

    /// Looks through the blueprint folder for the shapes it uses, for the styling page.
    fn scan_shapes(&mut self) {
        let mut files = Vec::new();
        if let Err(e) = find_files(&self.job.input, &self.job.output, "bp", &mut files) {
            self.log += &format!("Cannot read your blueprints: {e}\n");
            return;
        }
        let mut found: Vec<&'static str> = Vec::new();
        for file in &files {
            let Ok(data) = std::fs::read(file) else { continue };
            let Ok(bp) = engine::read_bp(&data) else { continue };
            for name in engine::palette_names(&bp) {
                if let Some(suffix) = engine::suffix_of(&name) {
                    if !found.contains(&suffix) {
                        found.push(suffix);
                    }
                }
            }
        }
        found.sort_by_key(|suffix| engine::SUFFIXES.iter().position(|known| known == suffix).unwrap_or(99));
        for suffix in &found {
            self.job.category.entry(suffix.to_string()).or_insert_with(|| KEEP.to_string());
        }
        self.log += &format!("Scanned {} file(s): found {} shapes.\n", files.len(), found.len());
        self.shapes = found;
    }

    fn scan_assets(&mut self) {
        let mut files = Vec::new();
        for extension in ["bp", "schem"] {
            let _ = find_files(&self.job.input, &self.job.output, extension, &mut files);
        }
        files.sort();
        self.viewer.files = files;
        self.viewer.picked = None;
        self.viewer.blocks.clear();
    }

    fn open_asset(&mut self, index: usize) {
        let Some(path) = self.viewer.files.get(index).cloned() else { return };
        let schem = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("schem"));
        let data = match std::fs::read(&path) {
            Ok(data) => data,
            Err(error) => {
                self.log += &format!("[ERROR] Viewer: {error}\n");
                return;
            }
        };
        match self.viewer.show(&data, schem) {
            Ok(()) => {
                self.viewer.picked = Some(index);
                self.log += &format!("Viewing {}\n", path.file_name().unwrap_or_default().to_string_lossy());
            }
            Err(error) => {
                self.viewer.picked = None;
                self.viewer.blocks.clear();
                self.log += &format!("[ERROR] Viewer: {error}\n");
            }
        }
    }

    fn save_rules(&mut self) {
        let text: String = engine::parse_rules(&self.job.rules).iter().map(|(a, b)| format!("{a} -> {b}\n")).collect();
        match std::fs::write(RULES_FILE, text) {
            Ok(()) => self.log += &format!("Saved rules to {RULES_FILE}\n"),
            Err(error) => self.log += &format!("[ERROR] Could not save rules: {error}\n"),
        }
    }

    fn load_rules(&mut self) {
        match std::fs::read_to_string(RULES_FILE) {
            Ok(text) => {
                self.job.rules = text;
                self.log += &format!("Loaded rules from {RULES_FILE}\n");
            }
            Err(_) => self.log += "[WARN] No saved rules yet. Use 'Save rules' first.\n",
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let mut finished = false;
        if let Some(rx) = &self.busy {
            loop {
                match rx.try_recv() {
                    Ok(line) => self.log += &(line + "\n"),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(_) => {
                        finished = true;
                        break;
                    }
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if finished {
            self.busy = None;
        }

        if self.look_changed {
            theme::apply(ctx, &theme::find(&self.theme), self.font_size, self.scale);
            theme::save(&self.theme, self.font_size, self.scale);
            self.look_changed = false;
        }

        egui::TopBottomPanel::top("look").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Theme:");
                let mut chosen = self.theme.clone();
                egui::ComboBox::from_id_salt("theme picker").selected_text(chosen.as_str()).show_ui(ui, |ui| {
                    for name in theme::names() {
                        ui.selectable_value(&mut chosen, name.to_string(), name);
                    }
                });
                if chosen != self.theme {
                    self.theme = chosen;
                    self.look_changed = true;
                }
                ui.separator();
                ui.spacing_mut().slider_width = 110.0;
                ui.label("Font size:");
                if ui.add(egui::Slider::new(&mut self.font_size, 8.0..=24.0).step_by(1.0)).changed() {
                    self.look_changed = true;
                }
                ui.separator();
                ui.label("Display scale:");
                if ui.add(egui::Slider::new(&mut self.scale, 0.75..=2.0).step_by(0.05)).changed() {
                    self.look_changed = true;
                }
                if icons::button(ui, Icon::Undo, "Reset look").clicked() {
                    self.theme = theme::DEFAULT_THEME.to_string();
                    self.font_size = theme::DEFAULT_FONT_SIZE;
                    self.scale = theme::DEFAULT_SCALE;
                    self.look_changed = true;
                }
            });
        });

        egui::SidePanel::left("side").show(ctx, |ui| {
            ui.heading("Krabaratos");
            let width = icons::menu_width(ui, &PAGES);
            for (i, name) in PAGES.iter().enumerate() {
                if icons::menu_row(ui, PAGE_ICONS[i], name, self.job.page == i, width).clicked() {
                    self.job.page = i;
                    self.picks.open = None;
                    if i == 1 {
                        self.job.leaves = MATCH.to_string();
                    }
                    if i == 2 {
                        self.job.wood = KEEP.to_string();
                        self.job.leaves = KEEP.to_string();
                    }
                    if i == 8 {
                        self.scan_assets();
                    }
                }
            }
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            let page = self.job.page;
            ui.heading(PAGES[page]);
            ui.label(egui::RichText::new(SUBTITLES[page]).color(theme::find(&self.theme).dim));
            let (input_label, output_label) = if page == 9 {
                ("Your .schem files:", "Save .bp files to:")
            } else {
                ("Your blueprints:", "Save results to:")
            };
            folder_row(ui, input_label, &mut self.job.input);
            folder_row(ui, output_label, &mut self.job.output);
            ui.horizontal(|ui| {
                ui.label("Block previews:");
                if icons::button(ui, Icon::Picture, "Open a pack or client jar...").clicked() {
                    let filter = rfd::FileDialog::new().add_filter("Resource pack or client jar", &["zip", "jar"]);
                    if let Some(picked) = filter.pick_file() {
                        self.load_pack(&picked);
                    }
                }
                ui.monospace(self.pack.as_str());
            });
            ui.separator();
            if page <= 3 {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.job.rename, "Rename files and titles to match the new wood");
                    ui.checkbox(&mut self.job.also_schem, "Also save a .schem copy of each file");
                });
            }
            let woods = engine::targets();
            // Every wood can be picked, the poplar colours included; azalea has no wood of its own.
            let structure: Vec<&str> = woods.iter().copied().filter(|w| !w.ends_with("azalea")).collect();
            // Poplar leaves come in red, orange and yellow; there is no plain "poplar leaves".
            let leaf_woods: Vec<&str> = woods.iter().copied().filter(|w| *w != "poplar").collect();
            match page {
                1 => {
                    let leaves: Vec<&str> = std::iter::once(MATCH).chain(leaf_woods.iter().copied()).collect();
                    ui.horizontal_wrapped(|ui| {
                        wood_picker(ui, "Wood", &mut self.job.wood, &structure, "_log", true, &mut self.picks, &mut self.textures, ctx);
                        wood_picker(ui, "Leaves", &mut self.job.leaves, &leaves, "_leaves", false, &mut self.picks, &mut self.textures, ctx);
                    });
                    ui.add_space(6.0);
                    previews(ui, &mut self.textures, ctx, &self.job.wood, &SHAPES);
                    ui.add_space(6.0);
                    let shown = if self.job.leaves == MATCH { self.job.wood.clone() } else { self.job.leaves.clone() };
                    previews(ui, &mut self.textures, ctx, &shown, &FOLIAGE);
                }
                2 => {
                    let structures: Vec<&str> = std::iter::once(KEEP).chain(structure.iter().copied()).collect();
                    let foliage: Vec<&str> = std::iter::once(KEEP).chain(leaf_woods.iter().copied()).collect();
                    ui.horizontal_wrapped(|ui| {
                        wood_picker(ui, "Structure", &mut self.job.wood, &structures, "_log", true, &mut self.picks, &mut self.textures, ctx);
                        wood_picker(ui, "Foliage", &mut self.job.leaves, &foliage, "_leaves", false, &mut self.picks, &mut self.textures, ctx);
                    });
                    ui.add_space(6.0);
                    let wood = if self.job.wood == KEEP { "oak".to_string() } else { self.job.wood.clone() };
                    previews(ui, &mut self.textures, ctx, &wood, &SHAPES);
                    ui.add_space(6.0);
                    let leaves = if self.job.leaves == KEEP { "oak".to_string() } else { self.job.leaves.clone() };
                    previews(ui, &mut self.textures, ctx, &leaves, &FOLIAGE);
                }
                3 => {
                    ui.horizontal(|ui| {
                        if icons::button(ui, Icon::Search, "Find wood in my blueprints").clicked() {
                            self.scan_shapes();
                        }
                        ui.label(format!("{} shapes found", self.shapes.len()));
                    });
                    let shapes = self.shapes.clone();
                    egui::ScrollArea::vertical().id_salt("shapes").max_height(260.0).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for suffix in shapes {
                                let leaves = ["_leaves", "_sapling", "_propagule"].contains(&suffix);
                                let stripped = ["_log", "_wood"].contains(&suffix);
                                let choices: Vec<&str> = std::iter::once(KEEP)
                                    .chain(if leaves { leaf_woods.iter().copied() } else { structure.iter().copied() })
                                    .collect();
                                let title = pretty(suffix.trim_start_matches('_'));
                                let value = self.job.category.entry(suffix.to_string()).or_insert_with(|| KEEP.to_string());
                                wood_picker(ui, &title, value, &choices, suffix, stripped, &mut self.picks, &mut self.textures, ctx);
                            }
                        });
                    });
                    ui.add_space(4.0);
                    previews(ui, &mut self.textures, ctx, "oak", &SHAPES);
                }
                4 => {
                    ui.label("Click a card to pick the block to replace, then pick what it becomes:");
                    let chosen: Vec<String> =
                        (!self.picks.from.is_empty()).then(|| self.picks.from.clone()).into_iter().collect();
                    if let Some(block) = block_grid(ui, "replace", &self.blocks, &chosen, &mut self.picks, &mut self.textures, ctx) {
                        self.picks.from = block;
                    }
                    let mut from = self.picks.from.clone();
                    let mut to = self.picks.to.clone();
                    let ready = !from.is_empty() && !to.is_empty();
                    let mut add = false;
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        block_picker(ui, "Replace From", "replace from", &mut from, &self.blocks, &mut self.picks, &mut self.textures, ctx);
                        ui.vertical(|ui| {
                            ui.add_space(20.0);
                            ui.label(egui::RichText::new("->").strong());
                        });
                        block_picker(ui, "Replace With", "replace with", &mut to, &self.blocks, &mut self.picks, &mut self.textures, ctx);
                        ui.vertical(|ui| {
                            ui.add_space(24.0);
                            add = ui.add_enabled_ui(ready, |ui| icons::button(ui, Icon::Plus, "Add rule")).inner.clicked();
                        });
                    });
                    self.picks.from = from.clone();
                    self.picks.to = to.clone();
                    if add {
                        if !self.job.rules.is_empty() && !self.job.rules.ends_with('\n') {
                            self.job.rules.push('\n');
                        }
                        self.job.rules.push_str(&format!("{from} -> {to}\n"));
                        self.picks.from.clear();
                        self.picks.to.clear();
                    }
                    ui.separator();
                    ui.label("One swap per line, for example: stone -> tuff");
                    ui.add(egui::TextEdit::multiline(&mut self.job.rules).desired_rows(5));
                    ui.horizontal(|ui| {
                        if icons::button(ui, Icon::Load, "Load rules").clicked() {
                            self.load_rules();
                        }
                        if icons::button(ui, Icon::Save, "Save rules").clicked() {
                            self.save_rules();
                        }
                        if icons::button(ui, Icon::Cross, "Clear").clicked() {
                            self.job.rules.clear();
                        }
                    });
                }
                5 => {
                    ui.label("Click a card to add it to the list, and click it again to take it back out:");
                    let chosen: Vec<String> = self
                        .job
                        .rules
                        .lines()
                        .map(|line| line.trim().to_string())
                        .filter(|line| !line.is_empty())
                        .collect();
                    if let Some(block) = block_grid(ui, "erase", &self.blocks, &chosen, &mut self.picks, &mut self.textures, ctx) {
                        if chosen.contains(&block) {
                            self.job.rules = chosen.iter().filter(|line| **line != block).cloned().collect::<Vec<_>>().join("\n");
                        } else {
                            if !self.job.rules.is_empty() && !self.job.rules.ends_with('\n') {
                                self.job.rules.push('\n');
                            }
                            self.job.rules.push_str(&format!("{block}\n"));
                        }
                    }
                    ui.separator();
                    ui.label("Blocks to remove, one per line, for example: glass");
                    ui.add(egui::TextEdit::multiline(&mut self.job.rules).desired_rows(5));
                }
                6 => stone_page(ui, &mut self.job, &mut self.picks, &mut self.textures, ctx),
                7 => {
                    ui.horizontal(|ui| {
                        ui.label("Sponge version:");
                        ui.selectable_value(&mut self.job.schem_version, 2, "2 (WorldPainter, WorldEdit)");
                        ui.selectable_value(&mut self.job.schem_version, 3, "3 (modern)");
                    });
                    let labels: Vec<&str> = std::iter::once(KEEP_NAME).chain(structure.iter().copied()).collect();
                    if self.job.rename_label.is_empty() {
                        self.job.rename_label = KEEP_NAME.to_string();
                    }
                    wood_picker(ui, "Rename label", &mut self.job.rename_label, &labels, "_log", true, &mut self.picks, &mut self.textures, ctx);
                    ui.add_space(4.0);
                    ui.checkbox(&mut self.job.joined, "Rename wood inside joined names, such as OakHouse (all modes)");
                    ui.checkbox(&mut self.job.nest_v3, "Version 3: nest entity data under Data (Sponge standard)");
                }
                8 => viewer_page(ui, self),
                9 => {
                    ui.label("Turns Sponge .schem files back into Axiom .bp blueprints. Entities are not copied.");
                }
                _ => {}
            }
            if page != 8 {
                let ready = self.busy.is_none() && self.job.input.is_dir() && !self.job.output.as_os_str().is_empty();
                if ui.add_enabled_ui(ready, |ui| icons::button(ui, Icon::Play, "Start")).inner.clicked() {
                    let (tx, rx) = channel();
                    let job = self.job.clone();
                    self.log.clear();
                    self.busy = Some(rx);
                    std::thread::spawn(move || run(job, tx));
                }
            }
            ui.separator();
            let log_colour = theme::find(&self.theme).dim;
            egui::ScrollArea::vertical().id_salt("log").stick_to_bottom(true).show(ui, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(self.log.as_str()).monospace().color(log_colour)));
            });
        });
    }
}

fn stone_page(ui: &mut egui::Ui, job: &mut Job, state: &mut PickState, textures: &mut Textures, ctx: &egui::Context) {
    let table = engine::stone_table();
    let families: Vec<String> = table.iter().map(|(name, _)| name.to_string()).collect();
    let stones: Vec<String> = table
        .iter()
        .flat_map(|(_, shapes)| shapes.iter().map(|(_, block)| format!("minecraft:{block}")))
        .collect();
    block_picker(ui, "New material", "stone material", &mut job.material, &families, state, textures, ctx);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if icons::button(ui, Icon::Check, "Select all").clicked() {
            job.stone = stones.clone();
        }
        if icons::button(ui, Icon::Cross, "Clear").clicked() {
            job.stone.clear();
        }
        ui.label(format!("{} block(s) chosen - click a card to add or remove it", job.stone.len()));
    });
    if let Some(block) = block_grid(ui, "stone blocks", &stones, &job.stone, state, textures, ctx) {
        if job.stone.contains(&block) {
            job.stone.retain(|chosen| *chosen != block);
        } else {
            job.stone.push(block);
        }
    }
}

fn viewer_page(ui: &mut egui::Ui, app: &mut App) {
    ui.horizontal(|ui| {
        if icons::button(ui, Icon::Redo, "Refresh list").clicked() {
            app.scan_assets();
        }
        ui.label(format!("{} file(s)", app.viewer.files.len()));
    });
    let files = app.viewer.files.clone();
    egui::ScrollArea::vertical().id_salt("assets").max_height(110.0).show(ui, |ui| {
        for (i, file) in files.iter().enumerate() {
            let name = file.file_name().unwrap_or_default().to_string_lossy().to_string();
            if ui.selectable_label(app.viewer.picked == Some(i), name).clicked() {
                app.open_asset(i);
            }
        }
    });
    if !app.viewer.note.is_empty() {
        ui.label(app.viewer.note.as_str());
    }
    app.viewer.draw(ui, &app.textures);
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--cli-schem") {
        std::process::exit(cli_schem(&args));
    }
    let job = Job {
        page: 1,
        input: PathBuf::new(),
        output: PathBuf::new(),
        wood: "oak".into(),
        leaves: MATCH.into(),
        rules: String::new(),
        category: BTreeMap::new(),
        material: "deepslate_bricks".into(),
        stone: Vec::new(),
        schem_version: 2,
        rename: true,
        also_schem: false,
        rename_label: String::new(),
        joined: false,
        nest_v3: true,
    };
    let (theme_name, font_size, scale) = theme::load();
    let mut textures = Textures::new();
    let count = textures.load_bundled();
    let blocks = textures.block_ids();
    let pack = if count > 0 { "textures.zip (bundled)".to_string() } else { "none".to_string() };
    let log = if count > 0 { format!("Loaded {count} block textures from textures.zip\n") } else { String::new() };
    let app = App {
        job,
        log,
        busy: None,
        textures,
        pack,
        viewer: Viewer::new(),
        shapes: Vec::new(),
        picks: PickState::new(),
        blocks,
        theme: theme_name,
        font_size,
        scale,
        look_changed: true,
    };
    let mut window = egui::ViewportBuilder::default()
        .with_inner_size([1040.0, 700.0])
        .with_min_inner_size([860.0, 560.0])
        // Matches KrabaratosAssetTool.desktop, so the dock and menu show its icon.
        .with_app_id(APP_ID);
    if let Some(icon) = textures::icon_from_png(include_bytes!("../icon.png"), 256) {
        window = window.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport: window, ..Default::default() };
    eframe::run_native(
        "Krabaratos Asset Tool",
        options,
        Box::new(move |cc| {
            theme::install_fonts(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}

/// Batch export without the window:
/// `--cli-schem --input-bp DIR --output-schem DIR --schem-version 2|3`.
fn cli_schem(args: &[String]) -> i32 {
    let mut input = PathBuf::from("./input_bp");
    let mut output = PathBuf::from("./output_schem");
    let mut version: u8 = 2;
    let mut at = 0;
    while at < args.len() {
        match args[at].as_str() {
            "--input-bp" => {
                if let Some(value) = args.get(at + 1) {
                    input = PathBuf::from(value);
                    at += 1;
                }
            }
            "--output-schem" => {
                if let Some(value) = args.get(at + 1) {
                    output = PathBuf::from(value);
                    at += 1;
                }
            }
            "--schem-version" => {
                if let Some(value) = args.get(at + 1) {
                    version = value.parse().unwrap_or(2);
                    at += 1;
                }
            }
            _ => {}
        }
        at += 1;
    }
    let mut files = Vec::new();
    if let Err(error) = find_files(&input, Path::new(""), "bp", &mut files) {
        eprintln!("Cannot read {}: {error}", input.display());
        return 1;
    }
    files.sort();
    let mut failed = 0;
    for file in &files {
        let relative = file.strip_prefix(&input).unwrap_or(file);
        let target = output.join(relative).with_extension("schem");
        let done = (|| -> engine::Res<()> {
            let data = std::fs::read(file)?;
            let bp = engine::read_bp(&data)?;
            save(&target, &engine::to_schem(&bp, version, true)?)
        })();
        match done {
            Ok(()) => println!("[OK] {}", target.display()),
            Err(error) => {
                failed += 1;
                eprintln!("[ERROR] {}: {error}", relative.display());
            }
        }
    }
    println!("Finished: {} file(s), {failed} failed", files.len());
    if failed == 0 { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fastnbt::{ByteArray, LongArray, Value};
    use flate2::{write::GzEncoder, Compression};
    use std::io::Write;

    fn block(name: &str) -> Value {
        Value::Compound(HashMap::from([("Name".to_string(), Value::String(name.to_string()))]))
    }

    /// A blueprint with oak planks, oak stairs and stone stairs side by side.
    fn write_blueprint(path: &Path) {
        let palette = Value::List(vec![
            block("minecraft:air"),
            block("minecraft:oak_planks"),
            block("minecraft:oak_stairs"),
            block("minecraft:stone_stairs"),
        ]);
        let mut longs = vec![0i64; 256];
        longs[0] = 1 | (2 << 4) | (3 << 8);
        let states = Value::Compound(HashMap::from([
            ("palette".to_string(), palette),
            ("data".to_string(), Value::LongArray(LongArray::new(longs))),
        ]));
        let region = Value::Compound(HashMap::from([
            ("X".to_string(), Value::Int(0)),
            ("Y".to_string(), Value::Int(0)),
            ("Z".to_string(), Value::Int(0)),
            ("BlockStates".to_string(), states),
        ]));
        let root = HashMap::from([
            ("BlockRegion".to_string(), Value::List(vec![region])),
            ("DataVersion".to_string(), Value::Int(1)),
        ]);
        let bp = engine::Bp { header: Vec::new(), thumb: Vec::new(), root };
        std::fs::write(path, engine::write_bp(&bp).unwrap()).unwrap();
    }

    fn names(path: &Path) -> Vec<String> {
        let data = std::fs::read(path).unwrap();
        engine::palette_names(&engine::read_bp(&data).unwrap())
    }

    #[test]
    fn renaming_and_schem_copies() {
        let dir = std::env::temp_dir().join("krabaratos_rename_test");
        let _ = std::fs::remove_dir_all(&dir);
        let input = dir.join("in");
        std::fs::create_dir_all(&input).unwrap();
        let file = input.join("oak_house.bp");
        write_blueprint(&file);
        let output = dir.join("out");
        let mut job = Job {
            page: 1,
            input: input.clone(),
            output: output.clone(),
            wood: "spruce".into(),
            leaves: MATCH.into(),
            rules: String::new(),
            category: BTreeMap::new(),
            material: "deepslate_bricks".into(),
            stone: Vec::new(),
            schem_version: 3,
            rename: true,
            also_schem: true,
            rename_label: String::new(),
            joined: false,
            nest_v3: true,
        };
        process(&job, &file).unwrap();
        assert!(output.join("spruce").join("spruce_house.bp").is_file(), "renamed blueprint");
        assert!(output.join("spruce").join("spruce_house.schem").is_file(), "schem copy");
        assert!(!output.join("spruce").join("oak_house.bp").exists(), "old name should be gone");

        job.rename = false;
        job.also_schem = false;
        process(&job, &file).unwrap();
        assert!(output.join("spruce").join("oak_house.bp").is_file(), "name kept when renaming is off");

        // The export page takes a label of its own.
        job.page = 7;
        job.rename_label = "cherry".into();
        process(&job, &file).unwrap();
        assert!(output.join("cherry_house.schem").is_file(), "renamed schematic");
    }

    #[test]
    fn stripped_wood_runs_through_every_mode() {
        let dir = std::env::temp_dir().join("krabaratos_stripped_test");
        let _ = std::fs::remove_dir_all(&dir);
        let input = dir.join("in");
        std::fs::create_dir_all(&input).unwrap();
        let file = input.join("house.bp");
        // An oak log next to oak planks.
        let palette = Value::List(vec![
            block("minecraft:air"),
            block("minecraft:oak_log"),
            block("minecraft:oak_planks"),
        ]);
        let mut longs = vec![0i64; 256];
        longs[0] = 1 | (2 << 4);
        let states = Value::Compound(HashMap::from([
            ("palette".to_string(), palette),
            ("data".to_string(), Value::LongArray(LongArray::new(longs))),
        ]));
        let region = Value::Compound(HashMap::from([
            ("X".to_string(), Value::Int(0)),
            ("Y".to_string(), Value::Int(0)),
            ("Z".to_string(), Value::Int(0)),
            ("BlockStates".to_string(), states),
        ]));
        let root = HashMap::from([
            ("BlockRegion".to_string(), Value::List(vec![region])),
            ("DataVersion".to_string(), Value::Int(1)),
        ]);
        let bp = engine::Bp { header: Vec::new(), thumb: Vec::new(), root };
        std::fs::write(&file, engine::write_bp(&bp).unwrap()).unwrap();

        let output = dir.join("out");
        let mut job = Job {
            page: 1,
            input: input.clone(),
            output: output.clone(),
            wood: "stripped_spruce".into(),
            leaves: MATCH.into(),
            rules: String::new(),
            category: BTreeMap::new(),
            material: "deepslate_bricks".into(),
            stone: Vec::new(),
            schem_version: 3,
            rename: false,
            also_schem: false,
            rename_label: String::new(),
            joined: false,
            nest_v3: true,
        };

        // Wood Unifier: logs come out stripped, planks stay planks.
        process(&job, &file).unwrap();
        let unified = names(&output.join("stripped_spruce").join("house.bp"));
        assert!(unified.contains(&"minecraft:stripped_spruce_log".to_string()), "{unified:?}");
        assert!(unified.contains(&"minecraft:spruce_planks".to_string()), "{unified:?}");

        // Palette Mixer: the structure wood is stripped, the leaves are left alone.
        job.page = 2;
        job.wood = "stripped_birch".into();
        job.leaves = KEEP.into();
        process(&job, &file).unwrap();
        let mixed = names(&output.join("mix_stripped_birch").join("house.bp"));
        assert!(mixed.contains(&"minecraft:stripped_birch_log".to_string()), "{mixed:?}");
        assert!(mixed.contains(&"minecraft:birch_planks".to_string()), "{mixed:?}");

        // Part-by-Part Styling: the log row takes a stripped wood of its own.
        job.page = 3;
        job.category = BTreeMap::from([("_log".to_string(), "stripped_jungle".to_string())]);
        process(&job, &file).unwrap();
        let picked = names(&output.join("variant_stripped_jungle").join("house.bp"));
        assert!(picked.contains(&"minecraft:stripped_jungle_log".to_string()), "{picked:?}");
        assert!(picked.contains(&"minecraft:oak_planks".to_string()), "{picked:?}");
    }

    #[test]
    fn imports_a_schematic_written_by_other_tools() {
        // A v2 file the way bloxelizer writes them: the root tag is named "Schematic",
        // states carry properties, and Entities / Offset are missing entirely.
        let palette = Value::Compound(HashMap::from([
            ("minecraft:air".to_string(), Value::Int(0)),
            ("minecraft:oak_planks".to_string(), Value::Int(1)),
            ("minecraft:oak_stairs[facing=north,half=bottom]".to_string(), Value::Int(2)),
        ]));
        let root = Value::Compound(HashMap::from([
            ("Version".to_string(), Value::Int(2)),
            ("DataVersion".to_string(), Value::Int(4786)),
            ("Width".to_string(), Value::Short(3)),
            ("Height".to_string(), Value::Short(1)),
            ("Length".to_string(), Value::Short(1)),
            ("PaletteMax".to_string(), Value::Int(3)),
            ("Palette".to_string(), palette),
            ("BlockData".to_string(), Value::ByteArray(ByteArray::new(vec![0, 1, 2]))),
            ("BlockEntities".to_string(), Value::List(Vec::new())),
            (
                "Metadata".to_string(),
                Value::Compound(HashMap::from([(
                    "Author".to_string(),
                    Value::String("bloxelizer".to_string()),
                )])),
            ),
        ]));
        let body = fastnbt::to_bytes(&root).unwrap();
        let mut named = vec![0x0A, 0x00, 0x09];
        named.extend_from_slice(b"Schematic");
        named.extend_from_slice(&body[3..]);
        let mut packer = GzEncoder::new(Vec::new(), Compression::default());
        packer.write_all(&named).unwrap();
        let schem = packer.finish().unwrap();

        let (size, blocks) = engine::read_blocks(&schem, true).unwrap();
        assert_eq!((size, blocks.len()), (vec![2, 1, 1], 2));
        let bp = engine::from_schem(&schem, "house").unwrap();
        assert!(engine::palette_names(&bp).contains(&"minecraft:oak_planks".to_string()));
        let (_, back) = engine::read_blocks(&engine::write_bp(&bp).unwrap(), false).unwrap();
        assert!(
            back.iter().any(|(_, name)| name == "minecraft:oak_stairs[facing=north,half=bottom]"),
            "properties should survive: {back:?}"
        );
    }

    #[test]
    fn pickers_draw_a_frame() {
        let mut textures = Textures::new();
        assert!(textures.load_bundled() > 1000);
        let blocks = textures.block_ids();
        let mut state = PickState::new();
        let mut wood = "oak".to_string();
        let mut value = String::new();
        let ctx = egui::Context::default();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if let Some(block) = block_grid(ui, "test grid", &blocks, &[], &mut state, &mut textures, ctx) {
                    value = block;
                }
                wood_picker(ui, "Wood", &mut wood, &["oak", "spruce"], "_planks", true, &mut state, &mut textures, ctx);
                block_picker(ui, "with", "with", &mut value, &blocks, &mut state, &mut textures, ctx);
            });
        });
        assert!(!output.shapes.is_empty(), "the grid should draw");

        // Open both popups and draw again so their grids are exercised as well.
        state.open = Some("Wood".to_string());
        let opened = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                wood_picker(ui, "Wood", &mut wood, &["oak", "spruce"], "_planks", true, &mut state, &mut textures, ctx);
            });
        });
        assert!(!opened.shapes.is_empty(), "the popup grid should draw");
        state.open = Some("with".to_string());
        let popup = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                block_picker(ui, "with", "with", &mut value, &blocks, &mut state, &mut textures, ctx);
            });
        });
        assert!(!popup.shapes.is_empty(), "the block popup should draw");
    }

    #[test]
    fn every_wood_choice_is_offered() {
        let woods = engine::targets();
        let structure: Vec<&str> = woods.iter().copied().filter(|w| !w.ends_with("azalea")).collect();
        // Every wood family can be picked as the structure, the poplar colours included.
        for wood in ["oak", "spruce", "pale_oak", "poplar", "bamboo", "crimson", "warped", "red_poplar", "orange_poplar", "yellow_poplar"] {
            assert!(structure.contains(&wood), "{wood} should be pickable");
        }
        assert!(!structure.contains(&"azalea"));
        // Leaves come in red, orange and yellow poplar; there is no plain poplar leaves.
        let leaf_woods: Vec<&str> = woods.iter().copied().filter(|w| *w != "poplar").collect();
        assert!(!leaf_woods.contains(&"poplar"));
        for colour in ["red_poplar", "orange_poplar", "yellow_poplar"] {
            assert!(leaf_woods.contains(&colour), "{colour} leaves should be pickable");
        }
        // Stripped wood is a choice in every mode that picks a wood.
        assert_eq!(engine::split_choice("stripped_pale_oak"), ("pale_oak", true));
        assert_eq!(pretty("stripped_pale_oak"), "Stripped Pale Oak");
        assert_eq!(pretty("minecraft:mossy_stone_bricks"), "Mossy Stone Bricks");
    }

    #[test]
    fn viewer_draws_a_frame() {
        let dir = std::env::temp_dir().join("krabaratos_viewer_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("house.bp");
        write_blueprint(&path);
        let mut viewer = Viewer::new();
        viewer.show(&std::fs::read(&path).unwrap(), false).unwrap();
        assert_eq!(viewer.blocks.len(), 3);
        let textures = Textures::new();
        let ctx = egui::Context::default();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| viewer.draw(ui, &textures));
        });
        assert!(!output.shapes.is_empty(), "the preview should draw something");
        assert!(viewer.note.is_empty());
    }

    #[test]
    fn every_mode_writes_its_output() {
        let dir = std::env::temp_dir().join("krabaratos_modes_test");
        let _ = std::fs::remove_dir_all(&dir);
        let input = dir.join("in");
        std::fs::create_dir_all(&input).unwrap();
        let file = input.join("house.bp");
        write_blueprint(&file);
        let output = dir.join("out");
        let mut job = Job {
            page: 0,
            input: input.clone(),
            output: output.clone(),
            wood: "spruce".into(),
            leaves: MATCH.into(),
            rules: String::new(),
            category: BTreeMap::new(),
            material: "deepslate_bricks".into(),
            stone: Vec::new(),
            schem_version: 3,
            rename: false,
            also_schem: false,
            rename_label: String::new(),
            joined: false,
            nest_v3: true,
        };

        // 0 Variant Studio
        process(&job, &file).unwrap();
        assert!(names(&output.join("spruce").join("house.bp")).contains(&"minecraft:spruce_planks".to_string()));

        // 1 Wood Unifier with matched leaves
        job.page = 1;
        job.wood = "birch".into();
        process(&job, &file).unwrap();
        assert!(names(&output.join("birch").join("house.bp")).contains(&"minecraft:birch_stairs".to_string()));

        // 2 Palette Mixer
        job.page = 2;
        job.wood = "spruce".into();
        job.leaves = "cherry".into();
        process(&job, &file).unwrap();
        assert!(names(&output.join("mix_spruce_cherry_leaves").join("house.bp"))
            .contains(&"minecraft:spruce_planks".to_string()));

        // 3 Part-by-Part Styling
        job.page = 3;
        job.category = BTreeMap::from([("_planks".to_string(), "jungle".to_string())]);
        process(&job, &file).unwrap();
        assert!(names(&output.join("variant_jungle").join("house.bp"))
            .contains(&"minecraft:jungle_planks".to_string()));

        // 4 Block Replacer and 5 Block Eraser
        job.page = 4;
        job.rules = "oak_planks -> birch_planks".into();
        process(&job, &file).unwrap();
        assert!(names(&output.join("swapped").join("house.bp")).contains(&"minecraft:birch_planks".to_string()));
        job.page = 5;
        job.rules = "oak_stairs".into();
        process(&job, &file).unwrap();
        assert!(!names(&output.join("erased").join("house.bp")).contains(&"minecraft:oak_stairs".to_string()));

        // 6 Stone Workshop keeps the shape
        job.page = 6;
        job.stone = vec!["minecraft:stone_stairs".into()];
        process(&job, &file).unwrap();
        assert!(names(&output.join("stone_deepslate_bricks").join("house.bp"))
            .contains(&"minecraft:deepslate_brick_stairs".to_string()));

        // 7 Schematic Export, both versions, then 9 Blueprint Import back
        job.page = 7;
        for version in [2u8, 3u8] {
            job.schem_version = version;
            process(&job, &file).unwrap();
            let schem = std::fs::read(output.join("house.schem")).unwrap();
            assert_eq!(schem[..2], [0x1f, 0x8b], "version {version} should be gzipped");
            let (size, blocks) = engine::read_blocks(&schem, true).unwrap();
            assert_eq!((size, blocks.len()), (vec![3, 1, 1], 3), "version {version}");
        }
        let schem_in = dir.join("schem");
        std::fs::create_dir_all(&schem_in).unwrap();
        std::fs::copy(output.join("house.schem"), schem_in.join("house.schem")).unwrap();
        job.page = 9;
        job.input = schem_in.clone();
        job.output = dir.join("bp_out");
        process(&job, &schem_in.join("house.schem")).unwrap();
        let back = names(&dir.join("bp_out").join("house.bp"));
        assert!(back.contains(&"minecraft:oak_planks".to_string()), "{back:?}");
        assert!(back.contains(&"minecraft:stone_stairs".to_string()), "{back:?}");
    }
}

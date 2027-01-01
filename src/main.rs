#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod engine;

use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

const PAGES: [&str; 5] = ["All Wood Versions", "Wood Unifier", "Block Replacer", "Block Eraser", "Schematic Export"];

#[derive(Clone)]
struct Job {
    page: usize,
    input: PathBuf,
    output: PathBuf,
    wood: String,
    leaves: String,
    rules: String,
}

fn find_bp(dir: &Path, skip: &Path, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            if path != skip {
                find_bp(&path, skip, found)?;
            }
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("bp")) {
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

fn process(job: &Job, file: &Path) -> engine::Res<()> {
    let data = std::fs::read(file)?;
    let relative = file.strip_prefix(&job.input)?;
    if job.page == 4 {
        return save(&job.output.join(relative).with_extension("schem"), &engine::to_schem(&engine::read_bp(&data)?)?);
    }
    let versions: Vec<(String, std::collections::HashMap<String, String>)> = match job.page {
        0 => engine::targets().iter().map(|w| {
            let wood = if w.ends_with("_poplar") { "poplar" } else if w.ends_with("azalea") { "oak" } else { w };
            (w.to_string(), engine::wood_rules(wood, w))
        }).collect(),
        1 => vec![(format!("{}_{}_leaves", job.wood, job.leaves), engine::wood_rules(&job.wood, &job.leaves))],
        2 => vec![("swapped".into(), engine::parse_rules(&job.rules))],
        _ => {
            let erase = job.rules.split_whitespace().map(|b| format!("{b} -> air")).collect::<Vec<_>>().join("\n");
            vec![("erased".into(), engine::parse_rules(&erase))]
        }
    };
    for (folder, rules) in versions {
        let mut bp = engine::read_bp(&data)?;
        engine::swap(&mut bp, &|name| rules.get(name).cloned());
        let target = job.output.join(folder).join(relative);
        if target == file {
            return Err("refusing to overwrite the original".into());
        }
        save(&target, &engine::write_bp(&bp)?)?;
    }
    Ok(())
}

fn run(job: Job, log: Sender<String>) {
    let mut files = Vec::new();
    if let Err(e) = find_bp(&job.input, &job.output, &mut files) {
        let _ = log.send(format!("Cannot read your blueprints: {e}"));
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
}

fn folder_row(ui: &mut egui::Ui, label: &str, path: &mut PathBuf) {
    ui.horizontal(|ui| {
        ui.label(label);
        if ui.button("Browse...").clicked() {
            if let Some(picked) = rfd::FileDialog::new().pick_folder() {
                *path = picked;
            }
        }
        ui.monospace(path.display().to_string());
    });
}

fn wood_picker(ui: &mut egui::Ui, label: &str, value: &mut String, choices: &[&str]) {
    egui::ComboBox::from_label(label).selected_text(value.clone()).show_ui(ui, |ui| {
        for choice in choices {
            ui.selectable_value(value, choice.to_string(), *choice);
        }
    });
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

        egui::SidePanel::left("side").show(ctx, |ui| {
            ui.heading("Krabaratos");
            for (i, name) in PAGES.iter().enumerate() {
                ui.selectable_value(&mut self.job.page, i, *name);
            }
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading(PAGES[self.job.page]);
            folder_row(ui, "Your blueprints:", &mut self.job.input);
            folder_row(ui, "Save results to:", &mut self.job.output);
            ui.separator();
            let woods = engine::targets();
            let structure: Vec<&str> = woods.iter().copied().filter(|w| !w.ends_with("_poplar") && !w.ends_with("azalea")).collect();
            match self.job.page {
                1 => {
                    wood_picker(ui, "Wood", &mut self.job.wood, &structure);
                    wood_picker(ui, "Leaves", &mut self.job.leaves, &woods);
                }
                2 => {
                    ui.label("One swap per line, for example: stone -> tuff");
                    ui.add(egui::TextEdit::multiline(&mut self.job.rules).desired_rows(8));
                }
                3 => {
                    ui.label("Blocks to remove, one per line, for example: glass");
                    ui.add(egui::TextEdit::multiline(&mut self.job.rules).desired_rows(8));
                }
                _ => {}
            }
            let ready = self.busy.is_none() && self.job.input.is_dir() && !self.job.output.as_os_str().is_empty();
            if ui.add_enabled(ready, egui::Button::new("Start")).clicked() {
                let (tx, rx) = channel();
                let job = self.job.clone();
                self.log.clear();
                self.busy = Some(rx);
                std::thread::spawn(move || run(job, tx));
            }
            ui.separator();
            egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| ui.monospace(self.log.as_str()));
        });
    }
}

fn main() -> eframe::Result {
    let job = Job {
        page: 0,
        input: PathBuf::new(),
        output: PathBuf::new(),
        wood: "oak".into(),
        leaves: "oak".into(),
        rules: String::new(),
    };
    let app = App { job, log: String::new(), busy: None };
    eframe::run_native("Krabaratos Asset Tool", eframe::NativeOptions::default(), Box::new(move |_| Ok(Box::new(app))))
}

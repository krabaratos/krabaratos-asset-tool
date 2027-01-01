//! Block previews: the PNG textures of a resource pack, either the bundled
//! `textures.zip` or a pack / client jar the user picks.

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use flate2::read::DeflateDecoder;
use std::collections::{BTreeSet, HashMap};
use std::io::Read;

/// Baked in at build time, the same pack the Python tool ships with.
pub const BUNDLED: &[u8] = include_bytes!("../textures.zip");

const DIR: &str = "assets/minecraft/textures/";
const BLOCKS: &str = "assets/minecraft/textures/block/";
const NETHER: [&str; 2] = ["crimson", "warped"];
const POPLAR_LEAVES: [&str; 3] = ["red_poplar", "orange_poplar", "yellow_poplar"];
const TILE: usize = 32;
/// Leaves are grey in most packs, with a little colour noise, so they count as grey
/// while their channels stay this close together.
const GREY_SPREAD: u8 = 12;

type Key = (String, String, bool);
type Tile = [u8; TILE * TILE * 4];

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

struct Entry {
    method: u16,
    packed: usize,
    size: usize,
    offset: usize,
}

/// Just enough of the zip format to pull files out of a resource pack.
struct Pack {
    data: Vec<u8>,
    entries: HashMap<String, Entry>,
}

impl Pack {
    fn open(data: Vec<u8>) -> Option<Pack> {
        let last = data.len().checked_sub(22)?;
        let end = (last.saturating_sub(0xFFFF)..=last).rev().find(|&at| data.get(at..at + 4) == Some(&b"PK\x05\x06"[..]))?;
        let count = u16_at(&data, end + 10)? as usize;
        let mut at = u32_at(&data, end + 16)? as usize;
        let mut entries = HashMap::new();
        for _ in 0..count {
            if data.get(at..at + 4) != Some(&b"PK\x01\x02"[..]) {
                break;
            }
            let name = u16_at(&data, at + 28)? as usize;
            let extra = u16_at(&data, at + 30)? as usize;
            let comment = u16_at(&data, at + 32)? as usize;
            let entry = Entry {
                method: u16_at(&data, at + 10)?,
                packed: u32_at(&data, at + 20)? as usize,
                size: u32_at(&data, at + 24)? as usize,
                offset: u32_at(&data, at + 42)? as usize,
            };
            let path = String::from_utf8_lossy(data.get(at + 46..at + 46 + name)?).into_owned();
            entries.insert(path, entry);
            at += 46 + name + extra + comment;
        }
        Some(Pack { data, entries })
    }

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        let entry = self.entries.get(name)?;
        let head = entry.offset;
        if self.data.get(head..head + 4) != Some(&b"PK\x03\x04"[..]) {
            return None;
        }
        let start = head + 30 + u16_at(&self.data, head + 26)? as usize + u16_at(&self.data, head + 28)? as usize;
        let raw = self.data.get(start..start + entry.packed)?;
        match entry.method {
            0 => Some(raw.to_vec()),
            8 => {
                let mut out = Vec::with_capacity(entry.size);
                DeflateDecoder::new(raw).read_to_end(&mut out).ok()?;
                Some(out)
            }
            _ => None,
        }
    }
}

/// Decodes a PNG to 8 bit RGBA; only the first frame of an animation is used.
fn decode(png: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (width, height) = (info.width as usize, info.height as usize);
    let pixels = &buf[..info.buffer_size()];
    let mut out = Vec::with_capacity(width * height * 4);
    match reader.output_color_type().0 {
        png::ColorType::Rgba => out.extend_from_slice(pixels),
        png::ColorType::Rgb => {
            for px in pixels.chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 0xFF]);
            }
        }
        _ => return None,
    }
    Some((width, height, out))
}

/// Splits a picker choice such as `stripped_spruce` into the wood and the stripped flag.
fn choice_of(choice: &str, stripped: bool) -> (&str, bool) {
    match choice.strip_prefix("stripped_") {
        Some(wood) => (wood, true),
        None => (choice, stripped),
    }
}

/// Texture files to try for one block, best first.
fn names(choice: &str, suffix: &str, stripped: bool) -> Vec<String> {
    let leaf = suffix == "_leaves";
    let wood = if POPLAR_LEAVES.contains(&choice) && !leaf { "poplar" } else { choice };
    let pre = if stripped { "stripped_" } else { "" };
    let planks = format!("block/{wood}_planks");
    if leaf {
        let special = match wood {
            "crimson" => "nether_wart_block",
            "warped" => "warped_wart_block",
            "bamboo" => "bamboo_stalk",
            _ => return vec![format!("block/{wood}_leaves")],
        };
        return vec![format!("block/{special}")];
    }
    match suffix {
        "_log" | "_wood" if wood == "bamboo" => {
            vec![if suffix == "_wood" { "block/bamboo_mosaic".into() } else { format!("block/{pre}bamboo_block") }]
        }
        "_log" | "_wood" => vec![format!("block/{pre}{wood}_{}", if NETHER.contains(&wood) { "stem" } else { "log" })],
        "_sapling" | "_propagule" => match wood {
            "crimson" | "warped" => vec![format!("block/{wood}_fungus")],
            "bamboo" => vec!["block/bamboo_stage0".into()],
            "mangrove" => vec!["item/mangrove_propagule".into(), "block/mangrove_propagule".into()],
            _ => vec![format!("item/{wood}_sapling"), format!("block/{wood}_sapling")],
        },
        "_door" => vec![format!("item/{wood}_door"), format!("block/{wood}_door_bottom"), planks],
        "_trapdoor" | "_shelf" => vec![format!("block/{wood}{suffix}"), planks],
        "_boat" | "_raft" | "_chest_boat" | "_chest_raft" => {
            let kind = if wood == "bamboo" { suffix[1..].replace("boat", "raft") } else { suffix[1..].replace("raft", "boat") };
            vec![format!("item/{wood}_{kind}"), planks]
        }
        _ if suffix.contains("sign") => {
            let kind = if suffix.contains("hanging") { "hanging_sign" } else { "sign" };
            vec![format!("item/{wood}_{kind}"), planks]
        }
        _ => vec![planks],
    }
}

/// Decodes a PNG into a window icon, scaled to `size` square.
pub fn icon_from_png(png: &[u8], size: usize) -> Option<egui::IconData> {
    let (width, height, pixels) = decode(png)?;
    if width == 0 || height == 0 {
        return None;
    }
    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let at = ((y * height / size) * width + x * width / size) * 4;
            let out = (y * size + x) * 4;
            rgba[out..out + 4].copy_from_slice(&pixels[at..at + 4]);
        }
    }
    Some(egui::IconData { rgba, width: size as u32, height: size as u32 })
}

/// Scales decoded RGBA pixels to a 32x32 tile, nearest neighbour.
fn scale_tile(pixels: &[u8], width: usize, height: usize) -> Tile {
    let mut tile = [0u8; TILE * TILE * 4];
    let size = width.min(height);
    if size == 0 {
        return tile;
    }
    for y in 0..TILE {
        for x in 0..TILE {
            let at = ((y * size / TILE) * width + x * size / TILE) * 4;
            let out = (y * TILE + x) * 4;
            tile[out..out + 4].copy_from_slice(&pixels[at..at + 4]);
        }
    }
    tile
}

/// Turns a texture file name into a block name, dropping endings like `_top` or `_stage2`.
fn shorten_texture(texture: &str) -> String {
    const ENDS: [&str; 13] = [
        "_side", "_top", "_bottom", "_front", "_back", "_end", "_lower", "_upper", "_inner", "_outer", "_on", "_off", "_open",
    ];
    let mut name = texture.to_string();
    loop {
        let mut shorter = None;
        for end in ENDS {
            if let Some(rest) = name.strip_suffix(end) {
                if !rest.is_empty() {
                    shorter = Some(rest.to_string());
                    break;
                }
            }
        }
        if shorter.is_none() {
            let cut = name.trim_end_matches(|c: char| c.is_ascii_digit());
            if cut.len() < name.len() {
                let cut = cut.strip_suffix("stage").or_else(|| cut.strip_suffix('_')).unwrap_or(cut);
                if !cut.is_empty() && cut.len() < name.len() {
                    shorter = Some(cut.to_string());
                }
            }
        }
        match shorter {
            Some(next) => name = next,
            None => return name,
        }
    }
}

/// Blocks that cannot be placed in a build, so the pickers leave them out.
fn non_building(block: &str) -> bool {
    let name = block.split(':').next_back().unwrap_or(block);
    const ENDS: [&str; 22] = [
        "air", "water", "lava", "fire", "_portal", "end_gateway", "piston_head", "moving_piston", "_torch", "lever",
        "repeater", "comparator", "redstone_wire", "tripwire", "_rail", "_head", "_skull", "bubble_column", "barrier",
        "structure_void", "structure_block", "jigsaw",
    ];
    const STARTS: [&str; 4] = ["potted_", "wheat", "carrots", "potatoes"];
    ENDS.iter().any(|end| name == *end || name.ends_with(end))
        || STARTS.iter().any(|start| name.starts_with(start))
        // Crop stems are left out, but the crimson and warped stems are wood and stay in.
        || [
            "beetroots", "cocoa", "nether_wart", "_banner", "_bed", "_candle_cake", "frosted_ice", "_crop",
            "pumpkin_stem", "melon_stem",
        ]
        .iter()
        .any(|end| name == *end || name.ends_with(end))
        || name == "light"
        || name.ends_with("command_block")
}

/// Blocks the wood map lists that Minecraft does not have: only logs and wood can be
/// stripped, poplar leaves come in red, orange and yellow rather than plain poplar,
/// and only mangrove has a propagule.
fn not_a_block(block: &str) -> bool {
    let name = block.split(':').next_back().unwrap_or(block);
    const LOGS: [&str; 5] = ["_log", "_wood", "_stem", "_hyphae", "_block"];
    if name.starts_with("stripped_") && !LOGS.iter().any(|end| name.ends_with(end)) {
        return true;
    }
    const LEAVES: [&str; 13] = [
        "oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak",
        "red_poplar", "orange_poplar", "yellow_poplar", "azalea",
    ];
    if let Some(wood) = name.strip_suffix("_leaves") {
        let wood = wood.strip_prefix("flowering_").unwrap_or(wood);
        return !LEAVES.contains(&wood);
    }
    if let Some(wood) = name.strip_suffix("_propagule") {
        return wood != "mangrove";
    }
    if let Some(wood) = name.strip_suffix("_sapling") {
        return ["mangrove", "crimson", "warped"].contains(&wood);
    }
    false
}

/// Mean colour of RGBA pixels, sampling every `step` pixels so big images stay quick.
fn average(pixels: &[u8], step: usize) -> [u8; 3] {
    let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
    for px in pixels.chunks_exact(4).step_by(step) {
        if px[3] == 0 {
            continue;
        }
        r += px[0] as u32;
        g += px[1] as u32;
        b += px[2] as u32;
        n += 1;
    }
    if n == 0 {
        return [128, 128, 128];
    }
    [(r / n) as u8, (g / n) as u8, (b / n) as u8]
}

/// Flat colour shown when the pack has no picture for a wood.
fn swatch(choice: &str) -> [u8; 3] {
    match choice {
        "oak" => [0xb8, 0x94, 0x5f],
        "spruce" => [0x73, 0x55, 0x32],
        "birch" => [0xd7, 0xc1, 0x85],
        "jungle" => [0xb1, 0x80, 0x5c],
        "acacia" => [0xad, 0x5d, 0x32],
        "dark_oak" => [0x4f, 0x32, 0x18],
        "mangrove" => [0x77, 0x39, 0x34],
        "cherry" => [0xe2, 0xb2, 0xac],
        "pale_oak" => [0xe4, 0xd9, 0xd8],
        "poplar" => [0xc9, 0xa8, 0x6a],
        "bamboo" => [0xc2, 0xad, 0x50],
        "crimson" => [0x7e, 0x3a, 0x56],
        "warped" => [0x2b, 0x69, 0x63],
        _ => [0x1a, 0x26, 0x28],
    }
}

fn leaf_tint(choice: &str) -> Option<[u8; 3]> {
    match choice {
        "oak" | "jungle" | "acacia" | "dark_oak" => Some([0x59, 0xae, 0x30]),
        "spruce" => Some([0x61, 0x99, 0x61]),
        "birch" => Some([0x80, 0xa7, 0x55]),
        "mangrove" => Some([0x92, 0xc6, 0x48]),
        _ => None,
    }
}

/// Pixels of the 32x32 tile to keep, so shapes can be told apart.
fn keeps(suffix: &str, x: usize, y: usize) -> bool {
    match suffix {
        "_slab" => y >= 16,
        "_stairs" => y >= 16 || x >= 16,
        "_fence" => (2..10).contains(&x) || (22..30).contains(&x) || (6..12).contains(&y) || (18..24).contains(&y),
        "_fence_gate" => x < 5 || x >= 27 || (13..19).contains(&x) || (8..14).contains(&y) || (20..26).contains(&y),
        "_wall" => (8..24).contains(&x) || y >= 12,
        "_pressure_plate" => y >= 26 && (2..30).contains(&x),
        "_button" => (10..22).contains(&x) && (12..20).contains(&y),
        _ => true,
    }
}

pub struct Textures {
    pack: Option<Pack>,
    handles: HashMap<Key, TextureHandle>,
    icons: HashMap<String, Option<TextureHandle>>,
}

impl Textures {
    pub fn new() -> Textures {
        Textures { pack: None, handles: HashMap::new(), icons: HashMap::new() }
    }

    /// Swaps in a resource pack. Returns how many block textures it holds; zero keeps the old pack.
    pub fn load(&mut self, data: Vec<u8>) -> usize {
        let Some(pack) = Pack::open(data) else { return 0 };
        let count = pack.entries.keys().filter(|name| name.starts_with(BLOCKS) && name.ends_with(".png")).count();
        if count > 0 {
            self.pack = Some(pack);
            self.handles.clear();
            self.icons.clear();
        }
        count
    }

    /// The pack that ships with the app, so previews work without any setup.
    pub fn load_bundled(&mut self) -> usize {
        self.load(BUNDLED.to_vec())
    }

    /// 32x32 RGBA preview of one wood choice, falling back to a flat colour.
    fn tile(&self, choice: &str, suffix: &str, stripped: bool) -> Tile {
        let (choice, stripped) = choice_of(choice, stripped);
        let leaf = suffix == "_leaves";
        let tint = if leaf { leaf_tint(choice) } else { None };
        let mut tile = [0u8; TILE * TILE * 4];
        let png = self.pack.as_ref().and_then(|pack| {
            names(choice, suffix, stripped).into_iter().find_map(|name| pack.read(&format!("{DIR}{name}.png")))
        });
        let picture = png.as_deref().and_then(decode);
        for y in 0..TILE {
            for x in 0..TILE {
                if !keeps(suffix, x, y) {
                    continue;
                }
                let out = (y * TILE + x) * 4;
                match &picture {
                    Some((width, height, pixels)) => {
                        let size = width.min(height);
                        let at = ((y * size / TILE) * width + x * size / TILE) * 4;
                        let (mut r, mut g, mut b, a) = (pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]);
                        if a == 0 {
                            continue;
                        }
                        // Leaves are grey in the pack and coloured by the biome tint in game.
                        if let Some([tr, tg, tb]) = tint.filter(|_| r.max(g).max(b) - r.min(g).min(b) <= GREY_SPREAD) {
                            let grey = (r as u32 + g as u32 + b as u32) / 3;
                            r = (grey * tr as u32 / 255) as u8;
                            g = (grey * tg as u32 / 255) as u8;
                            b = (grey * tb as u32 / 255) as u8;
                        }
                        tile[out..out + 4].copy_from_slice(&[r, g, b, a]);
                    }
                    None => {
                        let color = if leaf { leaf_tint(choice).unwrap_or([0x4e, 0x8f, 0x3a]) } else { swatch(choice) };
                        tile[out..out + 4].copy_from_slice(&[color[0], color[1], color[2], 0xFF]);
                    }
                }
            }
        }
        tile
    }

    /// Decoded pixels of the picture for any block, guessed from its name.
    fn texture_pixels(&self, bare: &str) -> Option<(usize, usize, Vec<u8>)> {
        let base = ["_stairs", "_slab", "_wall", "_fence_gate", "_fence", "_pressure_plate", "_button", "_pane", "_carpet"]
            .iter()
            .find_map(|end| bare.strip_suffix(end))
            .unwrap_or(bare);
        let guesses = [
            bare.to_string(),
            base.to_string(),
            format!("{base}s"),
            format!("{base}_side"),
            format!("{bare}_side"),
            format!("{base}_block"),
            format!("{bare}_top"),
            format!("{base}_wool"),
        ];
        for guess in guesses {
            let png = self.pack.as_ref().and_then(|pack| pack.read(&format!("{DIR}block/{guess}.png")));
            if let Some(decoded) = png.as_deref().and_then(decode) {
                return Some(decoded);
            }
        }
        None
    }

    /// Average colour of any block, used by the 3D preview.
    pub fn block_colour(&self, block: &str) -> [u8; 3] {
        let short = block.split(':').next_back().unwrap_or(block);
        let bare = short.split('[').next().unwrap_or(short);
        if let (Some(suffix), Some(wood)) = (crate::engine::suffix_of(block), crate::engine::wood_in(bare)) {
            return average(&self.tile(wood, suffix, bare.starts_with("stripped_")), 4);
        }
        if let Some((_, _, pixels)) = self.texture_pixels(bare) {
            return average(&pixels, 3);
        }
        // No texture: a steady colour per block name.
        let seed = bare.chars().map(|c| c as u32).sum::<u32>().wrapping_mul(2654435761);
        [0, 1, 2].map(|i| (80 + (seed >> (i * 8)) % 120) as u8)
    }

    /// Small picture of any block, for the picker grids.
    pub fn block_icon(&mut self, ctx: &egui::Context, block: &str) -> Option<TextureHandle> {
        if let Some(known) = self.icons.get(block) {
            return known.clone();
        }
        let short = block.split(':').next_back().unwrap_or(block);
        let bare = short.split('[').next().unwrap_or(short);
        let handle = match (crate::engine::suffix_of(block), crate::engine::wood_in(bare)) {
            (Some(suffix), Some(wood)) => Some(self.get(ctx, wood, suffix, bare.starts_with("stripped_"))),
            _ => self.texture_pixels(bare).map(|(width, height, pixels)| {
                let tile = scale_tile(&pixels, width, height);
                let image = ColorImage::from_rgba_unmultiplied([TILE, TILE], &tile);
                ctx.load_texture(format!("block {bare}"), image, TextureOptions::NEAREST)
            }),
        };
        self.icons.insert(block.to_string(), handle.clone());
        handle
    }

    /// Every block the pack can picture, for the picker grids.
    pub fn block_ids(&self) -> Vec<String> {
        let mut ids: BTreeSet<String> = self.texture_names().into_iter().map(|name| format!("minecraft:{name}")).collect();
        ids.extend(crate::engine::wood_blocks());
        for (_, shapes) in crate::engine::stone_table() {
            for (_, block) in shapes {
                ids.insert(format!("minecraft:{block}"));
            }
        }
        ids.into_iter().filter(|id| !non_building(id) && !not_a_block(id)).collect()
    }

    /// Block names worked out from the texture file names.
    fn texture_names(&self) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        let Some(pack) = &self.pack else { return names };
        for path in pack.entries.keys() {
            let Some(rest) = path.strip_prefix(BLOCKS) else { continue };
            let Some(texture) = rest.strip_suffix(".png") else { continue };
            if texture.contains('/') || texture.starts_with("destroy_stage") || texture.ends_with("_overlay") {
                continue;
            }
            names.insert(shorten_texture(texture));
        }
        names
    }

    /// Cached texture for one wood choice and block shape.
    pub fn get(&mut self, ctx: &egui::Context, choice: &str, suffix: &str, stripped: bool) -> TextureHandle {
        let (choice, stripped) = choice_of(choice, stripped);
        let choice = if choice.starts_with('(') { "oak" } else { choice };
        let key: Key = (choice.to_string(), suffix.to_string(), stripped);
        if let Some(handle) = self.handles.get(&key) {
            return handle.clone();
        }
        let tile = self.tile(choice, suffix, stripped);
        let name = format!("{}{}{}", key.0, key.1, if stripped { " stripped" } else { "" });
        let image = ColorImage::from_rgba_unmultiplied([TILE, TILE], &tile);
        let handle = ctx.load_texture(name, image, TextureOptions::NEAREST);
        self.handles.insert(key, handle.clone());
        handle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled() -> Textures {
        let mut textures = Textures::new();
        assert!(textures.load_bundled() > 1000);
        textures
    }

    #[test]
    fn bundled_pack_gives_different_pictures_per_wood() {
        let textures = bundled();
        let oak = textures.tile("oak", "_planks", false);
        assert!(oak.chunks_exact(4).any(|px| px[3] == 255));
        let (r, g, b): (u32, u32, u32) = oak
            .chunks_exact(4)
            .filter(|px| px[3] == 255)
            .fold((0, 0, 0), |sum, px| (sum.0 + px[0] as u32, sum.1 + px[1] as u32, sum.2 + px[2] as u32));
        assert!(r > g && g > b, "oak planks should be a warm brown, got {r} {g} {b}");
        assert_ne!(oak, textures.tile("crimson", "_planks", false));
        assert_ne!(oak, textures.tile("birch", "_planks", false));
    }

    #[test]
    fn shapes_are_masked_and_leaves_tinted() {
        let textures = bundled();
        let slab = textures.tile("oak", "_slab", false);
        assert!(slab[..16 * TILE * 4].chunks_exact(4).all(|px| px[3] == 0));
        assert!(slab[16 * TILE * 4..].chunks_exact(4).any(|px| px[3] == 255));
        let leaves = textures.tile("oak", "_leaves", false);
        let opaque: Vec<_> = leaves.chunks_exact(4).filter(|px| px[3] == 255).collect();
        let green = opaque.iter().filter(|px| px[1] > px[0] && px[1] > px[2]).count();
        assert!(green * 2 > opaque.len(), "oak leaves should come out green, {green} of {}", opaque.len());
        assert_ne!(leaves, textures.tile("oak", "_planks", false));
        // Cherry leaves keep their own colour instead of taking the tint.
        let cherry = textures.tile("cherry", "_leaves", false);
        assert!(cherry.chunks_exact(4).any(|px| px[3] == 255 && px[0] > px[1]));
    }

    #[test]
    fn texture_names_follow_the_python_rules() {
        assert_eq!(names("oak", "_planks", false)[0], "block/oak_planks");
        assert_eq!(names("red_poplar", "_planks", false)[0], "block/poplar_planks");
        assert_eq!(names("red_poplar", "_leaves", false)[0], "block/red_poplar_leaves");
        assert_eq!(names("crimson", "_log", true)[0], "block/stripped_crimson_stem");
        assert_eq!(names("bamboo", "_wood", false)[0], "block/bamboo_mosaic");
        assert_eq!(names("oak", "_door", false), ["item/oak_door", "block/oak_door_bottom", "block/oak_planks"]);
    }

    #[test]
    fn stripped_choices_show_the_stripped_picture() {
        assert_eq!(choice_of("stripped_spruce", false), ("spruce", true));
        let textures = bundled();
        let stripped = textures.tile("stripped_oak", "_log", false);
        assert_ne!(stripped, textures.tile("oak", "_log", false));
        assert_eq!(stripped, textures.tile("oak", "_log", true));
        // Planks, stairs and leaves are never stripped.
        assert_eq!(textures.tile("stripped_oak", "_planks", false), textures.tile("oak", "_planks", false));
        assert_eq!(textures.tile("stripped_oak", "_stairs", false), textures.tile("oak", "_stairs", false));
        assert_eq!(textures.tile("stripped_oak", "_leaves", false), textures.tile("oak", "_leaves", false));
    }

    #[test]
    fn block_list_covers_the_pack() {
        use crate::picker::group;
        let textures = bundled();
        let ids = textures.block_ids();
        println!("picker lists {} blocks", ids.len());
        assert!(ids.len() > 500, "{} blocks", ids.len());
        assert!(ids.contains(&"minecraft:oak_planks".to_string()));
        assert!(ids.contains(&"minecraft:stone".to_string()));
        assert!(ids.contains(&"minecraft:stone_stairs".to_string()));
        assert!(!ids.contains(&"minecraft:air".to_string()));
        assert!(!ids.contains(&"minecraft:water".to_string()));
        assert!(ids.iter().all(|id| id.starts_with("minecraft:")));
        assert_eq!(group("minecraft:oak_stairs"), "Wood");
        assert_eq!(group("minecraft:stone_bricks"), "Stone");
        assert_eq!(group("minecraft:oak_leaves"), "Wood");
    }

    #[test]
    fn the_grids_only_offer_blocks_that_exist() {
        let textures = bundled();
        let ids = textures.block_ids();
        // There is no plain poplar leaves, only the red, orange and yellow ones.
        for missing in [
            "minecraft:poplar_leaves",
            "minecraft:bamboo_leaves",
            "minecraft:crimson_leaves",
            "minecraft:warped_leaves",
            "minecraft:stripped_oak_leaves",
            "minecraft:stripped_oak_planks",
            "minecraft:stripped_oak_stairs",
            "minecraft:stripped_oak_button",
            "minecraft:oak_propagule",
            "minecraft:crimson_sapling",
            "minecraft:mangrove_sapling",
        ] {
            assert!(!ids.contains(&missing.to_string()), "{missing} should not be offered");
        }
        // The real ones stay, the nether stems included.
        for present in [
            "minecraft:red_poplar_leaves",
            "minecraft:orange_poplar_leaves",
            "minecraft:yellow_poplar_leaves",
            "minecraft:azalea_leaves",
            "minecraft:flowering_azalea_leaves",
            "minecraft:stripped_oak_log",
            "minecraft:stripped_bamboo_block",
            "minecraft:crimson_stem",
            "minecraft:warped_stem",
            "minecraft:stripped_crimson_stem",
            "minecraft:mangrove_propagule",
            "minecraft:crimson_fungus",
        ] {
            assert!(ids.contains(&present.to_string()), "{present} should be offered");
        }
        // Crop stems are still left out.
        assert!(!ids.contains(&"minecraft:pumpkin_stem".to_string()));
        assert!(!ids.contains(&"minecraft:melon_stem".to_string()));
    }

    #[test]
    fn the_bundled_icon_is_a_usable_picture() {
        // The window and taskbar icon is made from icon.png, so it has to decode.
        let icon = icon_from_png(include_bytes!("../icon.png"), 256).expect("icon.png should decode");
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        let solid = icon.rgba.chunks_exact(4).filter(|px| px[3] == 255).count();
        assert!(solid > 256 * 256 / 4, "the icon should not be mostly transparent: {solid}");
        assert!(icon.rgba.chunks_exact(4).any(|px| px[0] != px[1] || px[1] != px[2]), "the icon should have colour");
        // A file that is not a picture is refused instead of panicking.
        assert!(icon_from_png(b"not a png", 256).is_none());
    }

    #[test]
    fn a_missing_pack_falls_back_to_swatches() {
        let mut textures = Textures::new();
        let tile = textures.tile("spruce", "_planks", false);
        assert!(tile.chunks_exact(4).all(|px| px == [0x73, 0x55, 0x32, 0xFF]));
        assert_eq!(textures.load(b"not a zip".to_vec()), 0);
    }
}

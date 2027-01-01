use fastnbt::{ByteArray, IntArray, LongArray, Value};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};

const MAGIC: [u8; 4] = [0x0A, 0xE5, 0xBB, 0x36];
const KEYS: [&str; 4] = ["id", "", "Name", "name"];
const AIR: &str = "minecraft:air";
type Compound = HashMap<String, Value>;
pub type Res<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub struct Bp {
    pub header: Vec<u8>,
    pub thumb: Vec<u8>,
    pub root: Compound,
}

fn chunk(data: &[u8], at: &mut usize) -> Res<Vec<u8>> {
    let size = data.get(*at..*at + 4).ok_or("file is cut short")?;
    let size = u32::from_be_bytes(size.try_into()?) as usize;
    let body = data.get(*at + 4..).and_then(|d| d.get(..size)).ok_or("file is cut short")?;
    *at += 4 + size;
    Ok(body.to_vec())
}

fn gzip(data: &[u8]) -> Res<Vec<u8>> {
    let mut packer = GzEncoder::new(Vec::new(), Compression::default());
    packer.write_all(data)?;
    Ok(packer.finish()?)
}

pub fn read_bp(data: &[u8]) -> Res<Bp> {
    if data.get(..4) != Some(&MAGIC[..]) {
        return Err("not an Axiom .bp file".into());
    }
    let mut at = 4;
    let header = chunk(data, &mut at)?;
    let thumb = chunk(data, &mut at)?;
    let body = chunk(data, &mut at)?;
    let raw = if body.starts_with(&[0x1f, 0x8b]) {
        let mut raw = Vec::new();
        GzDecoder::new(&body[..]).read_to_end(&mut raw)?;
        raw
    } else {
        body
    };
    let Value::Compound(root) = fastnbt::from_bytes(&raw)? else { return Err("unexpected NBT".into()) };
    Ok(Bp { header, thumb, root })
}

pub fn write_bp(bp: &Bp) -> Res<Vec<u8>> {
    let body = gzip(&fastnbt::to_bytes(&bp.root)?)?;
    let mut out = MAGIC.to_vec();
    for part in [&bp.header, &bp.thumb, &body] {
        out.extend_from_slice(&(part.len() as u32).to_be_bytes());
        out.extend_from_slice(part);
    }
    Ok(out)
}

fn int(value: Option<&Value>) -> Option<i32> {
    match value? {
        Value::Byte(v) => Some(*v as i32),
        Value::Short(v) => Some(*v as i32),
        Value::Int(v) => Some(*v),
        _ => None,
    }
}

fn name_ref(entry: &Value) -> Option<&str> {
    match entry {
        Value::String(name) => Some(name),
        Value::Compound(map) => {
            let key = KEYS.into_iter().find(|k| map.contains_key(*k))?;
            match map.get(key) {
                Some(Value::String(name)) => Some(name),
                _ => None,
            }
        }
        _ => None,
    }
}

fn name_of(entry: &mut Value) -> Option<&mut String> {
    match entry {
        Value::String(name) => Some(name),
        Value::Compound(map) => {
            let key = KEYS.into_iter().find(|k| map.contains_key(*k))?;
            match map.get_mut(key) {
                Some(Value::String(name)) => Some(name),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Palette index of each of the 4096 cells in one section (y, z, x order).
fn indices(states: &Compound, palette_len: usize) -> Vec<usize> {
    let bits = (usize::BITS - palette_len.saturating_sub(1).leading_zeros()).max(4).min(32);
    let per = (64 / bits) as usize;
    let mask = (1u64 << bits) - 1;
    let data: &[i64] = match states.get("data") {
        Some(Value::LongArray(longs)) => longs,
        _ => &[],
    };
    (0..4096)
        .map(|i| data.get(i / per).map_or(0, |&long| ((long as u64 >> ((i % per) as u32 * bits)) & mask) as usize))
        .collect()
}

fn origin(region: &Compound) -> Option<[i32; 3]> {
    Some([int(region.get("X"))? * 16, int(region.get("Y"))? * 16, int(region.get("Z"))? * 16])
}

fn position(base: [i32; 3], i: usize) -> (i32, i32, i32) {
    (base[0] + (i & 15) as i32, base[1] + (i >> 8) as i32, base[2] + ((i >> 4) & 15) as i32)
}

fn entity_pos(entity: &Value) -> Option<(i32, i32, i32)> {
    let Value::Compound(e) = entity else { return None };
    Some((int(e.get("x"))?, int(e.get("y"))?, int(e.get("z"))?))
}

/// Swaps palette names. Returns how many palette entries changed.
pub fn swap(bp: &mut Bp, map: &dyn Fn(&str) -> Option<String>) -> usize {
    let mut changed = 0;
    let mut erased = HashSet::new();
    if let Some(Value::List(regions)) = bp.root.get_mut("BlockRegion") {
        for region in regions {
            let Value::Compound(region) = region else { continue };
            let base = origin(region);
            let Some(Value::Compound(states)) = region.get_mut("BlockStates") else { continue };
            let Some(Value::List(palette)) = states.get_mut("palette") else { continue };
            let mut gone = HashSet::new();
            for (n, entry) in palette.iter_mut().enumerate() {
                let Some(name) = name_of(entry) else { continue };
                let Some(new) = map(name.as_str()) else { continue };
                if new == *name {
                    continue;
                }
                let air = new == AIR;
                *name = new;
                changed += 1;
                if air {
                    gone.insert(n);
                    if let Value::Compound(e) = entry {
                        e.remove("Properties");
                        e.remove("properties");
                    }
                }
            }
            let len = palette.len();
            if let (false, Some(base)) = (gone.is_empty(), base) {
                for (i, v) in indices(states, len).into_iter().enumerate() {
                    if gone.contains(&v) {
                        erased.insert(position(base, i));
                    }
                }
            }
        }
    }
    if let Some(Value::List(entities)) = bp.root.get_mut("BlockEntities") {
        entities.retain(|e| entity_pos(e).map_or(true, |p| !erased.contains(&p)));
    }
    changed
}

fn compound<const N: usize>(items: [(&str, Value); N]) -> Value {
    Value::Compound(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// Axiom can leave default states out; WorldPainter wants the axis on logs and pillars.
fn is_pillar(name: &str) -> bool {
    let Some(short) = name.strip_prefix("minecraft:") else { return false };
    if short == "mushroom_stem" {
        return false;
    }
    const ENDS: [&str; 5] = ["_log", "_wood", "_stem", "_hyphae", "_froglight"];
    ENDS.iter().any(|end| short.ends_with(end))
        || matches!(
            short,
            "bamboo_block"
                | "stripped_bamboo_block"
                | "basalt"
                | "polished_basalt"
                | "quartz_pillar"
                | "purpur_pillar"
                | "bone_block"
                | "hay_block"
                | "deepslate"
                | "muddy_mangrove_roots"
        )
}

fn state_name(entry: &Value) -> String {
    let mut entry = entry.clone();
    let name = name_of(&mut entry).cloned().unwrap_or_else(|| AIR.into());
    if ["minecraft:cave_air", "minecraft:void_air", "minecraft:structure_void"].contains(&name.as_str()) {
        return AIR.into();
    }
    let props = match &entry {
        Value::Compound(map) => map.get("Properties").or_else(|| map.get("properties")),
        _ => None,
    };
    let list: Vec<String> = match props {
        Some(Value::Compound(props)) => {
            let sorted: BTreeMap<_, _> = props.iter().collect();
            sorted
                .iter()
                .filter_map(|(k, v)| match v {
                    Value::String(v) => Some(format!("{k}={v}")),
                    _ => None,
                })
                .collect()
        }
        _ => Vec::new(),
    };
    if list.is_empty() {
        return if is_pillar(&name) { format!("{name}[axis=y]") } else { name };
    }
    format!("{name}[{}]", list.join(","))
}

/// Sponge schematic, version 2 or 3. Version 3 nests everything under `Schematic`;
/// version 2 names the root tag `Schematic` and keeps `Palette`/`BlockData` flat.
/// With `nest` off, version 3 keeps entity data flat instead of under `Data`.
pub fn to_schem(bp: &Bp, version: u8, nest: bool) -> Res<Vec<u8>> {
    let nest = nest && version >= 3;
    let data_version = int(bp.root.get("DataVersion")).ok_or("blueprint has no DataVersion")?;
    let mut cells = HashMap::new();
    if let Some(Value::List(regions)) = bp.root.get("BlockRegion") {
        for region in regions {
            let Value::Compound(region) = region else { continue };
            let Some(base) = origin(region) else { continue };
            let Some(Value::Compound(states)) = region.get("BlockStates") else { continue };
            let Some(Value::List(palette)) = states.get("palette") else { continue };
            let names: Vec<String> = palette.iter().map(state_name).collect();
            for (i, v) in indices(states, names.len()).into_iter().enumerate() {
                if let Some(name) = names.get(v).filter(|n| *n != AIR) {
                    cells.insert(position(base, i), name.clone());
                }
            }
        }
    }
    let mut low = [i32::MAX; 3];
    let mut high = [i32::MIN; 3];
    for &(x, y, z) in cells.keys() {
        for (a, v) in [x, y, z].into_iter().enumerate() {
            low[a] = low[a].min(v);
            high[a] = high[a].max(v);
        }
    }
    if cells.is_empty() {
        return Err("blueprint has no blocks".into());
    }
    let size: [usize; 3] = std::array::from_fn(|a| (high[a] as i64 - low[a] as i64 + 1) as usize);
    let volume = size.iter().try_fold(1usize, |t, &s| if s <= 65535 { t.checked_mul(s) } else { None });
    let volume = volume.filter(|&v| v <= 100_000_000).ok_or("build is too large for a schematic")?;

    let mut ids = HashMap::from([(AIR.to_string(), 0u32)]);
    let mut data = Vec::with_capacity(volume);
    for y in 0..size[1] {
        for z in 0..size[2] {
            for x in 0..size[0] {
                let p = (low[0] + x as i32, low[1] + y as i32, low[2] + z as i32);
                let name = cells.get(&p).map_or(AIR, |s| s.as_str());
                let next = ids.len() as u32;
                let mut id = *ids.entry(name.to_string()).or_insert(next);
                while id >= 128 {
                    data.push((id as u8 | 0x80) as i8);
                    id >>= 7;
                }
                data.push(id as i8);
            }
        }
    }

    let mut block_entities = Vec::new();
    if let Some(Value::List(list)) = bp.root.get("BlockEntities") {
        for entity in list {
            let (Some(p), Value::Compound(e)) = (entity_pos(entity), entity) else { continue };
            let Some(Value::String(id)) = e.get("id") else { continue };
            if !cells.contains_key(&p) {
                continue;
            }
            let rest: Compound = e
                .iter()
                .filter(|(k, _)| !["x", "y", "z", "id"].contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            let pos = Value::IntArray(IntArray::new(vec![p.0 - low[0], p.1 - low[1], p.2 - low[2]]));
            block_entities.push(entry(nest, Some(pos), id.clone(), rest));
        }
    }

    let mut entities = Vec::new();
    if let Some(Value::List(list)) = bp.root.get("Entities") {
        for entity in list {
            let Value::Compound(e) = entity else { continue };
            let mut rest = e.clone();
            let moved = match rest.remove("Pos") {
                Some(Value::List(values)) if values.len() == 3 => Some(Value::List(
                    values
                        .iter()
                        .enumerate()
                        .map(|(a, v)| {
                            let offset = match v {
                                Value::Double(d) => *d,
                                Value::Float(f) => *f as f64,
                                Value::Int(i) => *i as f64,
                                _ => 0.0,
                            };
                            Value::Double(offset - low[a] as f64)
                        })
                        .collect(),
                )),
                other => other,
            };
            let Some(Value::String(id)) = rest.remove("id") else { continue };
            entities.push(entry(nest, moved, id, rest));
        }
    }

    let name = header_text(&bp.header, "Name").unwrap_or_else(|| "Blueprint".to_string());
    let author = header_text(&bp.header, "Author").unwrap_or_else(|| "Axiom".to_string());
    let metadata = compound([
        ("Name", Value::String(name)),
        ("Author", Value::String(author)),
        ("WEOffsetX", Value::Int(low[0])),
        ("WEOffsetY", Value::Int(low[1])),
        ("WEOffsetZ", Value::Int(low[2])),
    ]);
    let palette: Compound = ids.into_iter().map(|(k, v)| (k, Value::Int(v as i32))).collect();
    let short = |v: usize| Value::Short(v as u16 as i16);
    let mut root: Compound = Compound::new();
    root.insert("Version".to_string(), Value::Int(version as i32));
    root.insert("DataVersion".to_string(), Value::Int(data_version));
    root.insert("Metadata".to_string(), metadata);
    root.insert("Width".to_string(), short(size[0]));
    root.insert("Height".to_string(), short(size[1]));
    root.insert("Length".to_string(), short(size[2]));
    root.insert("Offset".to_string(), Value::IntArray(IntArray::new(low.to_vec())));
    if version >= 3 {
        let mut blocks: Compound = Compound::new();
        blocks.insert("Palette".to_string(), Value::Compound(palette));
        blocks.insert("Data".to_string(), Value::ByteArray(ByteArray::new(data)));
        blocks.insert("BlockEntities".to_string(), Value::List(block_entities));
        root.insert("Blocks".to_string(), Value::Compound(blocks));
        root.insert("Entities".to_string(), Value::List(entities));
        gzip(&fastnbt::to_bytes(&compound([("Schematic", Value::Compound(root))]))?)
    } else {
        root.insert("PaletteMax".to_string(), Value::Int(palette.len() as i32));
        root.insert("Palette".to_string(), Value::Compound(palette));
        root.insert("BlockData".to_string(), Value::ByteArray(ByteArray::new(data)));
        root.insert("BlockEntities".to_string(), Value::List(block_entities));
        root.insert("Entities".to_string(), Value::List(entities));
        // Version 2 tools expect the root tag itself to be called "Schematic".
        let named = "Schematic";
        let mut out = vec![0x0A];
        out.extend_from_slice(&(named.len() as u16).to_be_bytes());
        out.extend_from_slice(named.as_bytes());
        out.extend_from_slice(&fastnbt::to_bytes(&root)?[3..]);
        gzip(&out)
    }
}

/// Version 3 keeps everything except Pos and Id under Data; flat otherwise.
fn entry(nest: bool, pos: Option<Value>, id: String, rest: Compound) -> Value {
    let mut out: Compound = Compound::new();
    if let Some(pos) = pos {
        out.insert("Pos".to_string(), pos);
    }
    out.insert("Id".to_string(), Value::String(id));
    if nest {
        out.insert("Data".to_string(), Value::Compound(rest));
    } else {
        out.extend(rest);
    }
    Value::Compound(out)
}

/// NBT that may be gzipped, and may carry a name on the root tag.
fn nbt_value(data: &[u8]) -> Option<Value> {
    let raw = if data.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        GzDecoder::new(data).read_to_end(&mut out).ok()?;
        out
    } else {
        data.to_vec()
    };
    if let Ok(value) = fastnbt::from_bytes(&raw) {
        return Some(value);
    }
    if raw.first() == Some(&0x0A) && raw.len() > 3 {
        let len = u16::from_be_bytes([raw[1], raw[2]]) as usize;
        let mut unnamed = vec![0x0A, 0x00, 0x00];
        unnamed.extend_from_slice(raw.get(3 + len..)?);
        return fastnbt::from_bytes(&unnamed).ok();
    }
    None
}

fn header_text(header: &[u8], key: &str) -> Option<String> {
    let Value::Compound(root) = nbt_value(header)? else { return None };
    match root.get(key)? {
        Value::String(text) => Some(text.clone()),
        _ => None,
    }
}

/// A flat emerald thumbnail for blueprints that come from a schematic.
fn placeholder_thumbnail() -> Res<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 64, 64);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let row: Vec<u8> = [46u8, 229, 138].iter().copied().cycle().take(64 * 3).collect();
    let image: Vec<u8> = row.iter().copied().cycle().take(64 * 64 * 3).collect();
    encoder.write_header()?.write_image_data(&image)?;
    Ok(out)
}

fn palette_entry(state: &str) -> Value {
    let (name, props) = match state.split_once('[') {
        Some((name, rest)) => (name, Some(rest.trim_end_matches(']'))),
        None => (state, None),
    };
    let mut entry: Compound = Compound::new();
    entry.insert("Name".to_string(), Value::String(name.to_string()));
    if let Some(props) = props {
        let map: Compound = props
            .split(',')
            .filter_map(|pair| pair.split_once('='))
            .map(|(key, value)| (key.to_string(), Value::String(value.to_string())))
            .collect();
        if !map.is_empty() {
            entry.insert("Properties".to_string(), Value::Compound(map));
        }
    }
    Value::Compound(entry)
}

/// Turns a Sponge .schem (v2 or v3) back into an Axiom blueprint. Entities are not copied.
pub fn from_schem(data: &[u8], name: &str) -> Res<Bp> {
    let root = nbt_value(data).ok_or("not a schematic file")?;
    let Value::Compound(root) = root else { return Err("unexpected NBT".into()) };
    let schem = match root.get("Schematic") {
        Some(Value::Compound(inner)) => inner.clone(),
        _ => root,
    };
    let blocks = match schem.get("Blocks") {
        Some(Value::Compound(inner)) => inner.clone(),
        _ => schem.clone(),
    };
    let values = match blocks.get("Data").or_else(|| blocks.get("BlockData")) {
        Some(Value::ByteArray(bytes)) => bytes.to_vec(),
        _ => return Err("not a Sponge .schem (old .schematic files are not supported)".into()),
    };
    let Some(Value::Compound(palette)) = blocks.get("Palette") else {
        return Err("not a Sponge .schem (no palette)".into());
    };
    let names: HashMap<i32, String> =
        palette.iter().filter_map(|(name, index)| int(Some(index)).map(|i| (i, name.clone()))).collect();
    let width = int(schem.get("Width")).unwrap_or(0) as usize & 0xFFFF;
    let height = int(schem.get("Height")).unwrap_or(0) as usize & 0xFFFF;
    let length = int(schem.get("Length")).unwrap_or(0) as usize & 0xFFFF;
    let data_version = int(schem.get("DataVersion")).unwrap_or(0);

    let mut indices = Vec::new();
    let (mut value, mut shift) = (0u32, 0u32);
    for byte in values {
        let byte = byte as u8;
        value |= ((byte & 0x7F) as u32) << shift;
        shift += 7;
        if byte < 128 {
            indices.push(value);
            value = 0;
            shift = 0;
        }
    }
    if width == 0 || indices.len() != width * height * length {
        return Err("block data does not match the schematic size".into());
    }

    let empty = "minecraft:structure_void".to_string();
    let mut sections: BTreeMap<(usize, usize, usize), Vec<String>> = BTreeMap::new();
    let mut count = 0;
    for (n, index) in indices.iter().enumerate() {
        let state = names.get(&(*index as i32)).cloned().unwrap_or_else(|| AIR.to_string());
        if [AIR, "minecraft:cave_air", "minecraft:void_air", "minecraft:structure_void"]
            .contains(&state.split('[').next().unwrap_or(""))
        {
            continue;
        }
        let y = n / (width * length);
        let rest = n % (width * length);
        let z = rest / width;
        let x = rest % width;
        let cells = sections.entry((x >> 4, y >> 4, z >> 4)).or_insert_with(|| vec![empty.clone(); 4096]);
        cells[((y & 15) << 8) | ((z & 15) << 4) | (x & 15)] = state;
        count += 1;
    }
    let mut regions = Vec::new();
    for ((sx, sy, sz), cells) in sections {
        let mut palette: Vec<String> = Vec::new();
        let mut lookup: HashMap<String, usize> = HashMap::new();
        for state in &cells {
            if !lookup.contains_key(state) {
                lookup.insert(state.clone(), palette.len());
                palette.push(state.clone());
            }
        }
        let bits = if palette.len() <= 1 { 4 } else { ((palette.len() - 1) as u64).ilog2() as usize + 1 }.max(4);
        let per = 64 / bits;
        let mut longs = Vec::new();
        for start in (0..4096).step_by(per) {
            let mut packed = 0u64;
            for (i, state) in cells[start..(start + per).min(4096)].iter().enumerate() {
                packed |= (lookup[state] as u64) << (i * bits);
            }
            longs.push(packed as i64);
        }
        let entries: Vec<Value> = palette.iter().map(|state| palette_entry(state)).collect();
        regions.push(compound([
            ("X", Value::Int(sx as i32)),
            ("Y", Value::Int(sy as i32)),
            ("Z", Value::Int(sz as i32)),
            ("BlockStates", compound([
                ("palette", Value::List(entries)),
                ("data", Value::LongArray(LongArray::new(longs))),
            ])),
        ]));
    }

    let mut entities = Vec::new();
    if let Some(Value::List(list)) = blocks.get("BlockEntities") {
        for entity in list {
            let Value::Compound(e) = entity else { continue };
            let mut tag: Compound = match e.get("Data") {
                Some(Value::Compound(inner)) => inner.clone(),
                _ => e.clone(),
            };
            for (key, value) in e {
                if !["Pos", "Id", "Data"].contains(&key.as_str()) {
                    tag.insert(key.clone(), value.clone());
                }
            }
            let (Some(Value::IntArray(pos)), Some(Value::String(id))) = (e.get("Pos"), e.get("Id")) else { continue };
            if pos.len() < 3 {
                continue;
            }
            tag.insert("x".to_string(), Value::Int(pos[0]));
            tag.insert("y".to_string(), Value::Int(pos[1]));
            tag.insert("z".to_string(), Value::Int(pos[2]));
            tag.insert("id".to_string(), Value::String(id.clone()));
            entities.push(Value::Compound(tag));
        }
    }

    let mut header: Compound = Compound::new();
    header.insert("Version".to_string(), Value::Long(1));
    header.insert("Name".to_string(), Value::String(name.to_string()));
    header.insert("Author".to_string(), Value::String("Krabaratos Asset Tool".to_string()));
    header.insert("Tags".to_string(), Value::List(Vec::new()));
    header.insert("ThumbnailYaw".to_string(), Value::Float(135.0));
    header.insert("ThumbnailPitch".to_string(), Value::Float(30.0));
    header.insert("LockedThumbnail".to_string(), Value::Byte(0));
    header.insert("BlockCount".to_string(), Value::Int(count as i32));
    header.insert("ContainsAir".to_string(), Value::Byte(0));
    let root = HashMap::from([
        ("DataVersion".to_string(), Value::Int(data_version)),
        ("BlockRegion".to_string(), Value::List(regions)),
        ("BlockEntities".to_string(), Value::List(entities)),
        ("Entities".to_string(), Value::List(Vec::new())),
    ]);
    Ok(Bp { header: fastnbt::to_bytes(&header)?, thumb: placeholder_thumbnail()?, root })
}

/// Blocks of a blueprint or schematic, moved so the lowest corner sits at the origin.
pub fn read_blocks(data: &[u8], schem: bool) -> Res<(Vec<usize>, Vec<([usize; 3], String)>)> {
    let mut cells: Vec<([i32; 3], String)> = Vec::new();
    if schem {
        let root = nbt_value(data).ok_or("not a schematic file")?;
        let Value::Compound(root) = root else { return Err("unexpected NBT".into()) };
        let holder = match root.get("Schematic") {
            Some(Value::Compound(inner)) => inner.clone(),
            _ => root,
        };
        let blocks = match holder.get("Blocks") {
            Some(Value::Compound(inner)) => inner.clone(),
            _ => holder.clone(),
        };
        let Some(Value::Compound(palette)) = blocks.get("Palette") else {
            return Err("not a Sponge .schem file".into());
        };
        let names: HashMap<i32, String> =
            palette.iter().filter_map(|(name, index)| int(Some(index)).map(|i| (i, name.clone()))).collect();
        let width = int(holder.get("Width")).unwrap_or(0) & 0xFFFF;
        let length = int(holder.get("Length")).unwrap_or(0) & 0xFFFF;
        let Some(Value::ByteArray(values)) = blocks.get("Data").or_else(|| blocks.get("BlockData")) else {
            return Err("not a Sponge .schem file".into());
        };
        let (mut value, mut shift, mut index) = (0u32, 0u32, 0i32);
        for byte in values.iter() {
            let byte = *byte as u8;
            value |= ((byte & 0x7F) as u32) << shift;
            shift += 7;
            if byte < 128 {
                let state = names.get(&(value as i32)).cloned().unwrap_or_else(|| AIR.to_string());
                let bare = state.split('[').next().unwrap_or("");
                let empty = [AIR, "minecraft:cave_air", "minecraft:void_air", "minecraft:structure_void"];
                if width > 0 && length > 0 && !empty.contains(&bare) {
                    cells.push(([index % width, index / (width * length), (index / width) % length], state));
                }
                value = 0;
                shift = 0;
                index += 1;
            }
        }
    } else {
        let bp = read_bp(data)?;
        if let Some(Value::List(regions)) = bp.root.get("BlockRegion") {
            for region in regions {
                let Value::Compound(region) = region else { continue };
                let Some(base) = origin(region) else { continue };
                let Some(Value::Compound(states)) = region.get("BlockStates") else { continue };
                let Some(Value::List(palette)) = states.get("palette") else { continue };
                let names: Vec<String> = palette.iter().map(state_name).collect();
                for (i, v) in indices(states, names.len()).into_iter().enumerate() {
                    if let Some(name) = names.get(v).filter(|name| *name != AIR) {
                        let (x, y, z) = position(base, i);
                        cells.push(([x, y, z], name.clone()));
                    }
                }
            }
        }
    }
    if cells.is_empty() {
        return Err("this file has no blocks to show".into());
    }
    let mut low = [i32::MAX; 3];
    let mut high = [i32::MIN; 3];
    for (pos, _) in &cells {
        for axis in 0..3 {
            low[axis] = low[axis].min(pos[axis]);
            high[axis] = high[axis].max(pos[axis]);
        }
    }
    let size: Vec<usize> = (0..3).map(|axis| (high[axis] - low[axis] + 1) as usize).collect();
    let blocks = cells
        .into_iter()
        .map(|(pos, name)| {
            let moved = [0, 1, 2].map(|axis| (pos[axis] - low[axis]) as usize);
            (moved, name)
        })
        .collect();
    Ok((size, blocks))
}

const WOOD_MAP: &str = include_str!("wood_map.tsv");

pub fn targets() -> Vec<&'static str> {
    WOOD_MAP.lines().next().unwrap_or("").split('\t').skip(1).collect()
}

/// Block shapes, most specific first, as the Python tool orders them.
pub const SUFFIXES: [&str; 23] = [
    "_log", "_wood", "_planks", "_stairs", "_slab", "_fence", "_fence_gate", "_door", "_trapdoor",
    "_wall_hanging_sign", "_hanging_sign", "_wall_sign", "_sign", "_pressure_plate", "_button", "_shelf",
    "_chest_boat", "_chest_raft", "_boat", "_raft", "_leaves", "_sapling", "_propagule",
];

const WOODS: [&str; 16] = [
    "dark_oak", "pale_oak", "red_poplar", "orange_poplar", "yellow_poplar", "poplar", "oak", "spruce",
    "birch", "jungle", "acacia", "mangrove", "cherry", "crimson", "warped", "bamboo",
];

/// The wood named inside a block id, e.g. `oak_stairs` -> `oak`.
pub fn wood_in(name: &str) -> Option<&'static str> {
    WOODS.into_iter().find(|wood| name.contains(wood))
}

/// The shape of a wood block, e.g. `_stairs`.
pub fn suffix_of(block_id: &str) -> Option<&'static str> {
    let name = block_id.strip_prefix("minecraft:")?;
    let special = match name {
        "crimson_stem" | "warped_stem" | "bamboo_block" | "stripped_crimson_stem" | "stripped_warped_stem"
        | "stripped_bamboo_block" => Some("_log"),
        "crimson_hyphae" | "warped_hyphae" | "bamboo_mosaic" | "stripped_crimson_hyphae"
        | "stripped_warped_hyphae" => Some("_wood"),
        "bamboo_mosaic_stairs" => Some("_stairs"),
        "bamboo_mosaic_slab" => Some("_slab"),
        "nether_wart_block" | "warped_wart_block" | "azalea_leaves" | "flowering_azalea_leaves"
        | "red_poplar_leaves" | "orange_poplar_leaves" | "yellow_poplar_leaves" => Some("_leaves"),
        "mangrove_propagule" | "potted_mangrove_propagule" => Some("_propagule"),
        "crimson_fungus" | "warped_fungus" => Some("_sapling"),
        _ => None,
    };
    if special.is_some() {
        return special;
    }
    if name.starts_with("potted_") && name.ends_with("_sapling") {
        return Some("_sapling");
    }
    let bare = name.strip_prefix("stripped_").unwrap_or(name);
    let wood = WOODS.into_iter().find(|wood| bare.starts_with(wood))?;
    let tail = &bare[wood.len()..];
    SUFFIXES.into_iter().find(|suffix| *suffix == tail)
}

fn column(wood: &str) -> Option<usize> {
    targets().iter().position(|target| *target == wood).map(|i| i + 1)
}

/// A picker choice is a wood, optionally asking for stripped logs: `stripped_spruce`.
pub fn split_choice(choice: &str) -> (&str, bool) {
    match choice.strip_prefix("stripped_") {
        Some(wood) => (wood, true),
        None => (choice, false),
    }
}

/// Stripped choices turn logs and wood into their stripped versions, and leave
/// planks, stairs and the rest of the shapes alone.
fn strip_target(target: &str, stripped: bool, suffix: &str) -> String {
    let strip = stripped && ["_log", "_wood"].contains(&suffix) && !target.starts_with("minecraft:stripped_");
    if strip {
        target.replacen("minecraft:", "minecraft:stripped_", 1)
    } else {
        target.to_string()
    }
}

/// Rows of the wood map, with the wood picked for each shape.
fn rows<'a>(pick: impl Fn(&str) -> Option<&'a str>) -> HashMap<String, String> {
    WOOD_MAP
        .lines()
        .skip(1)
        .filter_map(|line| {
            let row: Vec<&str> = line.split('\t').collect();
            let source = row[0];
            let suffix = suffix_of(source)?;
            let (wood, stripped) = split_choice(pick(suffix)?);
            let target = row.get(column(wood)?)?;
            Some((source.to_string(), strip_target(target, stripped, suffix)))
        })
        .collect()
}

/// Structure blocks become `wood`; leaves and saplings become `leaves`.
/// Pass `None` to leave one of the two alone.
pub fn mixed_rules<'a>(wood: Option<&'a str>, leaves: Option<&'a str>) -> HashMap<String, String> {
    rows(|suffix| match suffix {
        "_leaves" | "_sapling" | "_propagule" => leaves,
        _ => wood,
    })
}

pub fn wood_rules(wood: &str, leaves: &str) -> HashMap<String, String> {
    mixed_rules(Some(wood), Some(leaves))
}

/// One wood per shape, e.g. `{"_log": "spruce", "_leaves": "cherry"}`.
pub fn category_rules(choices: &BTreeMap<String, String>) -> HashMap<String, String> {
    rows(|suffix| choices.get(suffix).map(|wood| wood.as_str()))
}

/// Folder label for a set of shape choices, e.g. `spruce_log_birch_planks`.
pub fn hierarchical_label(choices: &BTreeMap<String, String>) -> String {
    let ordered: Vec<&str> = SUFFIXES.iter().copied().filter(|suffix| choices.contains_key(*suffix)).collect();
    let Some((first, rest)) = ordered.split_first() else { return "custom".to_string() };
    let primary = choices[*first].clone();
    let mut parts = vec![primary.clone()];
    for suffix in rest {
        let wood = &choices[*suffix];
        if *first == "_log" && *suffix == "_wood" && *wood == primary {
            continue;
        }
        parts.push(format!("{wood}_{}", suffix.trim_start_matches('_')));
    }
    parts.join("_")
}

const WOOD_WORDS: [(&str, &str); 16] = [
    ("dark", "oak"),
    ("pale", "oak"),
    ("red", "poplar"),
    ("orange", "poplar"),
    ("yellow", "poplar"),
    ("", "poplar"),
    ("", "oak"),
    ("", "spruce"),
    ("", "birch"),
    ("", "jungle"),
    ("", "acacia"),
    ("", "mangrove"),
    ("", "cherry"),
    ("", "crimson"),
    ("", "warped"),
    ("", "bamboo"),
];

/// Length of the wood word starting at `at`, if one starts there.
/// With `joined` the wood may sit inside a joined name such as `OakHouse`.
fn wood_at(text: &str, at: usize, joined: bool) -> Option<usize> {
    let rest = &text[at..];
    for (first, second) in WOOD_WORDS {
        let mut end = 0;
        if !first.is_empty() {
            if !rest.get(..first.len()).is_some_and(|head| head.eq_ignore_ascii_case(first)) {
                continue;
            }
            end = first.len();
            if let Some(join) = rest[end..].chars().next().filter(|c| [' ', '_', '-'].contains(c)) {
                end += join.len_utf8();
            }
        }
        if !rest.get(end..end + second.len()).is_some_and(|tail| tail.eq_ignore_ascii_case(second)) {
            continue;
        }
        end += second.len();
        let next = rest[end..].chars().next();
        let closed = match next {
            None => true,
            Some(c) if !c.is_ascii_alphabetic() => true,
            Some(c) => joined && c.is_ascii_uppercase(),
        };
        if closed {
            return Some(end);
        }
    }
    None
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect(),
        None => String::new(),
    }
}

/// Puts the new wood into a file or blueprint name, keeping its capitalisation.
/// Names without a wood in them get the wood put in front, like the Python tool.
/// With `joined` a wood inside a joined name, such as `OakHouse`, is renamed too.
pub fn rename_wood(text: &str, label: &str, joined: bool) -> String {
    let mut out = String::new();
    let mut at = 0;
    let mut changed = false;
    while at < text.len() {
        let before = text[..at].chars().next_back();
        let here = text[at..].chars().next();
        let boundary = match before {
            None => true,
            Some(c) if !c.is_ascii_alphabetic() => true,
            Some(c) => joined && c.is_lowercase() && here.is_some_and(|n| n.is_ascii_uppercase()),
        };
        if boundary {
            if let Some(len) = wood_at(text, at, joined) {
                let matched = &text[at..at + len];
                let separator = if matched.contains(' ') {
                    ' '
                } else if matched.contains('-') {
                    '-'
                } else {
                    '_'
                };
                let word = label.replace('_', &separator.to_string());
                let letters: Vec<char> = matched.chars().filter(|c| c.is_alphabetic()).collect();
                let shouting = !letters.is_empty() && letters.iter().all(|c| c.is_uppercase());
                let replaced = if shouting {
                    word.to_uppercase()
                } else if matched.chars().next().is_some_and(|c| c.is_uppercase()) {
                    if separator == ' ' {
                        word.split(' ').map(capitalised).collect::<Vec<_>>().join(" ")
                    } else {
                        capitalised(&word)
                    }
                } else {
                    word
                };
                out.push_str(&replaced);
                at += len;
                changed = true;
                continue;
            }
        }
        let next = text[at..].chars().next().expect("char boundary");
        out.push(next);
        at += next.len_utf8();
    }
    if changed { out } else { format!("{label}_{text}") }
}

/// Renames the wood inside a blueprint's header title, leaving other fields alone.
pub fn rename_header(header: &[u8], label: &str, joined: bool) -> Res<Vec<u8>> {
    if header.is_empty() {
        return Ok(Vec::new());
    }
    let Some(Value::Compound(mut root)) = nbt_value(header) else { return Ok(header.to_vec()) };
    let mut changed = false;
    for key in ["Name", "name", "Title", "title"] {
        if let Some(Value::String(text)) = root.get(key) {
            let renamed = rename_wood(text, label, joined);
            if renamed != *text {
                root.insert(key.to_string(), Value::String(renamed));
                changed = true;
            }
        }
    }
    if !changed {
        return Ok(header.to_vec());
    }
    Ok(fastnbt::to_bytes(&root)?)
}

/// Every block the wood map knows as a source, for the block pickers.
pub fn wood_blocks() -> Vec<String> {
    WOOD_MAP.lines().skip(1).filter_map(|line| line.split('\t').next()).map(str::to_string).collect()
}

/// Every block name used in a blueprint's palettes.
pub fn palette_names(bp: &Bp) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(Value::List(regions)) = bp.root.get("BlockRegion") {
        for region in regions {
            let Value::Compound(region) = region else { continue };
            let Some(Value::Compound(states)) = region.get("BlockStates") else { continue };
            let Some(Value::List(palette)) = states.get("palette") else { continue };
            names.extend(palette.iter().filter_map(name_ref).map(str::to_string));
        }
    }
    names
}

const STONE_ROWS: &str = "
    stone:SLB cobblestone:SLW mossy_cobblestone:SLW smooth_stone:L stone_bricks:SLW mossy_stone_bricks:SLW cracked_stone_bricks chiseled_stone_bricks
    granite:SLW polished_granite:SL diorite:SLW polished_diorite:SL andesite:SLW polished_andesite:SL
    deepslate cobbled_deepslate:SLW polished_deepslate:SLW deepslate_bricks:SLW cracked_deepslate_bricks deepslate_tiles:SLW cracked_deepslate_tiles chiseled_deepslate
    tuff:SLW polished_tuff:SLW tuff_bricks:SLW chiseled_tuff chiseled_tuff_bricks
    blackstone:SLW polished_blackstone:SLWB polished_blackstone_bricks:SLW cracked_polished_blackstone_bricks chiseled_polished_blackstone gilded_blackstone
    basalt smooth_basalt polished_basalt calcite dripstone_block obsidian crying_obsidian netherrack
    sandstone:SLW smooth_sandstone:SL cut_sandstone:L chiseled_sandstone red_sandstone:SLW smooth_red_sandstone:SL cut_red_sandstone:L chiseled_red_sandstone
    bricks:SLW mud_bricks:SLW resin_bricks:SLW chiseled_resin_bricks
    nether_bricks:SLW red_nether_bricks:SLW cracked_nether_bricks chiseled_nether_bricks
    quartz_block:SL smooth_quartz:SL quartz_bricks chiseled_quartz_block quartz_pillar
    prismarine:SLW prismarine_bricks:SL dark_prismarine:SL purpur_block:SL purpur_pillar end_stone end_stone_bricks:SLW
    sulfur:SLW polished_sulfur:SLW sulfur_bricks:SLW chiseled_sulfur cinnabar:SLW polished_cinnabar:SLW cinnabar_bricks:SLW chiseled_cinnabar";

/// Stone families with every shape each one comes in: (material, shape, block name).
pub fn stone_table() -> Vec<(&'static str, Vec<(&'static str, String)>)> {
    STONE_ROWS
        .split_whitespace()
        .map(|row| {
            let (name, flags) = row.split_once(':').unwrap_or((row, ""));
            let base = match name {
                "quartz_block" => "quartz".to_string(),
                "purpur_block" => "purpur".to_string(),
                other => other.replace("bricks", "brick").replace("tiles", "tile"),
            };
            let mut shapes: Vec<(&'static str, String)> = vec![("", name.to_string())];
            for (flag, suffix) in [
                ('S', "_stairs"),
                ('L', "_slab"),
                ('W', "_wall"),
                ('B', "_button"),
                ('B', "_pressure_plate"),
            ] {
                if flags.contains(flag) {
                    shapes.push((suffix, format!("{base}{suffix}")));
                }
            }
            (name, shapes)
        })
        .collect()
}

/// The family and shape of a stone block, e.g. `minecraft:stone_stairs` -> ("stone", "_stairs").
pub fn stone_shape(block_id: &str) -> Option<(&'static str, &'static str)> {
    let name = block_id.strip_prefix("minecraft:")?;
    stone_table().into_iter().find_map(|(family, shapes)| {
        shapes.into_iter().find(|(_, block)| block == name).map(|(shape, _)| (family, shape))
    })
}

/// Swaps each chosen stone block for the same shape in `material`. Blocks that have
/// no such shape are returned untouched so the caller can report them.
pub fn stone_swaps(material: &str, chosen: &[String]) -> (HashMap<String, String>, Vec<String>) {
    let table = stone_table();
    let Some((_, target)) = table.iter().find(|(family, _)| *family == material) else {
        return (HashMap::new(), chosen.to_vec());
    };
    let mut swaps = HashMap::new();
    let mut kept = Vec::new();
    for block in chosen {
        let found = stone_shape(block).and_then(|(_, shape)| {
            target.iter().find(|(s, _)| *s == shape).map(|(_, name)| format!("minecraft:{name}"))
        });
        match found {
            Some(new) if new != *block => {
                swaps.insert(block.clone(), new);
            }
            _ => kept.push(block.clone()),
        }
    }
    (swaps, kept)
}

pub fn parse_rules(text: &str) -> HashMap<String, String> {
    let id = |raw: &str| {
        let clean = raw.trim().to_lowercase();
        if clean.is_empty() || clean.contains(':') { clean } else { format!("minecraft:{clean}") }
    };
    text.lines()
        .filter_map(|line| {
            let line = line.split('#').next()?;
            let (a, b) = line.split_once("->").or_else(|| line.split_once('='))?;
            let (a, b) = (id(a), id(b));
            (!a.is_empty() && !b.is_empty()).then_some((a, b))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wood_and_leaves_map_separately() {
        let rules = wood_rules("spruce", "cherry");
        assert_eq!(rules["minecraft:oak_stairs"], "minecraft:spruce_stairs");
        assert_eq!(rules["minecraft:oak_leaves"], "minecraft:cherry_leaves");
    }

    #[test]
    fn erase_and_round_trip() {
        let states = compound([("palette", Value::List(vec![compound([("Name", Value::String("minecraft:stone".into()))])]))]);
        let region = compound([("X", Value::Int(0)), ("Y", Value::Int(0)), ("Z", Value::Int(0)), ("BlockStates", states)]);
        let root = HashMap::from([("BlockRegion".to_string(), Value::List(vec![region])), ("DataVersion".to_string(), Value::Int(1))]);
        let mut bp = Bp { header: vec![1], thumb: vec![2], root };
        assert!(to_schem(&bp, 3, true).is_ok());
        assert_eq!(swap(&mut bp, &|_| Some(AIR.into())), 1);
        let again = read_bp(&write_bp(&bp).unwrap()).unwrap();
        assert!(to_schem(&again, 3, true).is_err());
    }

    #[test]
    fn shapes_are_recognised() {
        assert_eq!(suffix_of("minecraft:oak_stairs"), Some("_stairs"));
        assert_eq!(suffix_of("minecraft:stripped_dark_oak_log"), Some("_log"));
        assert_eq!(suffix_of("minecraft:crimson_stem"), Some("_log"));
        assert_eq!(suffix_of("minecraft:bamboo_mosaic"), Some("_wood"));
        assert_eq!(suffix_of("minecraft:nether_wart_block"), Some("_leaves"));
        assert_eq!(suffix_of("minecraft:potted_oak_sapling"), Some("_sapling"));
        assert_eq!(suffix_of("minecraft:stone"), None);
    }

    #[test]
    fn mix_and_categories_pick_their_own_wood() {
        let mix = mixed_rules(Some("spruce"), None);
        assert_eq!(mix["minecraft:oak_planks"], "minecraft:spruce_planks");
        assert!(!mix.contains_key("minecraft:oak_leaves"));

        let foliage = mixed_rules(None, Some("cherry"));
        assert_eq!(foliage["minecraft:oak_leaves"], "minecraft:cherry_leaves");
        assert!(!foliage.contains_key("minecraft:oak_planks"));

        let choices = BTreeMap::from([("_log".to_string(), "birch".to_string()), ("_leaves".to_string(), "cherry".to_string())]);
        let rules = category_rules(&choices);
        assert_eq!(rules["minecraft:oak_log"], "minecraft:birch_log");
        assert_eq!(rules["minecraft:oak_leaves"], "minecraft:cherry_leaves");
        assert!(!rules.contains_key("minecraft:oak_planks"));
    }

    #[test]
    fn names_and_labels_follow_the_python_rules() {
        assert_eq!(rename_wood("oak_house", "spruce", false), "spruce_house");
        assert_eq!(rename_wood("Oak House", "spruce", false), "Spruce House");
        assert_eq!(rename_wood("OAK_HOUSE", "dark_oak", false), "DARK_OAK_HOUSE");
        assert_eq!(rename_wood("oak-house", "birch", false), "birch-house");
        assert_eq!(rename_wood("dark_oak_barn", "cherry", false), "cherry_barn");
        assert_eq!(rename_wood("my_castle", "spruce", false), "spruce_my_castle");
        // Joined names only change when the option is on.
        assert_eq!(rename_wood("OakHouse", "spruce", false), "spruce_OakHouse");
        assert_eq!(rename_wood("OakHouse", "spruce", true), "SpruceHouse");
        assert_eq!(rename_wood("MyOakTree", "birch", true), "MyBirchTree");
        assert_eq!(rename_wood("oakHouse", "spruce", true), "spruceHouse");
        let shapes = BTreeMap::from([
            ("_log".to_string(), "spruce".to_string()),
            ("_wood".to_string(), "spruce".to_string()),
            ("_planks".to_string(), "birch".to_string()),
        ]);
        assert_eq!(hierarchical_label(&shapes), "spruce_birch_planks");
        let mixed = BTreeMap::from([("_wood".to_string(), "spruce".to_string()), ("_leaves".to_string(), "cherry".to_string())]);
        assert_eq!(hierarchical_label(&mixed), "spruce_cherry_leaves");
    }

    #[test]
    fn boats_and_rafts_are_mapped() {
        let rules = wood_rules("spruce", "cherry");
        assert_eq!(rules["minecraft:oak_boat"], "minecraft:spruce_boat");
        assert_eq!(rules["minecraft:oak_chest_boat"], "minecraft:spruce_chest_boat");
        assert_eq!(rules["minecraft:oak_raft"], "minecraft:spruce_boat");
        assert_eq!(rules["minecraft:oak_chest_raft"], "minecraft:spruce_chest_boat");
        // Bamboo is the one wood whose boats are rafts.
        let bamboo = wood_rules("bamboo", "cherry");
        assert_eq!(bamboo["minecraft:oak_boat"], "minecraft:bamboo_raft");
        assert_eq!(bamboo["minecraft:oak_chest_boat"], "minecraft:bamboo_chest_raft");
        // The poplar leaf colours share the poplar wood.
        let poplar = wood_rules("poplar", "cherry");
        assert_eq!(poplar["minecraft:oak_boat"], "minecraft:poplar_boat");
    }

    #[test]
    fn stripped_choices_strip_only_logs_and_wood() {
        assert_eq!(split_choice("stripped_spruce"), ("spruce", true));
        assert_eq!(split_choice("spruce"), ("spruce", false));
        let rules = wood_rules("stripped_spruce", "cherry");
        assert_eq!(rules["minecraft:oak_log"], "minecraft:stripped_spruce_log");
        assert_eq!(rules["minecraft:oak_wood"], "minecraft:stripped_spruce_wood");
        assert_eq!(rules["minecraft:stripped_oak_log"], "minecraft:stripped_spruce_log");
        assert_eq!(rules["minecraft:oak_planks"], "minecraft:spruce_planks");
        assert_eq!(rules["minecraft:oak_stairs"], "minecraft:spruce_stairs");
        assert_eq!(rules["minecraft:oak_leaves"], "minecraft:cherry_leaves");
        // Bamboo and the nether woods keep their own log names.
        assert_eq!(wood_rules("stripped_bamboo", "cherry")["minecraft:oak_log"], "minecraft:stripped_bamboo_block");
        assert_eq!(wood_rules("stripped_crimson", "cherry")["minecraft:oak_log"], "minecraft:stripped_crimson_stem");
        // A stripped choice is still usable one shape at a time.
        let shapes = BTreeMap::from([("_log".to_string(), "stripped_birch".to_string())]);
        let picked = category_rules(&shapes);
        assert_eq!(picked["minecraft:oak_log"], "minecraft:stripped_birch_log");
        assert!(!picked.contains_key("minecraft:oak_planks"));
        assert_eq!(hierarchical_label(&shapes), "stripped_birch");
    }

    #[test]
    fn header_titles_are_read_and_renamed() {
        let header = fastnbt::to_bytes(&compound([
            ("Name", Value::String("Oak House".into())),
            ("Author", Value::String("Manish".into())),
        ]))
        .unwrap();
        assert_eq!(header_text(&header, "Name").as_deref(), Some("Oak House"));
        let renamed = rename_header(&header, "spruce", false).unwrap();
        assert_eq!(header_text(&renamed, "Name").as_deref(), Some("Spruce House"));
        assert_eq!(header_text(&renamed, "Author").as_deref(), Some("Manish"));
        // An unreadable header is left exactly as it was.
        assert_eq!(rename_header(&[1, 2, 3], "spruce", false).unwrap(), vec![1, 2, 3]);
    }

    #[test]
    fn missing_log_axis_is_filled_in_for_worldpainter() {
        // Axiom leaves the default state out; WorldPainter needs the axis spelled out.
        assert_eq!(state_name(&compound([("Name", Value::String("minecraft:oak_log".into()))])), "minecraft:oak_log[axis=y]");
        assert_eq!(state_name(&compound([("Name", Value::String("minecraft:acacia_wood".into()))])), "minecraft:acacia_wood[axis=y]");
        assert_eq!(state_name(&compound([("Name", Value::String("minecraft:stripped_bamboo_block".into()))])), "minecraft:stripped_bamboo_block[axis=y]");
        assert_eq!(state_name(&compound([("Name", Value::String("minecraft:polished_basalt".into()))])), "minecraft:polished_basalt[axis=y]");
        assert_eq!(state_name(&compound([("Name", Value::String("minecraft:mushroom_stem".into()))])), "minecraft:mushroom_stem");
        assert_eq!(state_name(&compound([("Name", Value::String("minecraft:oak_planks".into()))])), "minecraft:oak_planks");
        // An axis that is already there is kept as it is.
        let with_axis = compound([
            ("Name", Value::String("minecraft:oak_log".into())),
            ("Properties", compound([("axis", Value::String("x".into()))])),
        ]);
        assert_eq!(state_name(&with_axis), "minecraft:oak_log[axis=x]");
    }

    #[test]
    fn version_three_nesting_can_be_turned_off() {
        let mut bp = two_block_blueprint();
        let chest = compound([
            ("id", Value::String("minecraft:chest".into())),
            ("x", Value::Int(0)),
            ("y", Value::Int(0)),
            ("z", Value::Int(0)),
            ("LootTable", Value::String("minecraft:chests/simple_dungeon".into())),
        ]);
        bp.root.insert("BlockEntities".to_string(), Value::List(vec![chest]));
        for nest in [true, false] {
            let schem = to_schem(&bp, 3, nest).unwrap();
            let Some(Value::Compound(root)) = nbt_value(&schem) else { panic!("no compound") };
            let Some(Value::Compound(holder)) = root.get("Schematic") else { panic!("no schematic") };
            let Some(Value::Compound(blocks)) = holder.get("Blocks") else { panic!("no blocks") };
            let Some(Value::List(entities)) = blocks.get("BlockEntities") else { panic!("no block entities") };
            let Some(Value::Compound(first)) = entities.first() else { panic!("no block entity") };
            assert!(first.contains_key("Pos") && first.contains_key("Id"));
            assert_eq!(first.contains_key("Data"), nest, "nest = {nest}");
            if !nest {
                assert!(first.contains_key("LootTable"), "flat data should stay on the entry");
            }
        }
    }

    #[test]
    fn stone_keeps_its_shape() {
        let chosen = vec![
            "minecraft:stone_stairs".to_string(),
            "minecraft:stone".to_string(),
            "minecraft:stone_button".to_string(),
        ];
        let (swaps, kept) = stone_swaps("deepslate_bricks", &chosen);
        assert_eq!(swaps["minecraft:stone_stairs"], "minecraft:deepslate_brick_stairs");
        assert_eq!(swaps["minecraft:stone"], "minecraft:deepslate_bricks");
        assert_eq!(kept, ["minecraft:stone_button"]);
        assert_eq!(stone_shape("minecraft:purpur_slab"), Some(("purpur_block", "_slab")));
    }

    #[test]
    fn schematics_round_trip_in_both_versions() {
        let bp = two_block_blueprint();
        for version in [2u8, 3u8] {
            let schem = to_schem(&bp, version, true).unwrap();
            let (size, blocks) = read_blocks(&schem, true).unwrap();
            assert_eq!(size, [2, 1, 1], "version {version} size");
            assert_eq!(blocks.len(), 2, "version {version} blocks");
            let back = from_schem(&schem, "house").unwrap();
            let names = palette_names(&back);
            assert!(names.contains(&"minecraft:oak_planks".to_string()), "version {version}: {names:?}");
            let (size, blocks) = read_blocks(&write_bp(&back).unwrap(), false).unwrap();
            assert_eq!(size, [2, 1, 1]);
            assert_eq!(blocks[1].0, [1, 0, 0]);
        }
    }

    /// One section holding two blocks side by side: oak planks then oak stairs.
    fn two_block_blueprint() -> Bp {
        let palette = Value::List(vec![
            compound([("Name", Value::String(AIR.into()))]),
            compound([("Name", Value::String("minecraft:oak_planks".into()))]),
            compound([("Name", Value::String("minecraft:oak_stairs".into()))]),
        ]);
        let mut longs = vec![0i64; 256];
        longs[0] = 1 | (2 << 4);
        let states = compound([("palette", palette), ("data", Value::LongArray(LongArray::new(longs)))]);
        let region = compound([("X", Value::Int(0)), ("Y", Value::Int(0)), ("Z", Value::Int(0)), ("BlockStates", states)]);
        let root = HashMap::from([("BlockRegion".to_string(), Value::List(vec![region])), ("DataVersion".to_string(), Value::Int(1))]);
        Bp { header: Vec::new(), thumb: Vec::new(), root }
    }
}

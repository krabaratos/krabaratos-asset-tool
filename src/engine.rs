use fastnbt::{ByteArray, IntArray, Value};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};

const MAGIC: [u8; 4] = [0x0A, 0xE5, 0xBB, 0x36];
const KEYS: [&str; 4] = ["id", "", "Name", "name"];
const AIR: &str = "minecraft:air";
type Compound = HashMap<String, Value>;
pub type Res<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub struct Bp {
    header: Vec<u8>,
    thumb: Vec<u8>,
    root: Compound,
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

fn state_name(entry: &Value) -> String {
    let mut entry = entry.clone();
    let name = name_of(&mut entry).cloned().unwrap_or_else(|| AIR.into());
    if ["minecraft:cave_air", "minecraft:void_air", "minecraft:structure_void"].contains(&name.as_str()) {
        return AIR.into();
    }
    let Value::Compound(map) = &entry else { return name };
    let Some(Value::Compound(props)) = map.get("Properties").or_else(|| map.get("properties")) else { return name };
    let sorted: BTreeMap<_, _> = props.iter().collect();
    let list: Vec<String> = sorted
        .iter()
        .filter_map(|(k, v)| match v {
            Value::String(v) => Some(format!("{k}={v}")),
            _ => None,
        })
        .collect();
    if list.is_empty() { name } else { format!("{name}[{}]", list.join(",")) }
}

/// Sponge version 3 schematic with block entities (entities are not copied).
pub fn to_schem(bp: &Bp) -> Res<Vec<u8>> {
    let version = int(bp.root.get("DataVersion")).ok_or("blueprint has no DataVersion")?;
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
            block_entities.push(compound([
                ("Pos", Value::IntArray(IntArray::new(vec![p.0 - low[0], p.1 - low[1], p.2 - low[2]]))),
                ("Id", Value::String(id.clone())),
                ("Data", Value::Compound(rest)),
            ]));
        }
    }

    let palette: Compound = ids.into_iter().map(|(k, v)| (k, Value::Int(v as i32))).collect();
    let short = |v: usize| Value::Short(v as u16 as i16);
    let schematic = compound([
        ("Version", Value::Int(3)),
        ("DataVersion", Value::Int(version)),
        ("Width", short(size[0])),
        ("Height", short(size[1])),
        ("Length", short(size[2])),
        ("Offset", Value::IntArray(IntArray::new(low.to_vec()))),
        ("Blocks", compound([
            ("Palette", Value::Compound(palette)),
            ("Data", Value::ByteArray(ByteArray::new(data))),
            ("BlockEntities", Value::List(block_entities)),
        ])),
    ]);
    gzip(&fastnbt::to_bytes(&compound([("Schematic", schematic)]))?)
}

const WOOD_MAP: &str = include_str!("wood_map.tsv");

pub fn targets() -> Vec<&'static str> {
    WOOD_MAP.lines().next().unwrap_or("").split('\t').skip(1).collect()
}

/// Structure blocks become `wood`; leaves and saplings become `leaves`.
pub fn wood_rules(wood: &str, leaves: &str) -> HashMap<String, String> {
    let all = targets();
    let column = |w: &str| all.iter().position(|t| *t == w).map(|i| i + 1);
    WOOD_MAP
        .lines()
        .skip(1)
        .filter_map(|line| {
            let row: Vec<&str> = line.split('\t').collect();
            let source = row[0];
            let foliage = ["leaves", "sapling", "propagule", "wart_block"].iter().any(|e| source.ends_with(e));
            let new = row.get(column(if foliage { leaves } else { wood })?)?;
            Some((source.to_string(), new.to_string()))
        })
        .collect()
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
        assert!(to_schem(&bp).is_ok());
        assert_eq!(swap(&mut bp, &|_| Some(AIR.into())), 1);
        let again = read_bp(&write_bp(&bp).unwrap()).unwrap();
        assert!(to_schem(&again).is_err());
    }
}

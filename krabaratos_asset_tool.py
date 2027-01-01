#!/usr/bin/env python3
"""
Axiom .bp Asset Toolkit — All-in-One Desktop GUI & CLI Engine
Minecraft Java 26.4 (All 13 Wood Families + 3 Poplar Leaf Colors)
Modes 1-6: Batch wood & any-block palette swapping (.bp -> .bp)
Mode 7:    Batch convert Axiom Blueprints (.bp -> .schem v2/v3)
Requires:  pip install nbtlib
"""

import argparse
import base64
import gzip
import io
import json
import math
import re
import struct
import sys
import tempfile
import threading
import webbrowser
import zipfile
import zlib
import tkinter as tk
from pathlib import Path
from tkinter import ttk

import nbtlib
from nbtlib.tag import (
    ByteArray,
    Compound,
    Double,
    Int,
    IntArray,
    List,
    Short,
    String,
)

# ==============================================================================
# CORE DATA & CONSTANTS
# ==============================================================================

INPUT_DIR = "./input"
OUTPUT_DIR = "./output"
CUSTOM_PALETTE_FILE = "./custom_palette.txt"
INPUT_BP_DIR = "./input_bp"
OUTPUT_SCHEM_DIR = "./output_schem"

ALL_WOODS = [
    "oak",
    "spruce",
    "birch",
    "jungle",
    "acacia",
    "dark_oak",
    "mangrove",
    "cherry",
    "pale_oak",
    "poplar",
    "bamboo",
    "crimson",
    "warped",
]

ALL_VARIANT_TARGETS = [
    ("oak", None, "oak"),
    ("spruce", None, "spruce"),
    ("birch", None, "birch"),
    ("jungle", None, "jungle"),
    ("acacia", None, "acacia"),
    ("dark_oak", None, "dark_oak"),
    ("mangrove", None, "mangrove"),
    ("cherry", None, "cherry"),
    ("pale_oak", None, "pale_oak"),
    ("poplar", "red_poplar", "red_poplar"),
    ("poplar", "orange_poplar", "orange_poplar"),
    ("poplar", "yellow_poplar", "yellow_poplar"),
    ("bamboo", None, "bamboo"),
    ("crimson", None, "crimson"),
    ("warped", None, "warped"),
]

ALL_LEAF_CHOICES = [
    "oak",
    "spruce",
    "birch",
    "jungle",
    "acacia",
    "dark_oak",
    "mangrove",
    "cherry",
    "pale_oak",
    "red_poplar",
    "orange_poplar",
    "yellow_poplar",
    "azalea",
    "flowering_azalea",
    "bamboo",
    "crimson",
    "warped",
]

DEFAULT_POPLAR_LEAF = "yellow_poplar"

STRUCTURAL_HIERARCHY = [
    "_log",
    "_wood",
    "_planks",
    "_stairs",
    "_slab",
    "_fence",
    "_fence_gate",
    "_door",
    "_trapdoor",
    "_wall_hanging_sign",
    "_hanging_sign",
    "_wall_sign",
    "_sign",
    "_pressure_plate",
    "_button",
    "_shelf",
    "_chest_boat",
    "_chest_raft",
    "_boat",
    "_raft",
    "_leaves",
    "_sapling",
    "_propagule",
]

DETECTION_SUFFIXES = sorted(STRUCTURAL_HIERARCHY, key=len, reverse=True)

SOURCE_WOOD_PREFIXES = (
    r"^(?:stripped_)?"
    r"(?:dark_oak|pale_oak|red_poplar|orange_poplar|yellow_poplar|poplar|oak|spruce|birch|jungle|acacia|mangrove|cherry|crimson|warped|bamboo)"
)

NETHER_STEM_WOODS = {"crimson", "warped"}
POPLAR_LEAF_VARIANTS = {"red_poplar", "orange_poplar", "yellow_poplar"}
AXIOM_MAGIC = 0x0AE5BB36
PALETTE_ID_KEYS = ("id", "", "Name", "name")

DEFAULT_TEMPLATES = {
    "all": "{wood}/{dir}/{stem}{ext}",
    "unify": "{wood}/{dir}/{stem}{ext}",
    "mix": "{tag}/{dir}/{stem}{ext}",
    "variant": "{tag}/{dir}/{stem}{ext}",
    "exact": "{tag}/{dir}/{stem}{ext}",
    "dict": "custom_palette/{dir}/{stem}{ext}",
    "schem": "{dir}/{stem}.schem",
}

WOOD_NAME_REGEX = re.compile(
    r"(?<![A-Za-z])(dark[ _-]?oak|pale[ _-]?oak|red[ _-]?poplar|orange[ _-]?poplar|yellow[ _-]?poplar|poplar|oak|spruce|birch|jungle|acacia|mangrove|cherry|crimson|warped|bamboo)(?![A-Za-z])",
    re.IGNORECASE,
)

OPTIONS = {"joined_words": False, "nest_v3": True}
JOINED_WOOD_REGEX = re.compile(  # also finds the wood inside joined names such as OakHouse
    r"(?:(?<![A-Za-z])|(?-i:(?<=[a-z])(?=[A-Z])))"
    + WOOD_NAME_REGEX.pattern.replace("(?<![A-Za-z])", "").replace("(?![A-Za-z])", "")
    + r"(?:(?![A-Za-z])|(?-i:(?=[A-Z])))",
    re.IGNORECASE,
)

DEFAULT_CUSTOM_PALETTE_CONTENT = """# ==============================================================================
# AXIOM .BP ASSET TOOLKIT — EXTERNAL CUSTOM BLOCK PALETTE
# ==============================================================================
# Format:   source_block_id -> target_block_id   (also supports '=' or ',')
# Examples:
#   minecraft:oak_log -> minecraft:spruce_log
#   minecraft:cobblestone -> minecraft:mossy_cobblestone
#   stone -> tuff
# ==============================================================================

minecraft:oak_leaves -> minecraft:spruce_leaves
minecraft:oak_log -> minecraft:spruce_log
minecraft:oak_wood -> minecraft:spruce_wood
"""


# ==============================================================================
# CORE .BP & .SCHEM PROCESSING ENGINE
# ==============================================================================

def normalize_block_id(raw_id: str) -> str:
    clean = raw_id.strip().strip('"').strip("'").lower()
    if not clean:
        return ""
    return f"minecraft:{clean}" if ":" not in clean else clean


def ensure_custom_palette_file(palette_path: Path) -> None:
    if not palette_path.exists():
        palette_path.parent.mkdir(parents=True, exist_ok=True)
        palette_path.write_text(DEFAULT_CUSTOM_PALETTE_CONTENT, encoding="utf-8")


def parse_custom_palette_text(raw_text: str) -> dict[str, str]:
    mapping: dict[str, str] = {}
    for raw_line in raw_text.splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        if "#" in line:
            line = line.split("#", 1)[0].strip()
        if "->" in line:
            src_raw, dst_raw = line.split("->", 1)
        elif "=" in line:
            src_raw, dst_raw = line.split("=", 1)
        elif "," in line:
            src_raw, dst_raw = line.split(",", 1)
        else:
            continue
        src_id = normalize_block_id(src_raw)
        dst_id = normalize_block_id(dst_raw)
        if src_id and dst_id and src_id != dst_id:
            mapping[src_id] = dst_id
    return mapping


def load_custom_palette(palette_path: Path) -> dict[str, str]:
    ensure_custom_palette_file(palette_path)
    return parse_custom_palette_text(palette_path.read_text(encoding="utf-8"))


def build_hierarchical_label(
    wood_by_suffix: dict[str, str],
    base_prefix: str = "",
    collapse_wood_and_log: bool = True,
) -> str:
    ordered_suffixes = [s for s in STRUCTURAL_HIERARCHY if s in wood_by_suffix]
    if not ordered_suffixes:
        return base_prefix or "custom"
    primary_suffix = ordered_suffixes[0]
    primary_wood = wood_by_suffix[primary_suffix]
    parts = [primary_wood]
    for suffix in ordered_suffixes[1:]:
        w = wood_by_suffix[suffix]
        if collapse_wood_and_log and primary_suffix == "_log" and suffix == "_wood" and w == primary_wood:
            continue
        parts.append(f"{w}_{suffix.lstrip('_')}")
    joined = "_".join(parts)
    if base_prefix:
        clean_prefix = base_prefix.strip("_- ")
        return f"{clean_prefix}_{joined}" if clean_prefix else joined
    return joined


def rename_wood_string(text: str, replacement_label: str) -> str:
    def replacer(match: re.Match) -> str:
        matched = match.group(0)
        sep = " " if " " in matched else ("-" if "-" in matched else "_")
        new_word = replacement_label.replace("_", sep)
        if matched.isupper():
            return new_word.upper()
        if matched[0].isupper():
            return (
                " ".join(w.capitalize() for w in new_word.split(" "))
                if sep == " "
                else new_word.title()
            )
        return new_word

    pattern = JOINED_WOOD_REGEX if OPTIONS["joined_words"] else WOOD_NAME_REGEX
    if pattern.search(text):
        return pattern.sub(replacer, text)
    return f"{replacement_label}_{text}"


def rename_wood_in_path(rel_path: Path, replacement_label: str) -> Path:
    """Rename the file only; folder names are left as they are."""
    return rel_path.with_name(rename_wood_string(rel_path.stem, replacement_label) + rel_path.suffix)


def update_header_name(header_bytes: bytes, replacement_label: str) -> bytes:
    if not header_bytes:
        return header_bytes
    try:
        header_nbt = nbtlib.File.parse(io.BytesIO(header_bytes))
        changed = False
        for key in ("Name", "name", "Title", "title"):
            if key in header_nbt:
                old_val = str(header_nbt[key])
                new_val = rename_wood_string(old_val, replacement_label)
                if new_val != old_val:
                    header_nbt[key] = nbtlib.String(new_val)
                    changed = True
        if not changed:
            return header_bytes
        out = io.BytesIO()
        header_nbt.write(out)
        return out.getvalue()
    except Exception:
        return header_bytes


def detect_suffix(block_id: str) -> tuple[str | None, bool]:
    if not block_id.startswith("minecraft:"):
        return None, False
    name = block_id[len("minecraft:"):]
    special = {
        "crimson_stem": ("_log", False),
        "warped_stem": ("_log", False),
        "stripped_crimson_stem": ("_log", True),
        "stripped_warped_stem": ("_log", True),
        "bamboo_block": ("_log", False),
        "stripped_bamboo_block": ("_log", True),
        "crimson_hyphae": ("_wood", False),
        "warped_hyphae": ("_wood", False),
        "stripped_crimson_hyphae": ("_wood", True),
        "stripped_warped_hyphae": ("_wood", True),
        "bamboo_mosaic": ("_wood", False),
        "bamboo_mosaic_stairs": ("_stairs", False),
        "bamboo_mosaic_slab": ("_slab", False),
        "nether_wart_block": ("_leaves", False),
        "warped_wart_block": ("_leaves", False),
        "azalea_leaves": ("_leaves", False),
        "flowering_azalea_leaves": ("_leaves", False),
        "red_poplar_leaves": ("_leaves", False),
        "orange_poplar_leaves": ("_leaves", False),
        "yellow_poplar_leaves": ("_leaves", False),
        "mangrove_propagule": ("_propagule", False),
        "potted_mangrove_propagule": ("_propagule", False),
        "crimson_fungus": ("_sapling", False),
        "warped_fungus": ("_sapling", False),
    }
    if name in special:
        return special[name]
    if name.startswith("potted_") and name.endswith("_sapling"):
        return "_sapling", False
    is_stripped = name.startswith("stripped_")
    for suffix in DETECTION_SUFFIXES:
        if re.match(rf"{SOURCE_WOOD_PREFIXES}{re.escape(suffix)}$", name):
            return suffix, is_stripped
    return None, False


def build_target_block(suffix: str, is_stripped: bool, target_wood: str) -> str:
    base_wood = (
        "poplar"
        if target_wood in POPLAR_LEAF_VARIANTS
        else ("oak" if target_wood in ("azalea", "flowering_azalea") else target_wood)
    )

    if base_wood in NETHER_STEM_WOODS:
        if suffix == "_log":
            return f"minecraft:{'stripped_' if is_stripped else ''}{base_wood}_stem"
        if suffix == "_wood":
            return f"minecraft:{'stripped_' if is_stripped else ''}{base_wood}_hyphae"
        if suffix == "_leaves":
            return "minecraft:nether_wart_block" if base_wood == "crimson" else "minecraft:warped_wart_block"
        if suffix in ("_sapling", "_propagule"):
            return f"minecraft:{base_wood}_fungus"

    if base_wood == "bamboo":
        if suffix == "_log":
            return f"minecraft:{'stripped_' if is_stripped else ''}bamboo_block"
        if suffix == "_wood":
            return "minecraft:bamboo_mosaic"
        if suffix == "_leaves":
            return "minecraft:bamboo"
        if suffix in ("_sapling", "_propagule"):
            return "minecraft:bamboo_sapling"
        if suffix in ("_boat", "_raft"):
            return "minecraft:bamboo_raft"
        if suffix in ("_chest_boat", "_chest_raft"):
            return "minecraft:bamboo_chest_raft"

    if suffix == "_leaves":
        if target_wood in POPLAR_LEAF_VARIANTS or target_wood in ("azalea", "flowering_azalea"):
            return f"minecraft:{target_wood}_leaves"
        if target_wood == "poplar":
            return f"minecraft:{DEFAULT_POPLAR_LEAF}_leaves"

    if suffix in ("_sapling", "_propagule"):
        return "minecraft:mangrove_propagule" if base_wood == "mangrove" else f"minecraft:{base_wood}_sapling"

    if suffix in ("_boat", "_raft"):
        return f"minecraft:{base_wood}_boat"

    if suffix in ("_chest_boat", "_chest_raft"):
        return f"minecraft:{base_wood}_chest_boat"

    prefix = f"stripped_{base_wood}" if is_stripped else base_wood
    return f"minecraft:{prefix}{suffix}"


def map_by_structure(block_id: str, target_wood: str) -> str:
    suffix, is_stripped = detect_suffix(block_id)
    return build_target_block(suffix, is_stripped, target_wood) if suffix else block_id


def map_mixed_block(block_id: str, leaves_wood: str | None, wood_type: str | None) -> str:
    suffix, is_stripped = detect_suffix(block_id)
    if not suffix:
        return block_id
    if suffix in ("_leaves", "_sapling", "_propagule"):
        return build_target_block(suffix, False, leaves_wood) if leaves_wood else block_id
    return build_target_block(suffix, is_stripped, wood_type) if wood_type else block_id


def read_bp_parts(input_path: Path):
    data = input_path.read_bytes()
    if len(data) < 16:
        raise ValueError("File too short to be a valid Axiom .bp blueprint")
    magic = struct.unpack_from(">I", data, 0)[0]
    if magic != AXIOM_MAGIC:
        raise ValueError(f"Invalid Axiom magic bytes: {hex(magic)}")
    header_len = struct.unpack_from(">I", data, 4)[0]
    header_bytes = data[8 : 8 + header_len]
    offset = 8 + header_len
    thumb_len = struct.unpack_from(">I", data, offset)[0]
    thumb_bytes = data[offset + 4 : offset + 4 + thumb_len]
    offset += 4 + thumb_len
    block_data_len = struct.unpack_from(">I", data, offset)[0]
    payload = data[offset + 4 : offset + 4 + block_data_len]
    raw_nbt = gzip.decompress(payload) if payload[:2] == b"\x1f\x8b" else payload
    nbt_file = nbtlib.File.parse(io.BytesIO(raw_nbt))
    return header_bytes, thumb_bytes, nbt_file


def iter_palette_entries(nbt_file):
    if "BlockRegion" not in nbt_file:
        return
    for region in nbt_file["BlockRegion"]:
        block_states = region.get("BlockStates") if hasattr(region, "get") else None
        if not block_states or "palette" not in block_states:
            continue
        palette = block_states["palette"]
        for i, entry in enumerate(palette):
            if hasattr(entry, "keys"):
                key = next((k for k in PALETTE_ID_KEYS if k in entry), None)
                if key is not None:
                    yield entry, key, str(entry[key])
            else:
                yield palette, i, str(entry)


def process_bp(input_path: Path, output_path: Path, mapper_fn, header_label: str | None = None) -> int:
    header_bytes, thumb_bytes, nbt_file = read_bp_parts(input_path)
    if header_label:
        header_bytes = update_header_name(header_bytes, header_label)
    swaps_made = 0
    erased = set()
    for region in nbt_file.get("BlockRegion", []):
        states = region.get("BlockStates")
        if not states or "palette" not in states:
            continue
        gone = {n for n, e in enumerate(states["palette"]) if hasattr(e, "keys")
                and any(k in e and mapper_fn(str(e[k])) == "minecraft:air" != str(e[k]) for k in PALETTE_ID_KEYS)}
        if gone:
            for n in gone:
                for key in ("Properties", "properties"):
                    states["palette"][n].pop(key, None)
            base = [int(region[axis]) * 16 for axis in "XYZ"]
            for i, v in enumerate(_unpack_section_indices(states.get("data"), len(states["palette"]))):
                if v in gone:
                    erased.add((base[0] + (i & 15), base[1] + (i >> 8), base[2] + ((i >> 4) & 15)))
    if erased and "BlockEntities" in nbt_file:
        nbt_file["BlockEntities"] = List[Compound]([b for b in nbt_file["BlockEntities"] if not (
            all(a in b for a in "xyz") and tuple(int(b[a]) for a in "xyz") in erased)])
    for container, key_or_idx, old_id in iter_palette_entries(nbt_file):
        new_id = mapper_fn(old_id)
        if new_id and new_id != old_id:
            container[key_or_idx] = nbtlib.String(new_id)
            swaps_made += 1
    out_nbt = io.BytesIO()
    nbt_file.write(out_nbt)
    compressed_nbt = gzip.compress(out_nbt.getvalue())
    output_path.parent.mkdir(parents=True, exist_ok=True)
    with open(output_path, "wb") as f:
        f.write(struct.pack(">I", AXIOM_MAGIC))
        f.write(struct.pack(">I", len(header_bytes)))
        f.write(header_bytes)
        f.write(struct.pack(">I", len(thumb_bytes)))
        f.write(thumb_bytes)
        f.write(struct.pack(">I", len(compressed_nbt)))
        f.write(compressed_nbt)
    return swaps_made


PILLAR_BLOCKS = re.compile(
    r"^minecraft:(\w+_(log|wood|stem|hyphae|froglight)|(stripped_)?bamboo_block|(polished_)?basalt"
    r"|quartz_pillar|purpur_pillar|bone_block|hay_block|deepslate|muddy_mangrove_roots)(?<!mushroom_stem)$"
)


def _parse_bp_palette_entry(entry) -> str:
    if isinstance(entry, str):
        block_id, props = entry, None
    elif isinstance(entry, dict):
        block_id = str(entry.get("id") or entry.get("") or entry.get("Name") or entry.get("name") or "minecraft:air")
        props = entry.get("Properties") or entry.get("properties")
    else:
        block_id, props = str(entry), None
    if block_id in ("minecraft:void_air", "minecraft:structure_void"):
        return "minecraft:air"
    # Axiom can omit default states; WorldPainter needs the axis on logs and pillars
    if not props and PILLAR_BLOCKS.search(block_id):
        props = {"axis": "y"}
    if props and len(props) > 0:
        prop_str = ",".join(f"{k}={props[k]}" for k in sorted(props.keys()))
        return f"{block_id}[{prop_str}]"
    return block_id


def _unpack_section_indices(data_longs, palette_len: int) -> list[int]:
    if palette_len <= 1 or data_longs is None or len(data_longs) == 0:
        return [0] * 4096
    bits = max(4, math.ceil(math.log2(palette_len)))
    mask = (1 << bits) - 1
    per_long = 64 // bits
    indices = [0] * 4096
    idx = 0
    for raw_val in data_longs:
        uval = int(raw_val) & 0xFFFFFFFFFFFFFFFF
        for slot in range(per_long):
            if idx >= 4096:
                break
            indices[idx] = (uval >> (slot * bits)) & mask
            idx += 1
        if idx >= 4096:
            break
    return indices


def _encode_varints(values: list[int]) -> bytearray:
    out = bytearray()
    for val in values:
        v = int(val)
        while True:
            b = v & 0x7F
            v >>= 7
            if v != 0:
                out.append(b | 0x80)
            else:
                out.append(b)
                break
    return out


def convert_bp_to_schem(
    bp_path: Path,
    schem_path: Path,
    schem_version: int = 2,
    header_label: str | None = None,
) -> tuple[int, int, int, int]:
    header_bytes, _, body_nbt = read_bp_parts(bp_path)
    header_nbt = nbtlib.File.parse(io.BytesIO(header_bytes)) if header_bytes else Compound()
    data_version = int(body_nbt.get("DataVersion", 3953))
    sparse_blocks: dict[tuple[int, int, int], str] = {}

    for region in body_nbt.get("BlockRegion", []):
        rx, ry, rz = int(region["X"]) * 16, int(region["Y"]) * 16, int(region["Z"]) * 16
        bs = region.get("BlockStates")
        if not bs:
            continue
        raw_palette = bs.get("palette", [])
        if not raw_palette:
            continue
        parsed_palette = [_parse_bp_palette_entry(p) for p in raw_palette]
        if all(b == "minecraft:air" for b in parsed_palette):
            continue
        indices = _unpack_section_indices(bs.get("data"), len(parsed_palette))
        for i, pal_idx in enumerate(indices):
            state = parsed_palette[pal_idx] if pal_idx < len(parsed_palette) else "minecraft:air"
            if state == "minecraft:air":
                continue
            sparse_blocks[(rx + (i & 0xF), ry + ((i >> 8) & 0xF), rz + ((i >> 4) & 0xF))] = state

    if not sparse_blocks:
        min_x = min_y = min_z = 0
        width = height = length = 1
    else:
        xs, ys, zs = [p[0] for p in sparse_blocks], [p[1] for p in sparse_blocks], [p[2] for p in sparse_blocks]
        min_x, max_x = min(xs), max(xs)
        min_y, max_y = min(ys), max(ys)
        min_z, max_z = min(zs), max(zs)
        width, height, length = max_x - min_x + 1, max_y - min_y + 1, max_z - min_z + 1

    palette: dict[str, int] = {"minecraft:air": 0}
    next_id = 1
    flat_ids = [0] * (width * height * length)
    stride_z, stride_y = width, width * length

    for (ax, ay, az), state in sparse_blocks.items():
        pid = palette.get(state)
        if pid is None:
            pid = next_id
            palette[state] = pid
            next_id += 1
        flat_ids[(ax - min_x) + (az - min_z) * stride_z + (ay - min_y) * stride_y] = pid

    varint_data = _encode_varints(flat_ids)

    schem_block_entities = List[Compound]()
    for be in body_nbt.get("BlockEntities", []):
        be_copy = Compound(be)
        if "x" in be_copy and "y" in be_copy and "z" in be_copy:
            be_copy["Pos"] = IntArray([int(be_copy.pop("x")) - min_x, int(be_copy.pop("y")) - min_y, int(be_copy.pop("z")) - min_z])
        if "id" in be_copy:
            be_copy["Id"] = String(be_copy.pop("id"))
        schem_block_entities.append(be_copy)

    schem_entities = List[Compound]()
    for ent in body_nbt.get("Entities", []):
        ent_copy = Compound(ent)
        if "Pos" in ent_copy and len(ent_copy["Pos"]) == 3:
            ex, ey, ez = ent_copy["Pos"]
            ent_copy["Pos"] = List[Double]([Double(float(ex) - min_x), Double(float(ey) - min_y), Double(float(ez) - min_z)])
        schem_entities.append(ent_copy)

    for ent in schem_entities:
        if "id" in ent:
            ent["Id"] = String(ent.pop("id"))
    if schem_version == 3 and OPTIONS["nest_v3"]:  # v3 keeps everything except Pos and Id under Data
        def nest(items):
            out = List[Compound]()
            for item in items:
                entry = Compound({k: item[k] for k in ("Pos", "Id") if k in item})
                entry["Data"] = Compound({k: v for k, v in item.items() if k not in ("Pos", "Id")})
                out.append(entry)
            return out

        schem_block_entities, schem_entities = nest(schem_block_entities), nest(schem_entities)

    schem_name = str(header_nbt.get("Name", schem_path.stem))
    if header_label:
        schem_name = rename_wood_string(schem_name, header_label)

    palette_compound = Compound({k: Int(v) for k, v in palette.items()})
    metadata = Compound({
        "Name": String(schem_name),
        "Author": String(header_nbt.get("Author", "Axiom")),
        "WEOffsetX": Int(min_x),
        "WEOffsetY": Int(min_y),
        "WEOffsetZ": Int(min_z),
    })

    if schem_version == 3:
        schem_root = Compound({
            "Version": Int(3),
            "DataVersion": Int(data_version),
            "Metadata": metadata,
            "Width": Short(width),
            "Height": Short(height),
            "Length": Short(length),
            "Offset": IntArray([min_x, min_y, min_z]),
            "Blocks": Compound({"Palette": palette_compound, "Data": ByteArray(varint_data), "BlockEntities": schem_block_entities}),
            "Entities": schem_entities,
        })
    else:
        schem_root = Compound({
            "Version": Int(2),
            "DataVersion": Int(data_version),
            "Metadata": metadata,
            "Width": Short(width),
            "Height": Short(height),
            "Length": Short(length),
            "Offset": IntArray([min_x, min_y, min_z]),
            "PaletteMax": Int(len(palette)),
            "Palette": palette_compound,
            "BlockData": ByteArray(varint_data),
            "BlockEntities": schem_block_entities,
            "Entities": schem_entities,
        })

    schem_path.parent.mkdir(parents=True, exist_ok=True)
    buf = io.BytesIO()
    if schem_version == 3:
        # v3: unnamed root holding a "Schematic" compound
        nbtlib.File({"Schematic": schem_root}).write(buf)
    else:
        # v2: the root compound itself is named "Schematic" (WorldPainter needs this)
        buf.write(b"\x0a\x00\x09Schematic")
        schem_root.write(buf)
    schem_path.write_bytes(gzip.compress(buf.getvalue()))
    return width, height, length, len(palette)


# ==============================================================================
# SCHEM -> BP
# ==============================================================================


def _placeholder_thumbnail() -> bytes:
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))
    rows = (b"\0" + bytes((46, 229, 138)) * 64) * 64
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 64, 64, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def convert_schem_to_bp(input_path: Path, output_path: Path) -> tuple[int, int]:
    """Write an Axiom blueprint from a Sponge .schem (v2 or v3). Entities are not copied."""
    from nbtlib.tag import Byte, Compound, Float, Int, List, Long, LongArray, String
    data = input_path.read_bytes()
    root = nbtlib.File.parse(io.BytesIO(gzip.decompress(data) if data[:2] == b"\x1f\x8b" else data))
    schem = root.get("Schematic", root)
    blocks = schem.get("Blocks", schem)
    values = blocks.get("Data", blocks.get("BlockData"))
    if "Palette" not in blocks or values is None:
        raise ValueError("Not a Sponge .schem (old .schematic files are not supported)")
    names = {int(i): str(name) for name, i in blocks["Palette"].items()}
    width, height, length = (int(schem[k]) & 0xFFFF for k in ("Width", "Height", "Length"))

    indices, value, shift = [], 0, 0
    for byte in bytes(int(b) & 0xFF for b in values):
        value |= (byte & 0x7F) << shift
        shift += 7
        if byte < 128:
            indices.append(value)
            value = shift = 0
    if len(indices) != width * height * length:
        raise ValueError("Block data does not match the schematic size")

    empty = "minecraft:structure_void"
    sections, count = {}, 0
    for n, index in enumerate(indices):
        state = names[index]
        if state.split("[")[0] in ("minecraft:air", "minecraft:cave_air", "minecraft:void_air", empty):
            continue
        y, rest = divmod(n, width * length)
        z, x = divmod(rest, width)
        key = (x >> 4, y >> 4, z >> 4)
        cells = sections.setdefault(key, [empty] * 4096)
        cells[(y & 15) << 8 | (z & 15) << 4 | (x & 15)] = state
        count += 1

    def entry(state):
        name, _, props = state.partition("[")
        tag = Compound({"Name": String(name)})
        if props:
            tag["Properties"] = Compound({k: String(v) for k, v in
                                          (pair.split("=", 1) for pair in props.rstrip("]").split(","))})
        return tag

    regions = []
    for (sx, sy, sz), cells in sorted(sections.items()):
        palette = list(dict.fromkeys(cells))
        lookup = {state: i for i, state in enumerate(palette)}
        bits = max(4, (len(palette) - 1).bit_length())
        per_long = 64 // bits
        longs = []
        for start in range(0, 4096, per_long):
            packed = 0
            for i, state in enumerate(cells[start:start + per_long]):
                packed |= lookup[state] << (i * bits)
            longs.append(packed - (1 << 64) if packed >= 1 << 63 else packed)
        regions.append(Compound({"X": Int(sx), "Y": Int(sy), "Z": Int(sz), "BlockStates": Compound({
            "palette": List[Compound]([entry(state) for state in palette]), "data": LongArray(longs)})}))

    entities = []
    for old in blocks.get("BlockEntities", []):
        tag = Compound(old.get("Data", {}))
        tag.update({k: v for k, v in old.items() if k not in ("Pos", "Id", "Data")})
        x, y, z = (int(v) for v in old["Pos"])
        tag.update({"x": Int(x), "y": Int(y), "z": Int(z), "id": String(old["Id"])})
        entities.append(tag)

    def pack(tag):
        buf = io.BytesIO()
        nbtlib.File(tag).write(buf)
        return buf.getvalue()

    header = pack({"Version": Long(1), "Name": String(input_path.stem), "Author": String("Krabaratos Asset Tool"),
                   "Tags": List[String]([]), "ThumbnailYaw": Float(135), "ThumbnailPitch": Float(30),
                   "LockedThumbnail": Byte(0), "BlockCount": Int(count), "ContainsAir": Byte(0)})
    body = pack({"DataVersion": Int(schem["DataVersion"]), "BlockRegion": List[Compound](regions),
                 "BlockEntities": List[Compound](entities), "Entities": List[Compound]([])})
    parts = (header, _placeholder_thumbnail(), gzip.compress(body))
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_bytes(struct.pack(">I", AXIOM_MAGIC) + b"".join(struct.pack(">I", len(p)) + p for p in parts))
    return count, len(regions)


def scan_all_blocks(bp_files: list[Path]) -> list[str]:
    all_ids = set()
    for bp_path in bp_files:
        try:
            _, _, nbt_file = read_bp_parts(bp_path)
            for _, _, block_id in iter_palette_entries(nbt_file):
                if block_id not in ("minecraft:void_air", "minecraft:air"):
                    all_ids.add(block_id)
        except Exception:
            pass
    return sorted(all_ids)


def scan_wood_blocks(bp_files: list[Path]) -> tuple[list[str], list[str]]:
    found_suffixes, found_exact_ids = set(), set()
    for bp_path in bp_files:
        try:
            _, _, nbt_file = read_bp_parts(bp_path)
            for _, _, block_id in iter_palette_entries(nbt_file):
                suffix, _ = detect_suffix(block_id)
                if suffix:
                    found_suffixes.add(suffix)
                    found_exact_ids.add(block_id)
        except Exception:
            pass
    ordered_suffixes = [s for s in STRUCTURAL_HIERARCHY if s in found_suffixes]
    rank_map = {s: idx for idx, s in enumerate(STRUCTURAL_HIERARCHY)}
    ordered_exact = sorted(
        found_exact_ids,
        key=lambda b: (rank_map.get(detect_suffix(b)[0], 999), 1 if detect_suffix(b)[1] else 0, b),
    )
    return ordered_suffixes, ordered_exact


# ==============================================================================
# THEME (Blender-style dark UI)
# ==============================================================================

BG, PANEL, FIELD, BUTTON = "#070c0d", "#0f1719", "#090f11", "#1a2628"
HOVER, LINE, TEXT, DIM = "#25383a", "#203537", "#eef6f4", "#93a9a6"
ACCENT, ACCENT_HOVER = "#2ee58a", "#63f2ab"
THEMES = {  # BG, PANEL, FIELD, BUTTON, HOVER, LINE, TEXT, DIM, ACCENT, ACCENT_HOVER, SELECT, SELECT_HOVER
    "Emerald": "070c0d 0f1719 090f11 1a2628 25383a 203537 eef6f4 93a9a6 2ee58a 63f2ab 12452f 185a3d",
    "Ember": "0b0b0b 171717 050505 2a2a2a 3a3a3a 353535 f2f2f2 9a9a9a ff8a1f ffa64d 4a2a0c 5e3610",
    "Amethyst": "100d1c 1b1730 0c0a16 2b2550 3b3370 40386b efecff a9a1cc a98bff c0a9ff 33275f 43357a",
    "Slate gold": "252833 323644 1f212a 434859 545a6f 4b5064 f4f4f8 b0b4c6 f5b942 ffcc66 5a4a22 6e5b2b",
}
THEME_FILE = Path.home() / ".krabaratos_theme.json"
SELECT, SELECT_HOVER = "#12452f", "#185a3d"


def use_theme(name: str) -> None:
    global BG, PANEL, FIELD, BUTTON, HOVER, LINE, TEXT, DIM, ACCENT, ACCENT_HOVER, SELECT, SELECT_HOVER
    colors = ["#" + c for c in THEMES.get(name, THEMES["Emerald"]).split()]
    BG, PANEL, FIELD, BUTTON, HOVER, LINE, TEXT, DIM, ACCENT, ACCENT_HOVER, SELECT, SELECT_HOVER = colors


FONT = ("Roboto", 15)  # default; change it in Edit > Change font
FONT_FILE = Path.home() / ".krabaratos_font.json"


def apply_theme(root: tk.Tk) -> None:
    root.configure(bg=BG)
    st = ttk.Style(root)
    st.theme_use("clam")
    st.configure(".", background=PANEL, foreground=TEXT, fieldbackground=FIELD, font=FONT,
                 bordercolor=LINE, lightcolor=PANEL, darkcolor=PANEL, troughcolor=FIELD,
                 focuscolor=ACCENT, insertcolor=TEXT, selectbackground=ACCENT, selectforeground="#111111")
    st.configure("Top.TFrame", background=BG)
    st.configure("Dim.TLabel", background=BG, foreground=DIM)
    st.configure("TLabelframe", bordercolor=LINE, relief="solid")
    st.configure("TLabelframe.Label", font=(FONT[0], FONT[1], "bold"))
    for name, bg, hover in (("TButton", BUTTON, HOVER), ("Accent.TButton", ACCENT, ACCENT_HOVER)):
        st.configure(name, foreground="#111111" if bg == ACCENT else TEXT, background=bg, bordercolor=bg, lightcolor=bg, darkcolor=bg, padding=(12, 7))
        st.map(name, background=[("pressed", ACCENT), ("active", hover)],
               lightcolor=[("active", hover)], darkcolor=[("active", hover)])
    for name in ("TCheckbutton", "TRadiobutton"):
        st.configure(name, indicatorbackground=BUTTON, indicatorforeground="#111111")
        st.map(name, background=[("active", PANEL)],
               indicatorbackground=[("selected", ACCENT), ("active", HOVER)])
    st.configure("TEntry", padding=4)
    st.map("TEntry", bordercolor=[("focus", ACCENT)])
    st.configure("TCombobox", background=BUTTON, arrowcolor=TEXT, padding=3)
    st.map("TCombobox", fieldbackground=[("readonly", BUTTON)], foreground=[("readonly", TEXT)],
           selectbackground=[("readonly", BUTTON)])
    st.configure("TNotebook", background=BG, borderwidth=0, tabmargins=(0, 2, 0, 0))
    st.configure("TNotebook.Tab", background=BG, foreground=DIM, padding=(16, 7),
                 bordercolor=BG, lightcolor=BG, darkcolor=BG)
    st.map("TNotebook.Tab", background=[("selected", ACCENT), ("active", LINE)],
           foreground=[("selected", "#111111"), ("active", TEXT)],
           lightcolor=[("selected", ACCENT)])
    st.configure("Vertical.TScrollbar", background=BUTTON, arrowcolor=DIM, bordercolor=FIELD,
                 lightcolor=BUTTON, darkcolor=BUTTON)
    st.map("Vertical.TScrollbar", background=[("active", HOVER)])
    st.configure("Horizontal.TProgressbar", background=ACCENT, lightcolor=ACCENT, darkcolor=ACCENT)
    root.art = []

    def pill(fill, edge):
        image = tk.PhotoImage(master=root, width=24, height=24)
        for y in range(24):
            for x in range(24):
                d = (max(8 - x, x - 15, 0) ** 2 + max(8 - y, y - 15, 0) ** 2) ** 0.5
                if d <= 8.4:
                    image.put(edge if d > 6.8 or x in (0, 23) or y in (0, 23) else fill, (x, y))
        root.art.append(image)
        return image

    for style, fill, edge, hover, text in (("TButton", BUTTON, LINE, HOVER, TEXT), ("Accent.TButton", ACCENT, ACCENT_HOVER, ACCENT_HOVER, "#111111"),
                                           ("Picked.TButton", SELECT, ACCENT, SELECT_HOVER, TEXT), ("Side.TButton", PANEL, LINE, HOVER, TEXT),
                                           ("On.Side.TButton", SELECT, ACCENT, SELECT_HOVER, TEXT)):
        element = style + ".pill"
        st.element_create(element, "image", pill(fill, edge), ("active", pill(hover, ACCENT)), border=10, sticky="nsew")
        st.layout(style, [(element, {"sticky": "nsew", "children": [("Button.padding", {"sticky": "nsew", "children": [("Button.label", {"sticky": "nsew"})]})]})])
        st.configure(style, foreground=text, background=PANEL, padding=(10, 5), anchor="center")
        st.map(style, foreground=[], background=[])
    st.configure("Side.TButton", anchor="w", padding=(12, 9), background=BG)
    st.configure("On.Side.TButton", anchor="w", padding=(12, 9), background=BG)
    st.layout("TNotebook.Tab", [])
    st.configure("Brand.TLabel", background=BG, foreground=ACCENT, font=(FONT[0], FONT[1] + 4, "bold"))
    st.configure("Chip.TRadiobutton", padding=(6, 3))
    st.configure("Treeview", background=FIELD, fieldbackground=FIELD, foreground=TEXT, rowheight=26)
    st.configure("Blocks.Treeview", rowheight=FONT[1] * 2 + 4)
    st.map("Treeview", background=[("selected", ACCENT)], foreground=[("selected", "#111111")])
    for opt, val in (("background", FIELD), ("foreground", TEXT),
                     ("selectBackground", ACCENT), ("selectForeground", "#111111")):
        root.option_add(f"*TCombobox*Listbox.{opt}", val)
    if sys.platform == "win32":  # dark title bar on Windows 10/11
        try:
            import ctypes
            root.update_idletasks()
            hwnd = ctypes.windll.user32.GetParent(root.winfo_id())
            on = ctypes.c_int(1)
            ctypes.windll.dwmapi.DwmSetWindowAttribute(hwnd, 20, ctypes.byref(on), ctypes.sizeof(on))
        except Exception:
            pass


def make_text(parent, **kw) -> tk.Text:
    box = ttk.Frame(parent)
    text = tk.Text(box, font=FONT, bg=FIELD, fg=TEXT, insertbackground=TEXT,
                   selectbackground=ACCENT, relief="flat", borderwidth=0, padx=8, pady=6, **kw)
    bar = ttk.Scrollbar(box, orient="vertical", command=text.yview)
    text.configure(yscrollcommand=bar.set)
    bar.pack(side="right", fill="y")
    text.pack(side="left", fill="both", expand=True)
    text.box = box
    return text


# ==============================================================================
# VISUAL BLOCK PICKER (textures from a resource pack or Minecraft client .jar)
# ==============================================================================

PACK_FILE = Path("./texture_pack.txt")
BUNDLED_PACK = Path(__file__).with_name("textures.zip")  # baked in at build time
SWATCHES = dict(zip(ALL_WOODS, ("#b8945f", "#735532", "#d7c185", "#b1805c", "#ad5d32", "#4f3218",
                                "#773934", "#e2b2ac", "#e4d9d8", "#c9a86a", "#c2ad50", "#7e3a56", "#2b6963")))
LEAF_TINTS = {"oak": "#59ae30", "jungle": "#59ae30", "acacia": "#59ae30", "dark_oak": "#59ae30",
              "spruce": "#619961", "birch": "#80a755", "mangrove": "#92c648"}


SHAPES = {  # which pixels of a 32x32 tile to keep, so shapes can be told apart
    "_slab": lambda x, y: y >= 16,
    "_stairs": lambda x, y: y >= 16 or x >= 16,
    "_fence": lambda x, y: 2 <= x < 10 or 22 <= x < 30 or 6 <= y < 12 or 18 <= y < 24,
    "_fence_gate": lambda x, y: x < 5 or x >= 27 or 13 <= x < 19 or 8 <= y < 14 or 20 <= y < 26,
    "_wall": lambda x, y: 8 <= x < 24 or y >= 12,
    "_pressure_plate": lambda x, y: y >= 26 and 2 <= x < 30,
    "_button": lambda x, y: 10 <= x < 22 and 12 <= y < 20,
}


def shaped(image: tk.PhotoImage, suffix: str) -> tk.PhotoImage:
    keep = SHAPES.get(suffix)
    if not keep:
        return image
    out = image.copy()
    w, h = out.width(), out.height()
    for y in range(h):
        for x in range(w):
            if not keep(x * 32 // w, y * 32 // h):
                out.tk.call(out.name, "transparency", "set", x, y, True)
    return out


class Textures:
    pack, cache, pickers = None, {}, []

    @classmethod
    def load(cls, path: str) -> int:
        pack = zipfile.ZipFile(path)
        count = sum(n.startswith("assets/minecraft/textures/block/") for n in pack.namelist())
        if count:
            cls.pack = pack
            cls.cache.clear()
        return count

    @classmethod
    def get(cls, choice: str, suffix: str = "_planks", stripped: bool = False) -> tk.PhotoImage:
        if choice in POPLAR_LEAF_VARIANTS and suffix == "_planks":
            suffix = "_leaves"  # the three poplar choices differ only by leaf color
        key = (choice, suffix, stripped)
        if key not in cls.cache:
            cls.cache[key] = shaped(cls._make(*key), suffix)
        return cls.cache[key]

    @classmethod
    def image(cls, texture: str) -> tk.PhotoImage:
        if ("raw", texture) not in cls.cache:
            cls.cache["raw", texture] = cls._make(texture, "_raw", False)
        return cls.cache["raw", texture]

    @staticmethod
    def _names(choice: str, suffix: str, stripped: bool) -> list:
        """Texture candidates for one block, best first."""
        leaf = suffix == "_leaves"
        wood = "poplar" if choice in POPLAR_LEAF_VARIANTS and not leaf else choice
        nether, bamboo = wood in NETHER_STEM_WOODS, wood == "bamboo"
        pre = "stripped_" if stripped else ""
        planks = f"block/{wood}_planks"
        if leaf:
            special = {"crimson": "nether_wart_block", "warped": "warped_wart_block", "bamboo": "bamboo_stalk"}
            return [f"block/{special.get(wood, wood + '_leaves')}"]
        if suffix in ("_log", "_wood"):
            if bamboo:
                return ["block/bamboo_mosaic" if suffix == "_wood" else f"block/{pre}bamboo_block"]
            return [f"block/{pre}{wood}_{'stem' if nether else 'log'}"]
        if suffix in ("_sapling", "_propagule"):
            if nether:
                return [f"block/{wood}_fungus"]
            if bamboo:
                return ["block/bamboo_stage0"]
            tree = "mangrove_propagule" if wood == "mangrove" else f"{wood}_sapling"
            return [f"item/{tree}", f"block/{tree}"]
        if suffix == "_door":
            return [f"item/{wood}_door", f"block/{wood}_door_bottom", planks]
        if suffix in ("_trapdoor", "_shelf"):
            return [f"block/{wood}{suffix}", planks]
        if "sign" in suffix:
            kind = "hanging_sign" if "hanging" in suffix else "sign"
            return [f"item/{wood}_{kind}", planks]
        if suffix in ("_boat", "_raft", "_chest_boat", "_chest_raft"):
            kind = suffix[1:].replace("boat", "raft") if bamboo else suffix[1:].replace("raft", "boat")
            return [f"item/{wood}_{kind}", planks]
        return [planks]  # planks, stairs, slabs, fences, gates, buttons, pressure plates

    @classmethod
    def _make(cls, choice: str, suffix: str, stripped: bool) -> tk.PhotoImage:
        leaf = suffix == "_leaves"
        for name in ([choice] if suffix == "_raw" else cls._names(choice, suffix, stripped)):
            try:
                data = cls.pack.read(f"assets/minecraft/textures/{name}.png")
                break
            except (AttributeError, KeyError):
                data = None
        try:
            src = tk.PhotoImage(data=base64.b64encode(data))
            size = min(src.width(), src.height())
            img = tk.PhotoImage(width=size, height=size)
            tint = LEAF_TINTS.get(choice) if leaf else None
            for y in range(size):  # first frame only for animated textures
                for x in range(size):
                    if src.tk.getboolean(src.tk.call(src.name, "transparency", "get", x, y)):
                        continue
                    px = src.get(x, y)
                    r, g, b = map(int, px.split() if isinstance(px, str) else px[:3])
                    if tint and r == g == b:
                        r, g, b = (r * int(tint[i:i + 2], 16) // 255 for i in (1, 3, 5))
                    img.put(f"#{r:02x}{g:02x}{b:02x}", (x, y))
            return img.zoom(32 // size) if size <= 32 else img.subsample(size // 32)
        except (TypeError, tk.TclError):  # texture missing or unreadable
            img = tk.PhotoImage(width=32, height=32)
            color = LEAF_TINTS.get(choice, "#4e8f3a") if leaf else SWATCHES.get(choice, BUTTON)
            img.put(color, to=(0, 0, 32, 32))
            return img


class WoodPicker(ttk.Button):
    """Drop-in replacement for a wood Combobox: opens a grid of block tiles."""

    def __init__(self, parent, textvariable, values, width=18, state=None, suffix=None, stripped=False):
        super().__init__(parent, width=width, compound="left", command=self.open)
        self.var, self.values = textvariable, list(values)
        self.leaf = "azalea" in self.values or all(v in POPLAR_LEAF_VARIANTS for v in self.values)
        self.suffix = suffix or ("_leaves" if self.leaf else "_planks")
        self.stripped = stripped
        Textures.pickers.append(self)
        self.refresh()

    def refresh(self):
        value = self.var.get()
        image = "" if value.startswith("(") else Textures.get(value, self.suffix, self.stripped)
        self.configure(image=image, text="  " + value.replace("_", " "))

    def open(self):
        top = tk.Toplevel(self, bg=PANEL)
        top.title("Choose a block")
        top.transient(self.winfo_toplevel())
        top.resizable(False, False)
        top.geometry(f"+{self.winfo_rootx()}+{self.winfo_rooty() + self.winfo_height()}")
        top.bind("<Escape>", lambda e: top.destroy())

        def choose(value):
            self.var.set(value)
            self.refresh()
            top.destroy()

        for i, value in enumerate(self.values):
            image = "" if value.startswith("(") else Textures.get(value, self.suffix, self.stripped)
            ttk.Button(top, text=value.replace("_", " "), image=image, compound="top", width=14,
                       style="Accent.TButton" if value == self.var.get() else "TButton",
                       command=lambda v=value: choose(v)).grid(row=i // 5, column=i % 5, padx=3, pady=3, sticky="nsew")
        top.after(100, lambda: top.winfo_exists() and top.grab_set())


# ==============================================================================
# DARK FILE BROWSER & SAVED FOLDERS
# ==============================================================================

SETTINGS_FILE = Path.home() / ".axiom_toolkit.json"
FOLDER_VARS = ("in_bp_var", "out_schem_var", "in_wood_var", "out_wood_var", "in_schem_var", "out_bp_var")


def browse(root: tk.Misc, start: str, title: str, suffixes: tuple = ()) -> str:
    """Pick a folder, or a file when suffixes are given. Returns '' if cancelled."""
    top = tk.Toplevel(root, bg=PANEL)
    top.title(title)
    top.geometry("680x440")
    top.transient(root.winfo_toplevel())
    current = Path(start).expanduser().resolve()
    while not current.is_dir() and current != current.parent:
        current = current.parent
    path_var, hidden, result = tk.StringVar(), tk.BooleanVar(value=False), [""]

    def show(folder=None):
        nonlocal current
        folder = Path(folder or current).expanduser()
        try:
            entries = sorted(folder.iterdir(), key=lambda e: (not e.is_dir(), e.name.lower()))
        except OSError:
            path_var.set(str(current))
            top.bell()
            return
        current = folder.resolve()
        path_var.set(str(current))
        tree.delete(*tree.get_children())
        for e in entries:
            if e.name.startswith(".") and not hidden.get():
                continue
            is_dir = e.is_dir()
            if is_dir or e.suffix.lower() in suffixes:
                tree.insert("", "end", iid=str(e), text=("\U0001F4C1  " if is_dir else "\U0001F4C4  ") + e.name)

    def accept(path):
        result[0] = str(path)
        top.destroy()

    def select():
        picked = Path(tree.selection()[0]) if tree.selection() else current
        if not suffixes:
            accept(picked if picked.is_dir() else current)
        elif picked.is_file():
            accept(picked)
        elif picked != current:
            show(picked)

    bar = ttk.Frame(top, padding=8)
    bar.pack(fill="x")
    ttk.Button(bar, text="Up", command=lambda: show(current.parent)).pack(side="left")
    entry = ttk.Entry(bar, textvariable=path_var)
    entry.pack(side="left", fill="x", expand=True, padx=(8, 0))
    entry.bind("<Return>", lambda ev: show(path_var.get()))

    foot = ttk.Frame(top, padding=8)
    foot.pack(side="bottom", fill="x")
    ttk.Checkbutton(foot, text="Show hidden", variable=hidden, command=show).pack(side="left")
    ttk.Button(foot, text="Select", style="Accent.TButton", command=select).pack(side="right")
    ttk.Button(foot, text="Cancel", command=top.destroy).pack(side="right", padx=8)

    side = ttk.Frame(top, padding=(8, 0))
    side.pack(side="left", fill="y")
    home = Path.home()
    for name, folder in [("Home", home)] + [(n, home / n) for n in ("Desktop", "Documents", "Downloads")]:
        if folder.is_dir():
            ttk.Button(side, text=name, command=lambda f=folder: show(f)).pack(fill="x", pady=2)

    box = ttk.Frame(top)
    box.pack(fill="both", expand=True, padx=(0, 8))
    tree = ttk.Treeview(box, show="tree", selectmode="browse")
    scroll = ttk.Scrollbar(box, orient="vertical", command=tree.yview)
    tree.configure(yscrollcommand=scroll.set)
    scroll.pack(side="right", fill="y")
    tree.pack(side="left", fill="both", expand=True)

    def open_item(event):
        item = tree.identify_row(event.y)
        if item:
            show(item) if Path(item).is_dir() else accept(item)

    tree.bind("<Double-1>", open_item)
    show()
    top.after(100, lambda: top.winfo_exists() and top.grab_set())
    root.wait_window(top)
    return result[0]


# ==============================================================================
# FULL BLOCK LIST (read from the client .jar), grouped with wood first
# ==============================================================================

NON_BUILDING = re.compile(
    r"^((cave_|void_)?air|water|lava|(soul_)?fire|.*_portal|end_gateway|piston_head|moving_piston|wheat|carrots|potatoes"
    r"|beetroots|(attached_)?(melon|pumpkin)_stem|.*_crop|cocoa|nether_wart|redstone_wire|repeater|comparator|.*torch|lever"
    r"|tripwire.*|.*rail|.*_head|.*_skull|bubble_column|light|barrier|structure_(void|block)|jigsaw|.*command_block"
    r"|potted_.*|.*_banner|.*_bed|.*candle_cake|frosted_ice)$")
WOOD_GROUPS = {"_log": "Logs", "_wood": "Wood", "_planks": "Planks", "_stairs": "Stairs", "_slab": "Slabs",
               "_fence": "Fences", "_fence_gate": "Fence gates", "_door": "Doors", "_trapdoor": "Trapdoors",
               "_leaves": "Leaves", "_sapling": "Saplings", "_propagule": "Saplings"}
OTHER_GROUPS = (("Copper", "copper"), ("Ores and minerals", r"_ore$|^raw_|diamond|emerald|iron|gold|lapis|netherite"),
                ("Wool and carpet", "wool|carpet"), ("Concrete", "concrete"), ("Terracotta", "terracotta"),
                ("Glass", "glass"), ("Deepslate", "deepslate"), ("Sandstone", "sandstone"), ("Bricks", "brick"),
                ("Stone", "stone|granite|diorite|andesite|tuff|basalt|calcite|quartz|prismarine|purpur|obsidian"),
                ("Earth and plants", "dirt|grass|sand|gravel|mud|moss|clay|snow|ice|flower|vine|coral|mushroom|fern"))


def block_group(block_id: str) -> str:
    suffix, _ = detect_suffix(block_id)
    if suffix:
        return WOOD_GROUPS.get(suffix, "Signs, shelves and other wood")
    name = block_id.split(":", 1)[-1]
    return next((group for group, pattern in OTHER_GROUPS if re.search(pattern, name)), "Everything else")


def texture_blocks() -> dict:
    """Block ids worked out from texture file names, each with the picture to use."""
    start, found = "assets/minecraft/textures/block/", {}
    for path in (Textures.pack.namelist() if Textures.pack else []):
        if path.startswith(start) and path.endswith(".png"):
            texture = path[len(start):-4]
            if "/" in texture or texture.startswith("destroy_stage") or texture.endswith("_overlay"):
                continue
            name = re.sub(r"(_(side|top|bottom|front|back|end|lower|upper|inner|outer|on|off|open|stage\d+|\d+))+$", "", texture)
            if name not in found or texture in (name, name + "_side"):
                found[name] = "block/" + texture
    return {"minecraft:" + k: v for k, v in found.items()}


def all_block_ids() -> list:
    ids = set()
    if Textures.pack:
        for path in Textures.pack.namelist():
            if path.startswith("assets/minecraft/blockstates/") and path.endswith(".json"):
                ids.add("minecraft:" + path.rsplit("/", 1)[1][:-5])
    if not ids:
        ids = {build_target_block(sfx, False, w) for w in ALL_WOODS for sfx in WOOD_GROUPS}
        ids |= set(texture_blocks()) | set(stone_blocks())
    return sorted(i for i in ids if not NON_BUILDING.match(i.split(":", 1)[-1]))


def block_icon(block_id: str) -> tk.PhotoImage:
    key = ("icon", block_id)
    if key not in Textures.cache:
        name = block_id.split(":", 1)[-1]
        textures = {}
        try:  # blockstate -> model -> texture name
            read = lambda path: json.loads(Textures.pack.read(f"assets/minecraft/{path}.json"))
            state = read(f"blockstates/{name}")
            entry = next(iter(state["variants"].values())) if "variants" in state else state["multipart"][0]["apply"]
            model = (entry[0] if isinstance(entry, list) else entry)["model"]
            while model and not model.startswith(("builtin", "minecraft:builtin")):
                data = read("models/" + model.split(":")[-1])
                textures = {**data.get("textures", {}), **textures}
                model = data.get("parent")
        except (AttributeError, KeyError, ValueError, IndexError):
            pass
        values = [textures.get(k) for k in ("side", "all", "texture", "front", "top", "end", "cross", "wool", "particle")]
        values += list(textures.values())
        texture = next((v for v in values if isinstance(v, str) and not v.startswith("#")), f"block/{name}")
        suffix, stripped = detect_suffix(block_id)
        found = WOOD_NAME_REGEX.search(name)
        if suffix and found:
            image = Textures.get(found.group(1).lower(), suffix, stripped)
        else:
            shape = next((k for k in SHAPES if name.endswith(k)), "")
            if block_id in STONE_SHAPE_OF:
                texture = stone_blocks().get(block_id, texture)
            elif not textures:
                texture = texture_blocks().get(block_id, texture)
            image = shaped(Textures.image(texture.split(":")[-1]), shape)
        Textures.cache[key] = image.subsample(2)
    return Textures.cache[key]


class PreviewStrip(ttk.Frame):
    """Captioned icons showing what a wood choice will turn each shape into."""

    def __init__(self, parent, var, suffixes):
        super().__init__(parent)
        self.var, self.labels = var, {}
        for i, suffix in enumerate(suffixes):
            caption = suffix.strip("_").replace("fence_gate", "gate").replace("pressure_plate", "plate")
            label = ttk.Label(self, text=caption, compound="top", anchor="center", width=9)
            label.grid(row=0, column=i)
            self.labels[suffix] = label
        var.trace_add("write", lambda *_: self.winfo_exists() and self.refresh())
        Textures.pickers.append(self)
        self.refresh()

    def refresh(self):
        value = self.var.get()
        wood = "oak" if value.startswith("(") else value  # oak stands in for "keep original"
        for suffix, label in self.labels.items():
            label.configure(image=Textures.get(wood, suffix))


def _stone_table():
    # S stairs, L slab, W wall, B button and pressure plate
    rows = """stone:SLB cobblestone:SLW mossy_cobblestone:SLW smooth_stone:L stone_bricks:SLW mossy_stone_bricks:SLW cracked_stone_bricks chiseled_stone_bricks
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
    sulfur:SLW polished_sulfur:SLW sulfur_bricks:SLW chiseled_sulfur cinnabar:SLW polished_cinnabar:SLW cinnabar_bricks:SLW chiseled_cinnabar"""
    table = {}
    for row in rows.split():
        name, _, flags = row.partition(":")
        prefix = name.replace("bricks", "brick").replace("tiles", "tile")
        prefix = {"quartz_block": "quartz", "purpur_block": "purpur"}.get(name, prefix)
        shapes = {"": name}
        for flag, suffixes in (("S", ["_stairs"]), ("L", ["_slab"]), ("W", ["_wall"]), ("B", ["_button", "_pressure_plate"])):
            if flag in flags:
                shapes.update({x: prefix + x for x in suffixes})
        table[name] = shapes
    return table


STONE_TABLE = _stone_table()
STONE_MATERIALS = tuple(STONE_TABLE)
STONE_SHAPE_OF = {"minecraft:" + block: shape for shapes in STONE_TABLE.values() for shape, block in shapes.items()}


def stone_blocks() -> dict:
    """Stone blocks found in the loaded textures, mapped to the texture that pictures each one."""
    names = set(Textures.pack.namelist()) if Textures.pack else set()
    states = {n.rsplit("/", 1)[1][:-5] for n in names if n.startswith("assets/minecraft/blockstates/")}
    special = {"smooth_sandstone": "sandstone_top", "smooth_red_sandstone": "red_sandstone_top",
               "smooth_quartz": "quartz_block_bottom"}
    found = {}
    for family, shapes in STONE_TABLE.items():
        guesses = (special.get(family, family), family, family + "_side", family + "_top")
        texture = next((g for g in guesses if f"assets/minecraft/textures/block/{g}.png" in names), None)
        if texture:
            for block in shapes.values():
                if not states or block in states:  # block states, when present, confirm the shape exists
                    found["minecraft:" + block] = "block/" + texture
    return found


def write_viewer(bp_path: Path) -> Path:
    """Write a self-contained page (except the two libraries) that draws one blueprint with deepslate."""
    pack = Textures.pack
    names = pack.namelist() if pack else []
    if not any(n.startswith("assets/minecraft/blockstates/") for n in names):
        raise ValueError("These textures have no block models. Use 'Load textures...' and choose a Minecraft client .jar.")
    size, blocks = read_blocks(bp_path)

    def group(folder, ext):
        start = f"assets/minecraft/{folder}/"
        return {"minecraft:" + n[len(start):-len(ext)]: pack.read(n) for n in names if n.startswith(start) and n.endswith(ext)}

    used = {b[1] for b in blocks}
    data = {"size": size, "blocks": blocks,
            "states": {k: json.loads(v) for k, v in group("blockstates", ".json").items() if k in used},
            "models": {k: json.loads(v) for k, v in group("models", ".json").items()},
            "textures": {k: base64.b64encode(v).decode() for k, v in group("textures", ".png").items()
                         if k.startswith(("minecraft:block/", "minecraft:entity/"))}}
    out = Path(tempfile.gettempdir()) / "krabaratos_viewer.html"
    out.write_text(VIEWER_HTML.replace("__DATA__", json.dumps(data).replace("</", "<\\/")), encoding="utf-8")
    return out


VIEWER_HTML = """<!doctype html><meta charset="utf-8"><title>Krabaratos Asset Viewer</title>
<style>body{margin:0;background:#070c0d;color:#eef6f4;font:14px sans-serif;overflow:hidden}canvas{width:100vw;height:100vh}
p{position:fixed;margin:12px}</style><p id="msg">Drag to rotate, scroll to zoom.</p><canvas></canvas>
<script src="https://cdnjs.cloudflare.com/ajax/libs/gl-matrix/3.4.3/gl-matrix-min.js"></script>
<script src="https://unpkg.com/deepslate@0.27.2"></script>
<script>
const D = __DATA__;
(async () => {
  const {Structure, StructureRenderer, BlockDefinition, BlockModel, TextureAtlas} = deepslate, {mat4} = glMatrix;
  const load = (type, id, json) => type.fromJson.length > 1 ? type.fromJson(id, json) : type.fromJson(json);
  const defs = {}, models = {}, blobs = {};
  for (const [id, j] of Object.entries(D.states)) defs[id] = load(BlockDefinition, id, j);
  for (const [id, j] of Object.entries(D.models)) models[id] = load(BlockModel, id, j);
  const getBlockModel = id => models[id.toString()];
  Object.values(models).forEach(m => m.flatten({getBlockModel}));
  for (const [id, b] of Object.entries(D.textures)) blobs[id] = await (await fetch("data:image/png;base64," + b)).blob();
  const atlas = await TextureAtlas.fromBlobs(blobs);
  const structure = new Structure(D.size);
  for (const [pos, name, props] of D.blocks) structure.addBlock(pos, name, props);
  const canvas = document.querySelector("canvas");
  canvas.width = innerWidth; canvas.height = innerHeight;
  const renderer = new StructureRenderer(canvas.getContext("webgl"), structure, {
    getBlockDefinition: id => defs[id.toString()], getBlockModel,
    getTextureUV: id => atlas.getTextureUV(id), getTextureAtlas: () => atlas.getTextureAtlas(),
    getBlockFlags: () => ({opaque: false}), getBlockProperties: () => null, getDefaultBlockProperties: () => null});
  let yaw = 0.8, pitch = 0.5, dist = Math.max(...D.size) * 1.8 + 4;
  const draw = () => {
    const view = mat4.create();
    mat4.translate(view, view, [0, 0, -dist]);
    mat4.rotateX(view, view, pitch); mat4.rotateY(view, view, yaw);
    mat4.translate(view, view, D.size.map(v => -v / 2));
    renderer.drawStructure(view);
  };
  canvas.onmousemove = e => { if (e.buttons) { yaw += e.movementX / 100; pitch += e.movementY / 100; draw(); } };
  canvas.onwheel = e => { dist = Math.max(3, dist * (e.deltaY > 0 ? 1.1 : 0.9)); draw(); };
  draw();
})().catch(e => document.getElementById("msg").textContent = "Viewer error: " + e.message);
</script>"""


def read_schem(path: Path):
    """Blocks of a Sponge .schem (v2 or v3)."""
    root = nbtlib.File.parse(io.BytesIO(gzip.decompress(path.read_bytes())))
    root = root.get("Schematic", root.get("", root))
    holder = root.get("Blocks", root)
    if "Palette" not in holder:
        raise ValueError("Not a Sponge .schem file (old .schematic files are not supported).")
    names = {int(v): str(k) for k, v in holder["Palette"].items()}
    width, length = int(root["Width"]) & 0xFFFF, int(root["Length"]) & 0xFFFF
    value = shift = index = 0
    for byte in holder["Data" if "Data" in holder else "BlockData"]:
        byte = int(byte) & 0xFF
        value |= (byte & 0x7F) << shift
        shift += 7
        if byte & 0x80:
            continue
        state = names.get(value, "minecraft:air")
        if state.split("[")[0] not in ("minecraft:air", "minecraft:cave_air", "minecraft:void_air", "minecraft:structure_void"):
            name, _, props = state.rstrip("]").partition("[")
            yield ([index % width, index // (width * length), (index // width) % length], name,
                   dict(x.split("=", 1) for x in props.split(",") if x))
        value = shift = 0
        index += 1


def read_blocks(bp_path: Path):
    blocks = list(read_schem(bp_path)) if bp_path.suffix.lower() == ".schem" else []
    for region in (read_bp_parts(bp_path)[2].get("BlockRegion", []) if bp_path.suffix.lower() != ".schem" else []):
        states = region.get("BlockStates")
        if not states or not states.get("palette"):
            continue
        palette = [_parse_bp_palette_entry(e) for e in states["palette"]]
        base = [int(region[a]) * 16 for a in "XYZ"]
        for i, v in enumerate(_unpack_section_indices(states.get("data"), len(palette))):
            if v < len(palette) and palette[v] != "minecraft:air":
                name, _, props = palette[v].rstrip("]").partition("[")
                blocks.append(([base[0] + (i & 15), base[1] + (i >> 8), base[2] + ((i >> 4) & 15)], name,
                               dict(x.split("=", 1) for x in props.split(",") if x)))
    if not blocks:
        raise ValueError("This blueprint has no blocks to show.")
    low = [min(b[0][a] for b in blocks) for a in range(3)]
    size = [max(b[0][a] for b in blocks) - low[a] + 1 for a in range(3)]
    blocks = [([p[a] - low[a] for a in range(3)], n, q) for p, n, q in blocks]
    return size, blocks


def block_colour(name: str) -> str:
    key = ("colour", name)
    if key not in Textures.cache:
        short = name.split(":", 1)[-1]
        base = re.sub(r"_(stairs|slab|wall|fence_gate|fence|pressure_plate|button|pane|carpet)$", "", short)
        suffix, stripped = detect_suffix(name)
        wood = WOOD_NAME_REGEX.search(short)
        image = None
        if suffix and wood:
            image = Textures.get(wood.group(1), suffix, stripped)
        elif Textures.pack:
            have = set(Textures.pack.namelist())
            for guess in (short, base, base + "s", base + "_side", short + "_side", base + "_block", short + "_top", base + "_wool"):
                if f"assets/minecraft/textures/block/{guess}.png" in have:
                    image = Textures.image("block/" + guess)
                    break
        pixels = []
        if image:
            for y in range(1, image.height(), 3):
                for x in range(1, image.width(), 3):
                    if not image.tk.getboolean(image.tk.call(image.name, "transparency", "get", x, y)):
                        px = image.get(x, y)
                        pixels.append(tuple(map(int, px.split() if isinstance(px, str) else px[:3])))
        if pixels:
            rgb = [sum(p[c] for p in pixels) // len(pixels) for c in range(3)]
        else:  # no texture: a steady colour per block name
            seed = sum(map(ord, short)) * 2654435761
            rgb = [80 + (seed >> shift) % 120 for shift in (0, 8, 16)]
        Textures.cache[key] = "#%02x%02x%02x" % tuple(rgb)
    return Textures.cache[key]


def block_box(name: str, props: dict):
    """(inset, bottom, top) of the simplified shape drawn for a block."""
    if name.endswith("_slab") and props.get("type") != "double":
        return (0, 0.5, 1) if props.get("type") == "top" else (0, 0, 0.5)
    if name.endswith(("_fence", "_wall", "_pane", "_fence_gate", "chain", "_rod")):
        return 0.3, 0, 1
    if name.endswith(("_pressure_plate", "_carpet")):
        return 0.05, 0, 0.12
    if name.endswith(("_button", "torch", "_sapling", "_sign", "flower", "short_grass", "fern")):
        return 0.35, 0, 0.55
    return 0, 0, 1


class IsoView(ttk.Frame):
    def __init__(self, parent):
        super().__init__(parent)
        self.blocks, self.size, self.turn, self.zoom = [], (1, 1, 1), 0, 16.0
        bar = ttk.Frame(self)
        bar.pack(fill="x")
        for text, fn in (("\u21ba Rotate", lambda: self.rotate(-1)), ("Rotate \u21bb", lambda: self.rotate(1)),
                         ("Zoom +", lambda: self.scale(1.25)), ("Zoom \u2212", lambda: self.scale(0.8))):
            ttk.Button(bar, text=text, command=fn).pack(side="left", padx=2)
        self.layer = tk.Scale(bar, orient="horizontal", label="Show up to layer", from_=1, to=1,
                              bg=PANEL, fg=TEXT, highlightthickness=0, troughcolor=FIELD)
        self.layer.pack(side="right", fill="x", expand=True, padx=6)
        self.layer.bind("<ButtonRelease-1>", lambda e: self.draw())
        self.canvas = tk.Canvas(self, bg=FIELD, highlightthickness=0)
        self.canvas.pack(fill="both", expand=True, pady=4)
        self.canvas.bind("<ButtonPress-1>", lambda e: self.canvas.scan_mark(e.x, e.y))
        self.canvas.bind("<B1-Motion>", lambda e: self.canvas.scan_dragto(e.x, e.y, gain=1))
        self.canvas.bind("<MouseWheel>", lambda e: self.scale(1.25 if e.delta > 0 else 0.8))
        self.canvas.bind("<Button-4>", lambda e: self.scale(1.25))
        self.canvas.bind("<Button-5>", lambda e: self.scale(0.8))

    def show(self, size, blocks):
        self.size, self.blocks = size, blocks
        self.layer.configure(to=size[1])
        self.layer.set(size[1])
        self.update_idletasks()
        self.zoom = max(2.0, min(32.0, self.canvas.winfo_width() / (size[0] + size[2] + 1),
                                 self.canvas.winfo_height() / (size[1] + (size[0] + size[2]) / 2 + 1)))
        self.draw()

    def rotate(self, step):
        self.turn = (self.turn + step) % 4
        self.draw()

    def scale(self, factor):
        self.zoom = max(2.0, min(64.0, self.zoom * factor))
        self.draw()

    def draw(self):
        c, z = self.canvas, self.zoom
        c.delete("all")
        cells = {}
        for (x, y, d), name, props in self.blocks:
            if y >= self.layer.get():
                continue
            w, l = self.size[0], self.size[2]
            for _ in range(self.turn):
                x, d, w, l = l - 1 - d, x, l, w
            cells[x, y, d] = (name, block_box(name, props))
        solid = {k for k, v in cells.items() if v[1] == (0, 0, 1)}
        points, faces = [], 0
        for x, y, d in sorted(cells, key=lambda k: (sum(k), k[1])):
            name, (inset, low, high) = cells[x, y, d]
            x0, x1, d0, d1, y0, y1 = x + inset, x + 1 - inset, d + inset, d + 1 - inset, y + low, y + high

            def at(px, py, pd):
                return (px - pd) * z, (px + pd) * z / 2 - py * z

            sides = []
            if high < 1 or (x, y + 1, d) not in solid:
                sides.append((1.0, (at(x0, y1, d0), at(x1, y1, d0), at(x1, y1, d1), at(x0, y1, d1))))
            if inset or (x, y, d + 1) not in solid:
                sides.append((0.75, (at(x0, y1, d1), at(x1, y1, d1), at(x1, y0, d1), at(x0, y0, d1))))
            if inset or (x + 1, y, d) not in solid:
                sides.append((0.55, (at(x1, y1, d0), at(x1, y1, d1), at(x1, y0, d1), at(x1, y0, d0))))
            if not sides:
                continue
            colour = block_colour(name)
            for shade, quad in sides:
                fill = "#%02x%02x%02x" % tuple(int(int(colour[i:i + 2], 16) * shade) for i in (1, 3, 5))
                c.create_polygon(*quad, fill=fill, outline=fill, tags="m")
            faces += len(sides)
            if faces > 60000:
                c.create_text(c.canvasx(10), c.canvasy(10), anchor="nw", fill=TEXT, text="Large build: lower the layer slider to see it all.")
                break
        box = c.bbox("m")
        if box:
            c.move("m", c.canvasx(c.winfo_width() / 2) - (box[0] + box[2]) / 2, c.canvasy(c.winfo_height() / 2) - (box[1] + box[3]) / 2)


class BlockGrid(ttk.Frame):
    """Large clickable block tiles with search, filter chips and pages."""
    FILTERS = {"All": None, "Wood": ("Logs", "Wood", "Planks", "Stairs", "Slabs", "Fences", "Fence gates", "Doors", "Trapdoors", "Signs, shelves and other wood"),
               "Stone": ("Stone", "Deepslate", "Sandstone", "Bricks", "Ores and minerals"), "Plants": ("Leaves", "Saplings", "Earth and plants"),
               "Colour": ("Wool and carpet", "Concrete", "Terracotta", "Glass", "Copper"), "Other": ("Everything else",)}

    def __init__(self, parent, mapping=None, on_open=None):
        super().__init__(parent)
        self.ids, self.mapping, self.on_open = [], mapping if mapping is not None else {}, on_open
        self.picked, self.page, self.size, self.cols, self.found = set(), 0, 12, 4, []
        self.search, self.kind = tk.StringVar(), tk.StringVar(value="All")
        ttk.Entry(self, textvariable=self.search, font=FONT).pack(fill="x")
        chips = ttk.Frame(self)
        chips.pack(fill="x", pady=4)
        for name in self.FILTERS:
            ttk.Radiobutton(chips, text=name, value=name, variable=self.kind, style="Chip.TRadiobutton", command=self.reset).pack(side="left", padx=2)
        nav = ttk.Frame(self)
        nav.pack(side="bottom", fill="x")
        ttk.Button(nav, text="\u2039 Previous", command=lambda: self.turn(-1)).pack(side="left")
        ttk.Button(nav, text="Next \u203a", command=lambda: self.turn(1)).pack(side="right")
        self.info = ttk.Label(nav, anchor="center")
        self.info.pack(fill="x", expand=True)
        self.area = ttk.Frame(self, height=220)
        self.area.pack(fill="both", expand=True)
        self.area.grid_propagate(False)
        self.area.bind("<Configure>", self.resize)
        self.search.trace_add("write", lambda *_: self.reset())

    def resize(self, e):
        cols, rows = max(1, e.width // 118), max(1, e.height // 108)
        if (cols, cols * rows) != (self.cols, self.size):
            self.cols, self.size = cols, cols * rows
            self.refresh()

    def reset(self):
        self.page = 0
        self.refresh()

    def turn(self, step):
        self.page += step
        self.refresh()

    def refresh(self, ids=None):
        if ids is not None:
            self.ids = ids
        query, groups = self.search.get().lower().replace(" ", "_"), self.FILTERS[self.kind.get()]
        found = [i for i in self.ids if query in i.split(":", 1)[-1] and (not groups or block_group(i) in groups)]
        self.found = found
        pages = max(1, -(-len(found) // self.size))
        self.page = min(max(self.page, 0), pages - 1)
        self.info.configure(text=f"Page {self.page + 1} of {pages}  |  {len(found)} blocks  |  {len(self.picked)} selected")
        for child in self.area.winfo_children():
            child.destroy()
        for n, block_id in enumerate(found[self.page * self.size:(self.page + 1) * self.size]):
            icon = block_icon(block_id).zoom(3)
            name = block_id.split(":", 1)[-1].replace("_", " ")
            target = self.mapping.get(block_id)
            if target:
                name = "\u2192 " + target.split(":", 1)[-1].replace("_", " ")
            tile = ttk.Button(self.area, image=icon, text=name[:16], compound="top", width=13,
                              style="Picked.TButton" if block_id in self.picked else "TButton",
                              command=lambda b=block_id: self.toggle(b))
            tile.image = icon
            tile.grid(row=n // self.cols, column=n % self.cols, padx=3, pady=3, sticky="nsew")
            if self.on_open:
                tile.bind("<Double-1>", lambda e, b=block_id: (self.on_open(b), "break")[1])

    def toggle(self, block_id):
        if self.mapping is None:
            return
        self.picked ^= {block_id}
        self.after(250, self.refresh)  # delayed so a double-click can land

    def selected(self) -> list:
        return sorted(self.picked)


# ==============================================================================
# DESKTOP GUI APPLICATION (TKINTER)
# ==============================================================================

def shade(color: str, factor: float) -> str:
    return "#" + "".join(f"{min(255, int(int(color[i:i + 2], 16) * factor)):02x}" for i in (1, 3, 5))


def poly(c, color, *points):
    c.create_polygon(*points, fill=color, outline=color)


def tree(c, x, y, leaf="#4f9d45", trunk="#8a6239", pine=False):
    """Low-poly tree standing on (x, y): flat facets, lit from the left."""
    poly(c, trunk, x - 6, y, x - 4, y - 36, x, y - 36, x, y)
    poly(c, shade(trunk, 0.7), x, y, x, y - 36, x + 4, y - 36, x + 6, y)
    if pine:
        for base, half in ((24, 26), (42, 21), (58, 15)):
            poly(c, shade(leaf, 1.15), x, y - base - 26, x - half, y - base, x, y - base + 5)
            poly(c, shade(leaf, 0.75), x, y - base - 26, x, y - base + 5, x + half, y - base)
        return
    rim = [(x + dx, y - dy) for dx, dy in ((-28, 40), (-20, 66), (0, 80), (22, 68), (29, 44), (12, 28), (-14, 28))]
    for i, factor in enumerate((1.1, 1.35, 1.0, 0.8, 0.65, 0.75, 0.9)):
        poly(c, shade(leaf, factor), x - 3, y - 52, *rim[i], *rim[(i + 1) % len(rim)])


def cube(c, x, y, color, s=22):
    poly(c, shade(color, 1.25), x, y - 2 * s, x + s, y - 1.5 * s, x, y - s, x - s, y - 1.5 * s)
    poly(c, color, x - s, y - 1.5 * s, x, y - s, x, y, x - s, y - 0.5 * s)
    poly(c, shade(color, 0.7), x, y - s, x + s, y - 1.5 * s, x + s, y - 0.5 * s, x, y)


def stairs(c, x, y, color):
    cube(c, x - 13, y - 7, color, 15)
    cube(c, x, y, color, 15)
    cube(c, x, y - 15, color, 15)


def fence(c, x, y, color):
    for dx in (-22, 0, 22):
        c.create_rectangle(x + dx - 4, y - 46, x + dx + 4, y, fill=color, outline="")
    for dy in (36, 18):
        c.create_rectangle(x - 26, y - dy - 4, x + 26, y - dy + 3, fill=shade(color, 0.75), outline="")


def house(c, x, y, wall="#b8945f", roof="#8a4a3a"):
    poly(c, wall, x - 30, y, x - 30, y - 34, x + 6, y - 34, x + 6, y)
    poly(c, shade(wall, 0.7), x + 6, y, x + 6, y - 34, x + 30, y - 42, x + 30, y - 10)
    poly(c, shade(roof, 1.2), x - 36, y - 32, x - 12, y - 66, x + 12, y - 32)
    poly(c, roof, x - 12, y - 66, x + 14, y - 74, x + 36, y - 42, x + 12, y - 32)
    c.create_rectangle(x - 18, y - 20, x - 7, y, fill=shade(wall, 0.45), outline="")


def card(c, x, y, text):
    poly(c, "#dfe9e7", x - 24, y - 62, x + 10, y - 62, x + 24, y - 48, x + 24, y, x - 24, y)
    poly(c, "#9fb5b1", x + 10, y - 62, x + 10, y - 48, x + 24, y - 48)
    c.create_text(x, y - 24, text=text, fill="#0f1719", font=(FONT[0], -13, "bold"))


def draw_landscape(c):
    poly(c, "#16302b", 0, 110, 70, 40, 150, 110)
    poly(c, "#1d4037", 90, 110, 200, 28, 320, 110)
    for x, leaf, pine in ((50, "#4f9d45", False), (110, "#2f6b4a", True), (185, "#e59ab8", False), (250, "#d98b32", False)):
        tree(c, x, 108, leaf, pine=pine)


OAK, SPRUCE, CHERRY = {}, {"leaf": "#39704a", "trunk": "#5a3d25", "pine": True}, {"leaf": "#ee9fc0", "trunk": "#5b2f3a"}
BIRCH, CRIMSON = {"leaf": "#8fb65a", "trunk": "#ded8c8"}, {"leaf": "#b02e46", "trunk": "#6b2c47"}
WARPED = {"leaf": "#1fa197", "trunk": "#3d5a66"}
SCENES = (  # per section: (before), (after), caption
    ([(tree, OAK)], [(tree, SPRUCE), (tree, CHERRY), (tree, BIRCH), (tree, CRIMSON), (tree, WARPED)],
     "One tree becomes every wood type"),
    ([(tree, OAK), (tree, CHERRY), (tree, BIRCH)], [(tree, SPRUCE)] * 3, "Mixed woods become one"),
    ([(tree, SPRUCE), (tree, CHERRY)], [(tree, {"leaf": "#ee9fc0", "trunk": "#5a3d25"})], "Timber from one, leaves from another"),
    ([(stairs, {"color": "#b8945f"}), (fence, {"color": "#b8945f"})],
     [(stairs, {"color": "#e2a8a2"}), (fence, {"color": "#2b8c84"})], "Restyle each shape on its own"),
    ([(cube, {"color": "#8d8d8d"}), (cube, {"color": "#d7c98f"})],
     [(cube, {"color": "#5b9a3c"}), (cube, {"color": "#a5533f"})], "Swap any block for another"),
    ([(house, {}), (tree, OAK)], [(house, {})], "Remove what you do not want"),
    ([(house, {"wall": "#8d8d8d", "roof": "#6f6f73"}), (stairs, {"color": "#8d8d8d"})],
     [(house, {"wall": "#4a4a52", "roof": "#34343b"}), (stairs, {"color": "#4a4a52"})], "New stone, same shapes"),
    ([(tree, OAK), (card, {"text": ".bp"})], [(card, {"text": ".schem"})], "Take builds to WorldEdit and WorldPainter"),
    ([(card, {"text": ".bp"})], [(house, {}), (tree, CHERRY)], "Look inside before you use it"),
    ([(card, {"text": ".schem"})], [(card, {"text": ".bp"}), (tree, OAK)], "Bring schematics back into Axiom"),
)


class Scene(tk.Canvas):
    """Bottom-centre picture of what the open section does."""

    def __init__(self, parent, **kw):
        super().__init__(parent, bg=BG, highlightthickness=0, **kw)
        self.index = 0
        self.bind("<Configure>", lambda e: self.show(self.index))

    def show(self, index: int):
        self.index = index
        self.delete("all")
        before, after, caption = SCENES[index]
        items = [*before, None, *after]
        width = max(self.winfo_width(), 500)
        step = min(76, (width - 20) // len(items))
        x = width // 2 - step * (len(items) - 1) // 2
        for item in items:
            if item is None:
                poly(self, ACCENT, x - 18, 56, x + 2, 56, x + 2, 46, x + 20, 62, x + 2, 78, x + 2, 68, x - 18, 68)
            else:
                item[0](self, x, 108, **item[1])
            x += step
        self.create_text(width // 2, 126, text=caption, fill=DIM, font=(FONT[0], -14))


class AxiomToolkitApp:
    def __init__(self, root: tk.Tk):
        self.root = root
        self.root.title("Krabaratos Asset Tool")
        self.root.geometry("1320x800")
        self.root.minsize(1180, 720)

        apply_theme(self.root)

        self.in_bp_var = tk.StringVar(value=str(Path(INPUT_BP_DIR).resolve()))
        self.in_schem_var = tk.StringVar(value=str(Path(OUTPUT_SCHEM_DIR).resolve()))
        self.out_bp_var = tk.StringVar(value=str(Path("./bp_from_schem").resolve()))
        self.out_schem_var = tk.StringVar(value=str(Path(OUTPUT_SCHEM_DIR).resolve()))
        self.schem_ver_var = tk.IntVar(value=2)
        self.schem_rename_var = tk.StringVar(value="(Keep Original Name)")

        self.in_wood_var = tk.StringVar(value=str(Path(INPUT_DIR).resolve()))
        self.out_wood_var = tk.StringVar(value=str(Path(OUTPUT_DIR).resolve()))
        self.rename_paths_var = tk.BooleanVar(value=True)
        self.also_export_schem_var = tk.BooleanVar(value=False)

        self.unify_wood_var = tk.StringVar(value="spruce")
        self.unify_poplar_var = tk.StringVar(value="(Match wood)")

        self.mix_struct_var = tk.StringVar(value="(Keep Original)")
        self.mix_leaves_var = tk.StringVar(value="(Keep Original)")

        self.category_vars: dict[str, tk.StringVar] = {}
        self.exact_vars: dict[str, tk.StringVar] = {}

        self._remember_folders()
        self._build_layout()

    def _remember_folders(self):
        try:
            saved = json.loads(SETTINGS_FILE.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            saved = {}
        for name in FOLDER_VARS:
            var = getattr(self, name)
            if isinstance(saved, dict) and isinstance(saved.get(name), str):
                var.set(saved[name])
            var.trace_add("write", self._save_folders)

    def _save_folders(self, *_):
        data = {name: getattr(self, name).get() for name in FOLDER_VARS}
        try:
            SETTINGS_FILE.write_text(json.dumps(data, indent=2), encoding="utf-8")
        except OSError:
            pass

    def _build_layout(self):
        menubar = ttk.Frame(self.root, style="Top.TFrame", padding=(6, 3))
        menubar.pack(fill="x")
        self._add_menu(menubar, "File", [
            ("Open blueprint folder...", lambda: self._browse_folder(self.in_wood_var)),
            ("Set export folder...", lambda: self._browse_folder(self.out_wood_var)), None, ("Exit", self.root.destroy)])
        self._add_menu(menubar, "Edit", [("Clear activity log", self._clear_log), ("Copy activity log", self._copy_log),
                                         None, ("Change font...", self._choose_font)])
        self._add_menu(menubar, "Theme", [(name, lambda n=name: self._choose_theme(n)) for name in THEMES])
        self._add_menu(menubar, "Tools", [("Export schematics", self.action_convert_schem),
                                          ("Create every wood variant", self.action_all_variants)])
        self._add_menu(menubar, "Help", [("Quick start", lambda: self.log(
            "Quick start: 1) pick your blueprint folder  2) choose a workspace on the left  3) press the orange button."))])
        ttk.Button(menubar, text="Load textures...", command=self._choose_pack).pack(side="right")

        status = ttk.Frame(self.root, style="Top.TFrame", padding=(8, 3))
        status.pack(side="bottom", fill="x")
        self.progress = ttk.Progressbar(status, mode="indeterminate", length=160)
        self.progress.pack(side="left")
        self.state_label = ttk.Label(status, text="\u25cf Ready", style="Dim.TLabel", foreground=ACCENT)
        self.state_label.pack(side="left", padx=10)
        ttk.Label(status, text="Minecraft Java 26.4  |  Sponge v2/v3", style="Dim.TLabel").pack(side="right")

        side = ttk.Frame(self.root, style="Top.TFrame", padding=8)
        side.pack(side="left", fill="y")
        ttk.Label(side, text="Krabaratos\nAsset Tool", style="Brand.TLabel").pack(anchor="w", pady=(4, 16))
        right = ttk.Frame(self.root, padding=8, width=320)
        right.pack(side="right", fill="y")
        center = ttk.Frame(self.root)
        center.pack(fill="both", expand=True)

        heading = ttk.Frame(center, padding=(16, 8, 16, 0))
        heading.pack(fill="x")
        title = ttk.Label(heading, font=(FONT[0], FONT[1] + 4, "bold"))
        title.pack(anchor="w")
        note = ttk.Label(heading, wraplength=700)
        note.pack(anchor="w")
        self.scene = Scene(center, height=140)
        self.scene.pack(side="bottom", fill="x")

        right.grid_propagate(False)
        right.columnconfigure(0, weight=1)
        for row in (0, 1):
            right.rowconfigure(row, weight=1, uniform="half")
        self.corner = tk.Canvas(right, width=300, height=10, bg=PANEL, highlightthickness=0)
        self.corner.grid(row=0, column=0, sticky="nsew", pady=(0, 8))
        self.banner1 = self._load_art("banner1.png", 300)

        def draw_corner(event):
            self.corner.delete("all")
            if self.banner1:
                self.corner.create_image(event.width // 2, event.height // 2, image=self.banner1)
                return
            draw_landscape(self.corner)  # built in until a banner1.png is added
            k = event.width / 320
            self.corner.scale("all", 0, 0, k, k)
            self.corner.move("all", 0, (event.height - 110 * k) / 2)

        self.corner.bind("<Configure>", draw_corner)

        rules = ttk.LabelFrame(side, text="Replacement rules", padding=4)
        rules.pack(side="bottom", fill="both", expand=True, pady=(10, 0))
        self.swap_rows = self._make_scrollable_frame(rules)
        self.swap_rows.master.configure(width=190, height=60)
        log_frame = ttk.LabelFrame(right, text="Activity", padding=4)
        log_frame.grid(row=1, column=0, sticky="nsew")
        self.log_text = make_text(log_frame, height=4, width=30, wrap="word", state="disabled")
        self.log_text.box.pack(fill="both", expand=True)

        self.notebook = ttk.Notebook(center)
        self.notebook.pack(fill="both", expand=True)
        for build in (self._build_tab_variants, self._build_tab_unify, self._build_tab_custom_mix,
                      self._build_tab_category, self._build_tab_exact,
                      self._build_tab_eraser, self._build_tab_stone, self._build_tab_schem, self._build_tab_viewer,
                      self._build_tab_import):
            build()

        pages = (("Variant Studio", "Make a copy of each build in every wood type. Your originals are not changed."),
                 ("Wood Unifier", "Turn all the wood in your builds into one wood type. You can pick the leaves too."),
                 ("Palette Mixer", "Choose one wood for the structure and a different one for leaves and saplings."),
                 ("Part-by-Part Styling", "Pick a wood for each shape: logs, planks, stairs, doors and so on. Scan first."),
                 ("Block Replacer", "Click blocks to select them, then choose what replaces them. Double-click swaps one."),
                 ("Block Eraser", "Select the blocks you want removed. They become empty space."),
                 ("Stone Workshop", "Select the stone to change and pick a new material. Stairs stay stairs."),
                 ("Schematic Export", "Save your blueprints as .schem files for WorldEdit, WorldPainter and similar tools."),
                 ("Asset Viewer", "Click a file to preview it. Drag to move, and use the slider to see inside."),
                 ("Blueprint Import", "Turn .schem files back into Axiom .bp blueprints."))
        buttons = []

        def open_page(i):
            self.notebook.select(i)
            self.scene.show(i)
            title.configure(text=pages[i][0])
            note.configure(text=pages[i][1])
            for n, button in enumerate(buttons):
                button.configure(style="On.Side.TButton" if n == i else "Side.TButton")
            if i == 8:
                self._list_assets()
            if i == 5:
                self._scan_eraser()

        for i, (name, _) in enumerate(pages):
            buttons.append(ttk.Button(side, text="\u2756\u25a3\u25d0\u2726\u21c4\u2715\u25b2\u2913\u25c9\u21ba"[i] + "   " + name, width=21, command=lambda i=i: open_page(i)))
            buttons[-1].pack(fill="x", pady=3)
        open_page(0)

        if BUNDLED_PACK.exists():
            self._load_pack(str(BUNDLED_PACK))
        if PACK_FILE.exists():
            self._load_pack(PACK_FILE.read_text(encoding="utf-8").strip())
        self._refresh_textures()

    def _load_art(self, name, width):
        for path in (Path(name), Path(__file__).with_name(name)):
            if path.is_file():
                try:
                    image = tk.PhotoImage(file=str(path))
                    return image.subsample(max(1, image.width() // width))
                except tk.TclError as exc:
                    self.log(f"[WARN] {name} could not be read: {exc}")
        return None

    def _choose_pack(self):
        versions = Path.home() / ".minecraft" / "versions"
        path = browse(self.root, str(versions if versions.exists() else Path.home()),
                      "Choose a resource pack or client jar", (".zip", ".jar"))
        if path and self._load_pack(path):
            PACK_FILE.write_text(str(Path(path).resolve()), encoding="utf-8")
            self._refresh_textures()

    def _load_pack(self, path: str) -> bool:
        try:
            count = Textures.load(path)
        except (OSError, zipfile.BadZipFile) as exc:
            self.log(f"[ERROR] Could not open textures: {exc}")
            return False
        self.log(f"Loaded {count} block textures from {Path(path).name}" if count
                 else "[WARN] No block textures found in that file.")
        return bool(count)

    def _refresh_textures(self):
        Textures.pickers[:] = [w for w in Textures.pickers if w.winfo_exists()]
        for picker in Textures.pickers:
            picker.refresh()
        self._fill_blocks()
        self._show_swaps()

    def _copy_log(self):
        self.root.clipboard_clear()
        self.root.clipboard_append(self.log_text.get("1.0", "end"))

    def _choose_font(self):
        import tkinter.font
        top = tk.Toplevel(self.root, bg=PANEL)
        top.title("Change font")
        top.transient(self.root)
        family, size = tk.StringVar(value=FONT[0]), tk.StringVar(value=str(FONT[1]))
        families = sorted({f for f in tkinter.font.families() if not f.startswith("@")})
        ttk.Label(top, text="Font").grid(row=0, column=0, padx=12, pady=8, sticky="w")
        ttk.Combobox(top, textvariable=family, values=families, width=30).grid(row=0, column=1, padx=12)
        ttk.Label(top, text="Size (8 to 24)").grid(row=1, column=0, padx=12, sticky="w")
        ttk.Spinbox(top, textvariable=size, from_=8, to=24, width=6).grid(row=1, column=1, padx=12, sticky="w")

        def save(name, points):
            try:
                points = min(24, max(8, int(points)))
                FONT_FILE.write_text(json.dumps([name, points]), encoding="utf-8")
            except (ValueError, OSError) as exc:
                self.log(f"[ERROR] Could not save the font: {exc}")
                return
            self.log(f"Font set to {name} {points}. Restart the app to apply it.")
            top.destroy()

        ttk.Button(top, text="Reset to Roboto 15", command=lambda: save("Roboto", 15)).grid(row=2, column=0, padx=12, pady=12)
        ttk.Button(top, text="Save", style="Accent.TButton",
                   command=lambda: save(family.get(), size.get())).grid(row=2, column=1, padx=12, sticky="e")

    def _choose_theme(self, name: str):
        try:
            THEME_FILE.write_text(json.dumps(name), encoding="utf-8")
            self.log(f"Theme set to {name}. Restart the app to apply it.")
        except OSError as exc:
            self.log(f"[ERROR] Could not save the theme: {exc}")

    def _add_menu(self, parent, title: str, items: list):
        button = tk.Menubutton(parent, text=title, bg=BG, fg=TEXT, activebackground=LINE,
                               activeforeground=TEXT, relief="flat", font=FONT, padx=8)
        menu = tk.Menu(button, tearoff=0, bg=FIELD, fg=TEXT, activebackground=ACCENT,
                       activeforeground="#111111", font=FONT)
        for item in items:
            if item is None:
                menu.add_separator()
            else:
                menu.add_command(label=item[0], command=item[1])
        button.configure(menu=menu)
        button.pack(side="left")

    def _add_folder_picker(self, parent, label: str, var: tk.StringVar, row: int):
        parent.columnconfigure(1, weight=1)
        ttk.Label(parent, text=label).grid(row=row, column=0, sticky="w", pady=4, padx=(0, 8))
        ttk.Entry(parent, textvariable=var).grid(row=row, column=1, sticky="ew", pady=4)
        ttk.Button(parent, text="Browse...", command=lambda: self._browse_folder(var)).grid(
            row=row, column=2, padx=(6, 0), pady=4
        )

    def _browse_folder(self, var: tk.StringVar):
        chosen = browse(self.root, var.get() or ".", "Choose a folder")
        if chosen:
            var.set(chosen)

    def _add_wood_io_header(self, parent):
        io_box = ttk.LabelFrame(parent, text="Project Folders", padding=10)
        io_box.pack(fill="x", pady=(0, 10))
        self._add_folder_picker(io_box, "Your blueprints:", self.in_wood_var, 0)
        self._add_folder_picker(io_box, "Save results to:", self.out_wood_var, 1)

        chk_row = ttk.Frame(io_box)
        chk_row.grid(row=2, column=0, columnspan=3, sticky="w", pady=(6, 0))
        ttk.Checkbutton(
            chk_row,
            text="Rename files and titles to match the new wood",
            variable=self.rename_paths_var,
        ).pack(side="left", padx=(0, 18))
        ttk.Checkbutton(
            chk_row,
            text="Also save a .schem copy of each file",
            variable=self.also_export_schem_var,
        ).pack(side="left")

    def _build_tab_import(self):
        tab = ttk.Frame(self.notebook, padding=14)
        self.notebook.add(tab, text="Import")
        box = ttk.LabelFrame(tab, text="Conversion Folders", padding=10)
        box.pack(fill="x", pady=(0, 10))
        self._add_folder_picker(box, "Your .schem files:", self.in_schem_var, 0)
        self._add_folder_picker(box, "Save .bp files to:", self.out_bp_var, 1)
        ttk.Button(tab, text="Save as .bp", style="Accent.TButton",
                   command=self.action_convert_to_bp).pack(fill="x", pady=6)

    def action_convert_to_bp(self):
        in_dir, out_dir = Path(self.in_schem_var.get()), Path(self.out_bp_var.get())

        def task():
            files = sorted(in_dir.rglob("*.schem")) if in_dir.exists() else []
            if not files:
                self.log(f"[WARN] No .schem files found in {in_dir}")
                return
            ok = 0
            for path in files:
                rel = path.relative_to(in_dir)
                try:
                    count, _ = convert_schem_to_bp(path, (out_dir / rel).with_suffix(".bp"))
                    ok += 1
                    self.log(f"  [OK] {rel.with_suffix('.bp')} ({count} blocks)")
                except Exception as exc:
                    self.log(f"  [ERROR] {rel}: {exc}")
            self.log(f"Finished: {ok}/{len(files)} converted to {out_dir}\n")

        self._run_task(task)

    def _build_tab_schem(self):
        tab = ttk.Frame(self.notebook, padding=14)
        self.notebook.add(tab, text="6 Export")

        io_box = ttk.LabelFrame(tab, text="Conversion Folders", padding=10)
        io_box.pack(fill="x", pady=(0, 10))
        self._add_folder_picker(io_box, "Your blueprints:", self.in_bp_var, 0)
        self._add_folder_picker(io_box, "Output .schem Folder:", self.out_schem_var, 1)

        opt_box = ttk.LabelFrame(tab, text="Schematic Format Settings", padding=10)
        opt_box.pack(fill="x", pady=(0, 12))

        ver_row = ttk.Frame(opt_box)
        ver_row.pack(fill="x", pady=(0, 8))
        ttk.Label(ver_row, text="Sponge Schematic Version:").pack(side="left", padx=(0, 12))
        ttk.Radiobutton(
            ver_row, text="Version 2 (WorldPainter, WorldEdit, FAWE)", variable=self.schem_ver_var, value=2
        ).pack(side="left", padx=(0, 16))
        ttk.Radiobutton(
            ver_row, text="Version 3 (Modern)", variable=self.schem_ver_var, value=3
        ).pack(side="left")

        ren_row = ttk.Frame(opt_box)
        ren_row.pack(fill="x")
        ttk.Label(ren_row, text="Optional Wood Label Rename:").pack(side="left", padx=(0, 10))
        rename_choices = ["(Keep Original Name)"] + ALL_WOODS + ["red_poplar", "orange_poplar", "yellow_poplar"]
        WoodPicker(
            ren_row, textvariable=self.schem_rename_var, values=rename_choices, state="readonly", width=24
        ).pack(side="left")

        ttk.Button(
            tab,
            text="Save as .schem",
            style="Accent.TButton",
            command=self.action_convert_schem,
        ).pack(fill="x", pady=6)

        advanced = ttk.LabelFrame(tab, text="Advanced options", padding=10)
        shown = tk.BooleanVar(value=False)
        ttk.Checkbutton(tab, text="Show advanced options", variable=shown,
                        command=lambda: advanced.pack(fill="x") if shown.get() else advanced.pack_forget()).pack(anchor="w")
        for key, text in (("joined_words", "Rename wood inside joined names, such as OakHouse (all modes)"),
                          ("nest_v3", "Version 3: nest entity data under Data (Sponge standard)")):
            var = tk.BooleanVar(value=OPTIONS[key])
            box = ttk.Checkbutton(advanced, text=text, variable=var,
                                  command=lambda k=key, v=var: OPTIONS.update({k: v.get()}))
            box.var = var
            box.pack(anchor="w")

    def _build_tab_variants(self):
        tab = ttk.Frame(self.notebook, padding=14)
        self.notebook.add(tab, text="1 Variants")
        self._add_wood_io_header(tab)

        m1_box = ttk.LabelFrame(tab, text="All 15 wood styles, including three poplar colours", padding=10)
        m1_box.pack(fill="x", pady=(0, 10))
        ttk.Button(
            m1_box,
            text="Make All Wood Versions",
            style="Accent.TButton",
            command=self.action_all_variants,
        ).pack(fill="x")

    def _build_tab_viewer(self):
        tab = ttk.Frame(self.notebook, padding=14)
        self.notebook.add(tab, text="Viewer")
        self._add_wood_io_header(tab)
        ttk.Button(tab, text="Detailed view in browser", command=self.action_view).pack(side="bottom", anchor="e")
        left = ttk.Frame(tab)
        left.pack(side="left", fill="y", padx=(0, 6))
        ttk.Button(left, text="Refresh list", command=self._list_assets).pack(fill="x")
        ttk.Button(left, text="Open a file...", command=self.open_asset).pack(fill="x", pady=(4, 0))
        self.assets = tk.Listbox(left, width=24, bg=FIELD, fg=TEXT, selectbackground=ACCENT, selectforeground="#111111",
                                 relief="flat", exportselection=False)
        self.assets.pack(fill="y", expand=True, pady=6)
        self.iso = IsoView(tab)
        self.iso.pack(fill="both", expand=True)
        self.assets.bind("<<ListboxSelect>>", lambda e: self.preview_asset())

    def open_asset(self):
        path = browse(self.root, self.out_schem_var.get(), "Open a blueprint or schematic", (".bp", ".schem"))
        if not path:
            return
        self.asset_files.append(Path(path))
        self.assets.insert("end", Path(path).name)
        self.assets.selection_clear(0, "end")
        self.assets.selection_set("end")
        self.preview_asset()

    def preview_asset(self):
        picked = self.assets.curselection()
        if picked:
            try:
                self.iso.show(*read_blocks(self.asset_files[picked[0]]))
            except Exception as exc:
                self.log(f"[ERROR] Viewer: {exc}")

    def _list_assets(self):
        self.asset_root = Path(self.in_wood_var.get())
        self.asset_files = sorted(f for f in self.asset_root.rglob("*") if f.suffix.lower() in (".bp", ".schem")) if self.asset_root.is_dir() else []
        self.assets.delete(0, "end")
        for path in self.asset_files:
            self.assets.insert("end", str(path.relative_to(self.asset_root)))

    def action_view(self):
        picked = self.assets.curselection()
        if not picked:
            self.log("[WARN] Select a blueprint in the list first.")
            return
        try:
            webbrowser.open(write_viewer(self.asset_files[picked[0]]).as_uri())
        except Exception as exc:
            self.log(f"[ERROR] Viewer: {exc}")

    def _mode_tab(self, name):
        tab = ttk.Frame(self.notebook, padding=14)
        self.notebook.add(tab, text=name)
        self._add_wood_io_header(tab)
        bar = ttk.Frame(tab)
        bar.pack(fill="x", pady=(0, 4))
        grid = BlockGrid(tab, {})
        ttk.Button(bar, text="Select all shown", command=lambda: (grid.picked.update(grid.found), grid.refresh())).pack(side="left")
        ttk.Button(bar, text="Clear selection", command=lambda: (grid.picked.clear(), grid.refresh())).pack(side="left", padx=6)
        return tab, bar, grid

    def _build_tab_eraser(self):
        tab, bar, self.erase_grid = self._mode_tab("Eraser")
        ttk.Button(bar, text="Rescan my blueprints", command=self._scan_eraser).pack(side="left")
        ttk.Button(tab, text="Remove Selected Blocks", style="Accent.TButton",
                   command=lambda: self._swap({b: "minecraft:air" for b in self.erase_grid.selected()}, "erased")).pack(side="bottom", fill="x", pady=(6, 0))
        self.erase_grid.pack(fill="both", expand=True)

    def _scan_eraser(self):
        folder = Path(self.in_wood_var.get())
        self.erase_grid.picked.clear()
        self.erase_grid.refresh(scan_all_blocks(sorted(folder.rglob("*.bp"))) if folder.is_dir() else [])

    def _build_tab_stone(self):
        tab, bar, self.stone_grid = self._mode_tab("Stone")
        self.stone_var = tk.StringVar(value="deepslate_bricks")
        ttk.Label(bar, text="New material (shape is kept):").pack(side="left", padx=6)
        ttk.Combobox(bar, textvariable=self.stone_var, values=STONE_MATERIALS, state="readonly", width=20).pack(side="left")
        ttk.Button(tab, text="Change Selected Stone", style="Accent.TButton", command=self.action_stone).pack(side="bottom", fill="x", pady=(6, 0))
        self.stone_grid.pack(fill="both", expand=True)

    def action_stone(self):
        material, swaps, known = self.stone_var.get(), {}, stone_blocks()
        for block_id in self.stone_grid.selected():
            shape = STONE_SHAPE_OF.get(block_id, "")
            target = STONE_TABLE[material].get(shape)
            if target and "minecraft:" + target in known:
                swaps[block_id] = "minecraft:" + target
            else:
                self.log(f"[KEPT] {block_id}: {material} has no {shape.strip('_')} version")
        self._swap(swaps, f"stone_{material}")

    def _swap(self, swaps, folder):
        in_dir, out_dir = Path(self.in_wood_var.get()), Path(self.out_wood_var.get())
        files = sorted(in_dir.rglob("*.bp")) if in_dir.is_dir() else []
        if not swaps or not files:
            self.log("[WARN] Select at least one block and a folder containing .bp files.")
            return

        def task():
            self._batch_process_bp(files, in_dir, out_dir, folder, lambda b: swaps.get(b, b))
            self.log(f"Done. Saved to {out_dir / folder}")

        self._run_task(task)

    def _build_tab_unify(self):
        tab = ttk.Frame(self.notebook, padding=14)
        self.notebook.add(tab, text="2 Unify")
        self._add_wood_io_header(tab)

        m2_box = ttk.LabelFrame(tab, text="One wood for everything", padding=10)
        m2_box.pack(fill="x")

        row = ttk.Frame(m2_box)
        row.pack(fill="x", pady=(0, 8))
        ttk.Label(row, text="Target Wood:").pack(side="left", padx=(0, 8))
        WoodPicker(
            row, textvariable=self.unify_wood_var, values=ALL_WOODS, state="readonly", width=18
        ).pack(side="left", padx=(0, 18))

        ttk.Label(row, text="Leaves:").pack(side="left", padx=(0, 8))
        WoodPicker(row, textvariable=self.unify_poplar_var, values=["(Match wood)"] + ALL_LEAF_CHOICES,
                   suffix="_leaves", width=18).pack(side="left")

        ttk.Button(
            m2_box,
            text="Change To This Wood",
            style="Accent.TButton",
            command=self.action_unify_wood,
        ).pack(fill="x")

    def _build_tab_custom_mix(self):
        tab = ttk.Frame(self.notebook, padding=14)
        self.notebook.add(tab, text="3 Mix")
        self._add_wood_io_header(tab)

        mix_box = ttk.LabelFrame(tab, text="Structure and foliage", padding=12)
        mix_box.pack(fill="x")

        grid = ttk.Frame(mix_box)
        grid.pack(fill="x", pady=(0, 10))

        ttk.Label(grid, text="Structural Wood (Logs, Planks, Stairs, Fences):").grid(row=0, column=0, sticky="w", pady=6, padx=(0, 12))
        WoodPicker(
            grid,
            textvariable=self.mix_struct_var,
            values=["(Keep Original)"] + ALL_WOODS,
            state="readonly",
            width=24,
        ).grid(row=0, column=1, sticky="w", pady=6)

        ttk.Label(grid, text="Foliage / Leaves (Leaves, Saplings, Propagules):").grid(row=1, column=0, sticky="w", pady=6, padx=(0, 12))
        WoodPicker(
            grid,
            textvariable=self.mix_leaves_var,
            values=["(Keep Original)"] + ALL_LEAF_CHOICES,
            state="readonly",
            width=24,
        ).grid(row=1, column=1, sticky="w", pady=6)

        for var, shapes in ((self.mix_struct_var, ("_log", "_planks", "_stairs", "_slab", "_fence",
                                                   "_fence_gate", "_door", "_trapdoor")),
                            (self.mix_leaves_var, ("_leaves", "_sapling"))):
            PreviewStrip(mix_box, var, shapes).pack(anchor="w", pady=(0, 8))

        ttk.Button(
            mix_box,
            text="Make Mixed Version",
            style="Accent.TButton",
            command=self.action_custom_mix,
        ).pack(fill="x")

    def _build_tab_category(self):
        tab = ttk.Frame(self.notebook, padding=14)
        self.notebook.add(tab, text="4 Category")
        self._add_wood_io_header(tab)
        ttk.Button(tab, text="Find wood in my blueprints", command=self.action_scan_wood_blocks_ui).pack(anchor="w")
        box = ttk.LabelFrame(tab, text="Style each part", padding=8)
        box.pack(fill="both", expand=True, pady=(8, 0))
        ttk.Button(box, text="Change These Parts", style="Accent.TButton",
                   command=self.action_apply_categories).pack(side="bottom", fill="x", pady=(6, 0))
        PreviewStrip(box, tk.StringVar(value="oak"), ("_log", "_planks", "_stairs", "_slab", "_fence",
                                                     "_fence_gate", "_door", "_trapdoor")).pack(side="top")
        self.cat_scroll_frame = self._make_scrollable_frame(box)

    def _build_tab_exact(self):
        tab = ttk.Frame(self.notebook, padding=14)
        self.notebook.add(tab, text="5 Blocks")
        self._add_wood_io_header(tab)
        self.exact_map, self.only_input = {}, tk.BooleanVar(value=False)
        bar = ttk.Frame(tab)
        bar.pack(fill="x", pady=(0, 4))
        ttk.Button(bar, text="Replace selected with...", command=self.action_pick_target).pack(side="left")
        ttk.Button(bar, text="Undo swap", command=lambda: self._set_target(None)).pack(side="left", padx=6)
        ttk.Checkbutton(bar, text="Only show blocks I use", variable=self.only_input,
                        command=self._fill_blocks).pack(side="left")
        ttk.Button(tab, text="Save Changed Blueprints", style="Accent.TButton",
                   command=self.action_apply_exact).pack(side="bottom", fill="x", pady=(6, 0))
        files = ttk.Frame(tab)
        files.pack(side="bottom", fill="x")
        ttk.Button(files, text="Load rules", command=self.action_load_rules).pack(side="left")
        ttk.Button(files, text="Save rules", command=self.action_save_rules).pack(side="left", padx=6)
        ttk.Button(files, text="Clear all", command=self.action_clear_rules).pack(side="left")

        self.block_tree = BlockGrid(tab, self.exact_map, self._open_block)
        self.block_tree.pack(fill="both", expand=True)
        self._show_swaps()

    def _open_block(self, block_id):
        self.block_tree.picked.add(block_id)
        self.action_pick_target()

    def _show_swaps(self):
        for child in self.swap_rows.winfo_children():
            child.destroy()
        if not self.exact_map:
            ttk.Label(self.swap_rows, text="No rules yet.\nDouble-click a block\nin Block Replacer.").grid(padx=6, pady=6)
        for i, (source, target) in enumerate(self.exact_map.items()):
            for column, block_id in ((0, source), (2, target)):
                icon = block_icon(block_id).zoom(2)
                label = ttk.Label(self.swap_rows, image=icon)
                label.image = icon
                label.grid(row=2 * i, column=column, padx=4)
            ttk.Label(self.swap_rows, text="\u2192").grid(row=2 * i, column=1)
            ttk.Button(self.swap_rows, text="\u2715", width=2,
                       command=lambda b=source: self._remove_swap(b)).grid(row=2 * i, column=3, padx=4)
            names = " \u2192 ".join(b.split(":", 1)[-1].replace("_", " ") for b in (source, target))
            ttk.Label(self.swap_rows, text=names, wraplength=180, font=(FONT[0], 9)).grid(
                row=2 * i + 1, column=0, columnspan=4, sticky="w", padx=4, pady=(0, 6))

    def _remove_swap(self, block_id):
        self.exact_map.pop(block_id, None)
        self.block_tree.refresh()
        self._show_swaps()

    def action_load_rules(self):
        path = Path(CUSTOM_PALETTE_FILE)
        if not path.is_file():
            self.log("[WARN] No saved rules yet. Use 'Save rules' first.")
            return
        self.exact_map.update(parse_custom_palette_text(path.read_text(encoding="utf-8")))
        self._fill_blocks()
        self._show_swaps()

    def action_save_rules(self):
        path = Path(CUSTOM_PALETTE_FILE)
        path.write_text("".join(f"{a} -> {b}\n" for a, b in self.exact_map.items()), encoding="utf-8")
        self.log(f"Saved {len(self.exact_map)} swap(s) to {path.resolve()}")

    def action_clear_rules(self):
        self.exact_map.clear()
        self._fill_blocks()
        self._show_swaps()

    def _fill_blocks(self):
        self.stone_grid.refresh(sorted(stone_blocks()))
        if self.only_input.get():
            folder = Path(self.in_wood_var.get())
            self.block_tree.refresh(scan_all_blocks(sorted(folder.rglob("*.bp"))))
        else:
            self.block_tree.refresh(all_block_ids())

    def _set_target(self, target):
        for block_id in self.block_tree.selected():
            if target and target != block_id:
                self.exact_map[block_id] = target
            else:
                self.exact_map.pop(block_id, None)
        self.block_tree.picked.clear()
        self.block_tree.refresh()
        self._show_swaps()

    def action_pick_target(self):
        if not self.block_tree.selected():
            self.log("[WARN] Select one or more blocks in the list first.")
            return
        top = tk.Toplevel(self.root, bg=PANEL)
        top.title("Replace with")
        top.geometry("640x600")
        top.transient(self.root)

        def use(block_id):
            self._set_target(block_id)
            top.destroy()

        picker = BlockGrid(top, None, use)
        picker.toggle = use  # one click chooses the replacement
        picker.pack(fill="both", expand=True, padx=8, pady=8)
        picker.refresh(all_block_ids())
        top.after(100, lambda: top.winfo_exists() and top.grab_set())

    def _make_scrollable_frame(self, parent) -> ttk.Frame:
        canvas = tk.Canvas(parent, highlightthickness=0, height=110, bg=PANEL)
        scrollbar = ttk.Scrollbar(parent, orient="vertical", command=canvas.yview)
        inner = ttk.Frame(canvas)
        inner.bind("<Configure>", lambda e: canvas.configure(scrollregion=canvas.bbox("all")))
        canvas.create_window((0, 0), window=inner, anchor="nw")
        canvas.configure(yscrollcommand=scrollbar.set)
        canvas.pack(side="left", fill="both", expand=True)
        scrollbar.pack(side="right", fill="y")
        return inner

    # ==========================================================================
    # LOGGING & THREAD EXECUTION
    # ==========================================================================

    def log(self, msg: str):
        self.root.after(0, self._append_log, msg)

    def _append_log(self, msg: str):
        self.log_text.configure(state="normal")
        self.log_text.insert("end", msg + "\n")
        self.log_text.see("end")
        self.log_text.configure(state="disabled")

    def _clear_log(self):
        self.log_text.configure(state="normal")
        self.log_text.delete("1.0", "end")
        self.log_text.configure(state="disabled")

    def _run_task(self, fn):
        self.progress.start(12)
        self.state_label.configure(text="\u25cf Working...")

        def wrapper():
            try:
                fn()
            finally:
                self.root.after(0, lambda: (self.progress.stop(), self.state_label.configure(text="\u25cf Ready")))

        threading.Thread(target=wrapper, daemon=True).start()

    def _batch_process_bp(
        self,
        bp_files: list[Path],
        in_root: Path,
        out_root: Path,
        subdir: str,
        mapper_fn,
        wood_label: str | None = None,
    ):
        rename_names = self.rename_paths_var.get()
        also_schem = self.also_export_schem_var.get()
        schem_ver = self.schem_ver_var.get()
        total_swaps = 0

        for bp_path in bp_files:
            rel_path = bp_path.relative_to(in_root)
            eff_rel = rename_wood_in_path(rel_path, wood_label) if (rename_names and wood_label) else rel_path
            target_bp = out_root / subdir / eff_rel
            try:
                swaps = process_bp(
                    bp_path,
                    target_bp,
                    mapper_fn,
                    header_label=wood_label if rename_names else None,
                )
                total_swaps += swaps
                self.log(f"  [OK] {target_bp.relative_to(out_root)} ({swaps} swapped)")
                if also_schem:
                    target_schem = target_bp.with_suffix(".schem")
                    convert_bp_to_schem(
                        target_bp,
                        target_schem,
                        schem_version=schem_ver,
                    )
            except Exception as exc:
                self.log(f"  [ERROR] {rel_path}: {exc}")
        return total_swaps

    # ==========================================================================
    # GUI BUTTON ACTIONS
    # ==========================================================================

    def action_convert_schem(self):
        in_dir = Path(self.in_bp_var.get())
        out_dir = Path(self.out_schem_var.get())
        ver = self.schem_ver_var.get()
        ren = self.schem_rename_var.get()
        rename_label = None if ren == "(Keep Original Name)" else ren

        def task():
            bp_files = sorted(in_dir.rglob("*.bp")) if in_dir.exists() else []
            if not bp_files:
                self.log(f"[WARN] No .bp files found in {in_dir}")
                return
            self.log(f"=== Converting {len(bp_files)} .bp file(s) -> Sponge v{ver} .schem ===")
            ok = 0
            for bp_path in bp_files:
                rel = bp_path.relative_to(in_dir)
                eff_rel = rename_wood_in_path(rel, rename_label) if rename_label else rel
                target = (out_dir / eff_rel).with_suffix(".schem")
                try:
                    w, h, l, pal = convert_bp_to_schem(bp_path, target, schem_version=ver, header_label=rename_label)
                    ok += 1
                    self.log(f"  [OK] {target.name} ({w}x{h}x{l}, {pal} palette entries)")
                except Exception as exc:
                    self.log(f"  [ERROR] {rel}: {exc}")
            self.log(f"Finished: {ok}/{len(bp_files)} converted to {out_dir}\n")

        self._run_task(task)

    def action_all_variants(self):
        in_dir = Path(self.in_wood_var.get())
        out_dir = Path(self.out_wood_var.get())

        def task():
            bp_files = sorted(in_dir.rglob("*.bp")) if in_dir.exists() else []
            if not bp_files:
                self.log(f"[WARN] No .bp files found in {in_dir}")
                return
            self.log(f"=== Generating All 15 Wood Variants for {len(bp_files)} file(s) ===")
            for wood_type, leaves_wood, label in ALL_VARIANT_TARGETS:
                mapper = (
                    (lambda b, lw=leaves_wood, wt=wood_type: map_mixed_block(b, lw, wt))
                    if leaves_wood
                    else (lambda b, wt=wood_type: map_by_structure(b, wt))
                )
                swaps = self._batch_process_bp(bp_files, in_dir, out_dir, label, mapper, wood_label=label)
                self.log(f"  [SUMMARY] {label:<14} -> {swaps} entries swapped")
            self.log("All 15 variants complete!\n")

        self._run_task(task)

    def action_unify_wood(self):
        in_dir = Path(self.in_wood_var.get())
        out_dir = Path(self.out_wood_var.get())
        target_wood = self.unify_wood_var.get()
        leaf = self.unify_poplar_var.get()
        leaf = None if leaf.startswith("(") else leaf
        label = target_wood
        folder = f"{target_wood}_{leaf}_leaves" if leaf else target_wood

        def task():
            bp_files = sorted(in_dir.rglob("*.bp")) if in_dir.exists() else []
            if not bp_files:
                self.log(f"[WARN] No .bp files found in {in_dir}")
                return
            self.log(f"=== Unifying {len(bp_files)} file(s) -> {folder} ===")
            mapper = lambda b: map_mixed_block(b, leaf or target_wood, target_wood)
            self._batch_process_bp(bp_files, in_dir, out_dir, folder, mapper, wood_label=label)
            self.log("Unify task complete!\n")

        self._run_task(task)

    def action_custom_mix(self):
        in_dir = Path(self.in_wood_var.get())
        out_dir = Path(self.out_wood_var.get())
        struct_w = None if self.mix_struct_var.get() == "(Keep Original)" else self.mix_struct_var.get()
        leaves_w = None if self.mix_leaves_var.get() == "(Keep Original)" else self.mix_leaves_var.get()

        if not struct_w and not leaves_w:
            self.log("[WARN] Select at least one Structural Wood or Foliage option.")
            return

        by_suf = {}
        if struct_w:
            by_suf["_wood"] = struct_w
        if leaves_w:
            by_suf["_leaves"] = leaves_w
        label = build_hierarchical_label(by_suf)

        def task():
            bp_files = sorted(in_dir.rglob("*.bp")) if in_dir.exists() else []
            if not bp_files:
                self.log(f"[WARN] No .bp files found in {in_dir}")
                return
            self.log(f"=== Custom Mix ({label}) for {len(bp_files)} file(s) ===")
            self._batch_process_bp(
                bp_files,
                in_dir,
                out_dir,
                f"mix_{label}",
                lambda b: map_mixed_block(b, leaves_w, struct_w),
                wood_label=label,
            )
            self.log("Custom Mix complete!\n")

        self._run_task(task)

    def action_scan_wood_blocks_ui(self):
        in_dir = Path(self.in_wood_var.get())
        bp_files = sorted(in_dir.rglob("*.bp")) if in_dir.exists() else []
        if not bp_files:
            self.log(f"[WARN] No .bp files found in {in_dir}")
            return

        suffixes, exact_ids = scan_wood_blocks(bp_files)
        for child in self.cat_scroll_frame.winfo_children():
            child.destroy()
        self.category_vars.clear()

        for row_idx, suf in enumerate(suffixes):
            ttk.Label(self.cat_scroll_frame, image=Textures.get("oak", suf), compound="left", text="  " + suf.strip("_").replace("_", " ")).grid(row=row_idx, column=0, sticky="w", padx=4, pady=2)
            var = tk.StringVar(value="(Keep)")
            choices = ["(Keep)"] + (ALL_LEAF_CHOICES if suf == "_leaves" else ALL_WOODS)
            WoodPicker(self.cat_scroll_frame, suffix=suf, textvariable=var, values=choices, state="readonly", width=15).grid(
                row=row_idx, column=1, padx=4, pady=2
            )
            self.category_vars[suf] = var

        self.log(f"Scanned {len(bp_files)} file(s): found {len(suffixes)} categories & {len(exact_ids)} exact wood IDs.")

    def action_apply_categories(self):
        choices = {suf: var.get() for suf, var in self.category_vars.items() if var.get() != "(Keep)"}
        if not choices:
            self.log("[WARN] No category changes selected.")
            return
        in_dir = Path(self.in_wood_var.get())
        out_dir = Path(self.out_wood_var.get())
        label = build_hierarchical_label(choices)

        def mapper(block_id: str) -> str:
            suf, is_stripped = detect_suffix(block_id)
            return build_target_block(suf, is_stripped, choices[suf]) if (suf and suf in choices) else block_id

        def task():
            bp_files = sorted(in_dir.rglob("*.bp")) if in_dir.exists() else []
            self.log(f"=== Applying Category Swaps ({label}) ===")
            self._batch_process_bp(bp_files, in_dir, out_dir, f"variant_{label}", mapper, wood_label=label)
            self.log("Category swap complete!\n")

        self._run_task(task)

    def action_apply_exact(self):
        exact_map, by_suf = dict(self.exact_map), {}
        if not exact_map:
            self.log("[WARN] No block changes selected.")
            return
        for target in exact_map.values():
            suffix, _ = detect_suffix(target)
            found = WOOD_NAME_REGEX.search(target)
            if suffix and found:
                by_suf.setdefault(suffix, found.group(1).lower())

        in_dir = Path(self.in_wood_var.get())
        out_dir = Path(self.out_wood_var.get())
        label = build_hierarchical_label(by_suf)

        def task():
            bp_files = sorted(in_dir.rglob("*.bp")) if in_dir.exists() else []
            self.log(f"=== Applying Exact Block Swaps ({label}) ===")
            self._batch_process_bp(
                bp_files, in_dir, out_dir, f"exact_{label}", lambda b: exact_map.get(b, b), wood_label=label if by_suf else None
            )
            self.log("Exact block swap complete!\n")

        self._run_task(task)


ICON_PNG = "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"


def load_fonts():
    """Make the fonts in the fonts folder visible to Tk. Must run before the window is created."""
    import os, shutil, subprocess
    folder = Path(__file__).with_name("fonts")  # works from source and inside the packaged app
    files = [f for f in folder.rglob("*") if f.suffix.lower() in (".ttf", ".otf")]
    if not files:
        return
    try:
        if sys.platform == "win32":
            import ctypes
            for f in files:
                ctypes.windll.gdi32.AddFontResourceExW(str(f.resolve()), 0x10, 0)
        else:  # Linux: install for this user, then refresh the font cache
            target = Path.home() / ".local/share/fonts/krabaratos"
            target.mkdir(parents=True, exist_ok=True)
            new = [f for f in files if not (target / f.name).exists()]
            for f in new:
                shutil.copy(f, target / f.name)
            if new:
                env = {k: v for k, v in os.environ.items() if k != "LD_LIBRARY_PATH"}
                subprocess.run(["fc-cache", "-f", str(target)], env=env, check=False)
    except OSError as exc:
        print(f"Could not load fonts: {exc}")


def launch_gui():
    if getattr(sys, "frozen", False):  # packaged app: keep folders next to the .exe / AppImage
        import os
        os.chdir(Path(os.environ.get("APPIMAGE") or sys.executable).parent)
    global FONT
    try:
        name, size = json.loads(FONT_FILE.read_text(encoding="utf-8"))
        FONT = (str(name), int(size))
    except (OSError, ValueError, TypeError):
        pass  # keep the default
    try:
        use_theme(json.loads(THEME_FILE.read_text(encoding="utf-8")))
    except (OSError, ValueError, TypeError):
        pass  # keep the default
    load_fonts()
    root = tk.Tk()
    import tkinter.font
    for name in ("TkDefaultFont", "TkTextFont", "TkMenuFont", "TkHeadingFont"):
        tkinter.font.nametofont(name).configure(family=FONT[0], size=FONT[1])
    root.iconphoto(True, tk.PhotoImage(data=ICON_PNG))
    app = AxiomToolkitApp(root)
    if FONT[0] not in tkinter.font.families():
        app.log(f"[WARN] Font '{FONT[0]}' was not found, so a system font is shown instead.")
    root.mainloop()


if __name__ == "__main__":
    if "--cli-schem" in sys.argv:
        parser = argparse.ArgumentParser(description="Axiom .bp Asset Toolkit CLI Batch Export")
        parser.add_argument("--cli-schem", action="store_true")
        parser.add_argument("--input-bp", default=INPUT_BP_DIR)
        parser.add_argument("--output-schem", default=OUTPUT_SCHEM_DIR)
        parser.add_argument("--schem-version", type=int, choices=[2, 3], default=2)
        args = parser.parse_args()
        in_p, out_p = Path(args.input_bp), Path(args.output_schem)
        for bp in sorted(in_p.rglob("*.bp")):
            target = (out_p / bp.relative_to(in_p)).with_suffix(".schem")
            convert_bp_to_schem(bp, target, schem_version=args.schem_version)
            print(f"[OK] {target}")
    else:
        launch_gui()

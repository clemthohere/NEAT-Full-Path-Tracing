#!/usr/bin/env python3
# NEAT by clemthohere - https://github.com/clemthohere/NEAT-Full-Path-Tracing | https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing
# Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
"""Material rule table tool for NEAT path tracing (`shaders/paths/rules.hlsli`, PHOTOREALISM_PLAN.md Point 0 step 8 & Point 7).

Parses, validates, regenerates, and inspects the material rule tables (`RULES`, `EDGES`, `MOVES`, `LAYERS`, `SHINES_AS`,
`FINISHES`, `LAYERS_SHINE`) used by `colour.hlsli`, extracts candidate rules from translated resolve shader HLSL dumps,
and joins or diffs `compare.json` reports from `set path_compare on` (Rule 8).

Usage:
  python native/tools/material_rules.py --verify
  python native/tools/material_rules.py --self-test
  python native/tools/material_rules.py --dump [--material ID ...]
  python native/tools/material_rules.py --from-compare path/to/compare.json [--top 16]
  python native/tools/material_rules.py --diff old/compare.json new/compare.json [--top 16]
  python native/tools/material_rules.py --from-hlsl path/to/resolve_shaders_dir [--out candidates.json]
"""
from __future__ import annotations

import argparse
import json
import pathlib
import re
import sys
from dataclasses import dataclass, field

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
DEFAULT_RULES = REPO_ROOT / "native" / "crates" / "hustler-pc" / "shaders" / "paths" / "rules.hlsli"
DEFAULT_COLOUR = REPO_ROOT / "native" / "crates" / "hustler-pc" / "shaders" / "paths" / "colour.hlsli"

# Seed offenders captured on RTX 5080 (Order 026, PHOTOREALISM_WAY_FORWARD.md §9):
SEED_NO_RULE = [0, 27, 47, 84, 118, 287, 315, 320]
SEED_MATTE = [158, 182, 209]

RULE_KINDS = {
    0: "none_or_road_sign",
    1: "picture_and_tint",
    2: "layers",
    3: "four_paint_wall",
    4: "tint",
    5: "far_building",
    6: "person",
    7: "picture_alone",
}

FINISH_KINDS = {
    0: "none",
    1: "metal_rough_picture",
    2: "smooth_only_picture",
    3: "per_part_constants",
    4: "metal_smooth_all_over",
}

LAYER_ROW = 11
ARRAY_RE = re.compile(
    r"static\s+const\s+uint\s+(?P<name>[A-Z_]+)\[(?P<len>\d+)\]\s*=\s*\{(?P<body>[^}]*)\};",
    re.MULTILINE,
)
HEX_RE = re.compile(r"0x([0-9a-fA-F]+)u")


@dataclass
class MaterialRule:
    number: int
    raw_rule: int
    kind: int
    payload: int
    edge_word: int | None
    move_byte: int
    finish_row: int
    finish_word: int
    layer_words: list[int] = field(default_factory=list)
    layer_shine: list[int] = field(default_factory=list)

    @property
    def has_rule(self) -> bool:
        return self.raw_rule != 0

    @property
    def has_finish(self) -> bool:
        if self.kind == 2:
            return bool(self.layer_shine) and any(w != 0xFFFFFFFF for w in self.layer_shine)
        return self.finish_row != 0 and (self.finish_word & 0xFF) != 0


@dataclass
class RuleTables:
    rules: list[int]        # 256 u32s -> 512 u16 material rules
    edges: list[int]        # 64 u32s
    moves: list[int]        # 128 u32s -> 512 u8 UV motion rules
    layers: list[int]       # N * 11 u32s
    shines_as: list[int]    # 128 u32s -> 512 u8 finish row indices
    finishes: list[int]     # 32 u32s
    layers_shine: list[int] # N * 2 u32s

    @property
    def layer_count(self) -> int:
        return len(self.layers) // LAYER_ROW

    def rule_of(self, mat: int) -> int:
        return (self.rules[mat >> 1] >> ((mat & 1) * 16)) & 0xFFFF

    def move_of(self, mat: int) -> int:
        return (self.moves[mat >> 2] >> ((mat & 3) * 8)) & 0xFF

    def finish_row_of(self, mat: int) -> int:
        return (self.shines_as[mat >> 2] >> ((mat & 3) * 8)) & 0xFF

    def decode(self, mat: int) -> MaterialRule:
        if not (0 <= mat < 512):
            raise ValueError(f"material id {mat} out of range 0..511")
        raw = self.rule_of(mat)
        kind = raw & 7
        payload = raw >> 3
        edge_word = self.edges[payload] if kind in (1, 5) and payload < len(self.edges) else None
        move_byte = self.move_of(mat)
        fin_idx = self.finish_row_of(mat)
        fin_word = self.finishes[fin_idx] if fin_idx < len(self.finishes) else 0
        layer_words: list[int] = []
        layer_shine: list[int] = []
        if kind == 2 and payload < self.layer_count:
            at = payload * LAYER_ROW
            layer_words = self.layers[at : at + LAYER_ROW]
            layer_shine = self.layers_shine[payload * 2 : payload * 2 + 2]
        return MaterialRule(
            number=mat,
            raw_rule=raw,
            kind=kind,
            payload=payload,
            edge_word=edge_word,
            move_byte=move_byte,
            finish_row=fin_idx,
            finish_word=fin_word,
            layer_words=layer_words,
            layer_shine=layer_shine,
        )

    def validate(self) -> list[str]:
        """Point 7 table integrity checks: sizes, indices, kind codes, and cross-table bounds."""
        errors: list[str] = []
        if len(self.rules) != 256:
            errors.append(f"RULES length {len(self.rules)} != 256")
        if len(self.edges) != 64:
            errors.append(f"EDGES length {len(self.edges)} != 64")
        if len(self.moves) != 128:
            errors.append(f"MOVES length {len(self.moves)} != 128")
        if len(self.layers) % LAYER_ROW != 0:
            errors.append(f"LAYERS length {len(self.layers)} is not a multiple of {LAYER_ROW}")
        if len(self.shines_as) != 128:
            errors.append(f"SHINES_AS length {len(self.shines_as)} != 128")
        if len(self.finishes) != 32:
            errors.append(f"FINISHES length {len(self.finishes)} != 32")
        if len(self.layers_shine) != 2 * self.layer_count:
            errors.append(f"LAYERS_SHINE length {len(self.layers_shine)} != 2 * {self.layer_count}")

        for idx, fin in enumerate(self.finishes):
            how = fin & 0xFF
            if idx == 0 and fin != 0:
                errors.append(f"FINISHES[0] must be 0, got {fin:#x}")
            if how not in FINISH_KINDS:
                errors.append(f"FINISHES[{idx}] has unknown kind {how}")

        for row in range(self.layer_count):
            head = self.layers[row * LAYER_ROW]
            many = head & 0xFF
            if not (1 <= many <= 3):
                errors.append(f"LAYERS row {row} declares {many} overlay layers (expected 1..3)")

        for mat in range(512):
            raw = self.rule_of(mat)
            kind = raw & 7
            payload = raw >> 3
            if kind in (1, 5) and payload >= len(self.edges):
                errors.append(f"material {mat} kind {kind} edge index {payload} >= {len(self.edges)}")
            if kind == 2 and payload >= self.layer_count:
                errors.append(f"material {mat} layer row {payload} >= {self.layer_count}")
            fin_idx = self.finish_row_of(mat)
            if fin_idx >= len(self.finishes):
                errors.append(f"material {mat} finish row {fin_idx} >= {len(self.finishes)}")
            elif fin_idx != 0 and (self.finishes[fin_idx] & 0xFF) == 0:
                errors.append(f"material {mat} points to empty FINISHES[{fin_idx}]")
        return errors


def parse_rules_hlsli(path: pathlib.Path) -> tuple[RuleTables, str]:
    text = path.read_text(encoding="utf-8")
    arrays: dict[str, list[int]] = {}
    for m in ARRAY_RE.finditer(text):
        name = m.group("name")
        declared = int(m.group("len"))
        values = [int(h, 16) for h in HEX_RE.findall(m.group("body"))]
        if len(values) != declared:
            raise ValueError(f"{name}: declared {declared} entries, found {len(values)}")
        arrays[name] = values
    required = ("RULES", "EDGES", "MOVES", "LAYERS", "SHINES_AS", "FINISHES", "LAYERS_SHINE")
    missing = [k for k in required if k not in arrays]
    if missing:
        raise ValueError(f"missing tables in {path}: {missing}")
    tables = RuleTables(
        rules=arrays["RULES"],
        edges=arrays["EDGES"],
        moves=arrays["MOVES"],
        layers=arrays["LAYERS"],
        shines_as=arrays["SHINES_AS"],
        finishes=arrays["FINISHES"],
        layers_shine=arrays["LAYERS_SHINE"],
    )
    return tables, text


def format_array(values: list[int], width: int, per_line: int) -> str:
    fmt = f"0x{{:0{width}x}}u"
    lines = []
    for i in range(0, len(values), per_line):
        chunk = ", ".join(fmt.format(v) for v in values[i : i + per_line])
        lines.append(f"    {chunk},")
    return "\n".join(lines)


def emit_rules_hlsli(tables: RuleTables, template_text: str) -> str:
    """Regenerates `rules.hlsli` preserving all documentation comments and array formatting."""
    specs = {
        "RULES": (tables.rules, 8, 8),
        "EDGES": (tables.edges, 6, 8),
        "MOVES": (tables.moves, 8, 8),
        "LAYERS": (tables.layers, 8, LAYER_ROW),
        "SHINES_AS": (tables.shines_as, 8, 8),
        "FINISHES": (tables.finishes, 8, 8),
        "LAYERS_SHINE": (tables.layers_shine, 8, 8),
    }

    def repl(m: re.Match[str]) -> str:
        name = m.group("name")
        if name not in specs:
            return m.group(0)
        vals, width, per_line = specs[name]
        body = format_array(vals, width, per_line)
        return f"static const uint {name}[{len(vals)}] = {{\n{body}\n}};"

    return ARRAY_RE.sub(repl, template_text)


# ------------------------------------------------------------ resolve-shader extractor (Point 7)
# Extracts candidate colour/tint/metal/roughness/glow/cut-out slot offsets from translated HLSL resolve programs.
TEX_SAMPLE_RE = re.compile(r"ResourceDescriptorHeap\[[^\]]*?(?:list\s*\+\s*(\d+)u?|\[\s*(\d+)\s*\])[^\]]*\]\.Sample", re.IGNORECASE)
CONST_LOAD_RE = re.compile(r"(?:matReal|asfloat\([^)]*Load)\([^)]*\+\s*(\d+)u?", re.IGNORECASE)
CLIP_RE = re.compile(r"\b(?:discard|clip\s*\()", re.IGNORECASE)
EMISSIVE_RE = re.compile(r"\b(?:emissive|glow|selfIllum|gShines)\b", re.IGNORECASE)
PALETTE_RE = re.compile(r"\b(?:palette|tint|Texture1D)\b", re.IGNORECASE)


def extract_from_hlsl_source(material_id: int, source: str) -> dict:
    """Heuristic extractor for a translated engine resolve shader -> candidate rule summary."""
    tex_slots = sorted({int(a or b) for a, b in TEX_SAMPLE_RE.findall(source)})
    const_offsets = sorted({int(o) for o in CONST_LOAD_RE.findall(source)})
    has_cutout = bool(CLIP_RE.search(source))
    has_glow = bool(EMISSIVE_RE.search(source))
    has_tint = bool(PALETTE_RE.search(source))
    has_metal_rough = len(tex_slots) >= 2
    kind = 1 if (tex_slots and has_tint) else (7 if tex_slots else (4 if has_tint else 0))
    return {
        "material": material_id,
        "suggested_kind": kind,
        "suggested_kind_name": RULE_KINDS[kind],
        "texture_offsets": tex_slots,
        "constant_offsets": const_offsets,
        "has_tint": has_tint,
        "has_metal_rough_candidate": has_metal_rough,
        "has_glow": has_glow,
        "has_cutout": has_cutout,
    }


def scan_hlsl_dir(folder: pathlib.Path) -> list[dict]:
    out = []
    for path in sorted(folder.rglob("*.hlsl")):
        m = re.search(r"(\d+)", path.stem)
        if not m:
            continue
        mat_id = int(m.group(1))
        if not (0 <= mat_id < 512):
            continue
        info = extract_from_hlsl_source(mat_id, path.read_text(encoding="utf-8", errors="replace"))
        info["source"] = str(path)
        out.append(info)
    return out


# ------------------------------------------------------------ compare.json reporting & diff (Rule 8)
def load_compare(path: pathlib.Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def report_compare_against_rules(data: dict, tables: RuleTables, top: int) -> list[str]:
    lines = [
        f"frame={data.get('frame')} total={data.get('total_pixels')} "
        f"missing={data.get('missing_pixels')} ({data.get('missing_pct', 0.0):.2f}%)",
    ]
    rows = data.get("materials") or data.get("worst_16") or []
    for r in rows[:top]:
        mat = r.get("material")
        if mat is None:
            tag = "miss (no geometry)"
        else:
            decoded = tables.decode(int(mat))
            tag = f"mat {mat:3d} [{RULE_KINDS[decoded.kind]}, fin={FINISH_KINDS[decoded.finish_word & 0xFF]}]"
        lines.append(
            f"  {tag:44s} px={r['pixels']:7d} miss={r['missing_pct']:5.1f}% "
            f"col={r['colour_off']:.3f} nrm={r['normal_off']:.3f} met={r['metal_off']:.3f} rgh={r['rough_off']:.3f}"
        )
    return lines


def diff_compares(old_data: dict, new_data: dict, top: int) -> list[str]:
    old_map = {r.get("material"): r for r in (old_data.get("materials") or old_data.get("worst_16") or [])}
    new_map = {r.get("material"): r for r in (new_data.get("materials") or new_data.get("worst_16") or [])}
    all_keys = sorted(set(old_map) | set(new_map), key=lambda k: (-1 if k is None else k))
    deltas = []
    for k in all_keys:
        o, n = old_map.get(k), new_map.get(k)
        oscore = o["score"] if o else 0.0
        nscore = n["score"] if n else 0.0
        deltas.append((nscore - oscore, k, o, n))
    deltas.sort(key=lambda x: -abs(x[0]))
    om, nm = old_data.get("missing_pct", 0.0), new_data.get("missing_pct", 0.0)
    lines = [f"missing_pct: {om:.3f}% -> {nm:.3f}% ({nm - om:+.3f}%)"]
    for delta, k, o, n in deltas[:top]:
        label = "miss" if k is None else f"mat {k:3d}"
        oc = o["colour_off"] if o else 0.0
        nc = n["colour_off"] if n else 0.0
        omp = o["missing_pct"] if o else 0.0
        nmp = n["missing_pct"] if n else 0.0
        lines.append(f"  {label:8s} score {delta:+9.1f}  miss {omp:5.1f}%->{nmp:5.1f}%  col {oc:.3f}->{nc:.3f}")
    return lines


def self_test(rules_path: pathlib.Path) -> None:
    tables, original = parse_rules_hlsli(rules_path)
    errors = tables.validate()
    assert not errors, f"table validation failed: {errors}"
    regenerated = emit_rules_hlsli(tables, original)
    assert regenerated == original, "regenerated rules.hlsli differs from source!"

    # Verify known material counts and RTX 5080 seed list status.
    ruled = sum(1 for m in range(512) if tables.decode(m).has_rule)
    shone = sum(1 for m in range(512) if tables.decode(m).has_finish)
    assert ruled >= 170, f"expected >= 170 ruled materials, got {ruled}"
    assert shone >= 50, f"expected >= 50 finished materials, got {shone}"

    # Verify HLSL extractor on a synthetic resolve shader snippet.
    sample_hlsl = """
    float4 c = ResourceDescriptorHeap[list + 0u].Sample(s0, uv);
    float4 m = ResourceDescriptorHeap[list + 16u].Sample(s0, uv);
    float3 tint = palette.Load(int2(idx, 0)).rgb;
    float sheen = matReal(constants + 48u);
    if (c.a < 0.5) discard;
    """
    ext = extract_from_hlsl_source(27, sample_hlsl)
    assert ext["suggested_kind"] == 1
    assert ext["texture_offsets"] == [0, 16]
    assert ext["constant_offsets"] == [48]
    assert ext["has_tint"] and ext["has_cutout"] and ext["has_metal_rough_candidate"]

    # Verify compare.json report + diff helpers.
    old_c = {
        "frame": 10, "total_pixels": 1000, "missing_pixels": 100, "missing_pct": 10.0,
        "materials": [
            {"material": None, "pixels": 100, "missing": 100, "missing_pct": 100.0, "matched": 0, "colour_off": 0.0, "normal_off": 0.0, "metal_off": 0.0, "rough_off": 0.0, "score": 100.0},
            {"material": 27, "pixels": 900, "missing": 0, "missing_pct": 0.0, "matched": 900, "colour_off": 0.4, "normal_off": 0.1, "metal_off": 0.2, "rough_off": 0.3, "score": 630.0},
        ],
    }
    new_c = {
        "frame": 20, "total_pixels": 1000, "missing_pixels": 40, "missing_pct": 4.0,
        "materials": [
            {"material": None, "pixels": 40, "missing": 40, "missing_pct": 100.0, "matched": 0, "colour_off": 0.0, "normal_off": 0.0, "metal_off": 0.0, "rough_off": 0.0, "score": 40.0},
            {"material": 27, "pixels": 960, "missing": 0, "missing_pct": 0.0, "matched": 960, "colour_off": 0.05, "normal_off": 0.1, "metal_off": 0.02, "rough_off": 0.04, "score": 124.8},
        ],
    }
    rep = report_compare_against_rules(old_c, tables, 16)
    assert any("mat  27" in line for line in rep)
    diff = diff_compares(old_c, new_c, 16)
    assert "10.000% -> 4.000%" in diff[0]
    print(f"OK: rules.hlsli verified byte-exact ({ruled}/512 colour rules, {shone}/512 finish rules, {tables.layer_count} layer rows)")


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--rules", type=pathlib.Path, default=DEFAULT_RULES)
    p.add_argument("--verify", action="store_true", help="validate tables and check byte-exact regeneration of rules.hlsli")
    p.add_argument("--self-test", action="store_true", help="run full verification and unit self-tests")
    p.add_argument("--dump", action="store_true", help="print decoded rules (all, or filtered by --material)")
    p.add_argument("--material", type=int, nargs="*", help="specific material IDs for --dump")
    p.add_argument("--from-compare", type=pathlib.Path, help="rank materials from compare.json alongside current rules.hlsli")
    p.add_argument("--diff", type=pathlib.Path, nargs=2, metavar=("OLD", "NEW"), help="diff two compare.json runs")
    p.add_argument("--from-hlsl", type=pathlib.Path, help="scan translated resolve HLSL directory for candidate rules")
    p.add_argument("--out", type=pathlib.Path, help="optional JSON output path for --from-hlsl")
    p.add_argument("--top", type=int, default=16)
    args = p.parse_args()

    if args.self_test:
        self_test(args.rules)
        return

    tables, original = parse_rules_hlsli(args.rules)
    if args.verify:
        errors = tables.validate()
        if errors:
            sys.exit("VALIDATION FAILED:\n  " + "\n  ".join(errors))
        if emit_rules_hlsli(tables, original) != original:
            sys.exit("REGENERATION MISMATCH: emitted rules.hlsli differs from disk")
        ruled = sum(1 for m in range(512) if tables.decode(m).has_rule)
        shone = sum(1 for m in range(512) if tables.decode(m).has_finish)
        print(f"OK: {args.rules.name} valid and byte-exact ({ruled}/512 ruled, {shone}/512 finished, {tables.layer_count} layer rows)")
        return

    if args.diff:
        for line in diff_compares(load_compare(args.diff[0]), load_compare(args.diff[1]), args.top):
            print(line)
        return

    if args.from_compare:
        for line in report_compare_against_rules(load_compare(args.from_compare), tables, args.top):
            print(line)
        return

    if args.from_hlsl:
        found = scan_hlsl_dir(args.from_hlsl)
        payload = json.dumps(found, indent=2)
        if args.out:
            args.out.write_text(payload + "\n", encoding="utf-8")
            print(f"Wrote {len(found)} candidates to {args.out}")
        else:
            print(payload)
        return

    if args.dump:
        ids = args.material if args.material else [m for m in range(512) if tables.decode(m).has_rule]
        for m in ids:
            r = tables.decode(m)
            print(
                f"mat {m:3d}: rule={r.raw_rule:#06x} ({RULE_KINDS[r.kind]}, payload={r.payload}) "
                f"move={r.move_byte:#04x} finish_row={r.finish_row} ({FINISH_KINDS[r.finish_word & 0xFF]})"
            )
        return

    p.print_help()


if __name__ == "__main__":
    main()

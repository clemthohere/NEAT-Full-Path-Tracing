// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Full-Path-Tracing | https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.

//! Unit tests for Point 7 (Materials): `rules.hlsli` table integrity, `026` offender fixes,
//! `OFF_COATS` zero-VRAM header placement, mirror normal-map analytical TBN & horizon guards,
//! and dual-layer clearcoat energy conservation.

use std::path::Path;

fn read_path_shader(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("shaders/paths").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).replace('\r', "")
}

fn parse_u32_array(src: &str, name: &str) -> Vec<u32> {
    let needle = format!("static const uint {name}[");
    let start = src.find(&needle).unwrap_or_else(|| panic!("missing array {name}"));
    let body_start = src[start..].find('{').unwrap() + start + 1;
    let body_end = src[body_start..].find("};").unwrap() + body_start;
    src[body_start..body_end]
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|tok| tok.starts_with("0x") || tok.starts_with("0X"))
        .map(|tok| {
            let hex = tok.trim_start_matches("0x").trim_start_matches("0X").trim_end_matches('u');
            u32::from_str_radix(hex, 16).unwrap_or_else(|e| panic!("bad hex {tok} in {name}: {e}"))
        })
        .collect()
}

fn parse_define_u32(src: &str, name: &str) -> u32 {
    let needle = format!("#define {name} ");
    let line = src.lines().find(|l| l.starts_with(&needle)).unwrap_or_else(|| panic!("missing #define {name}"));
    let tok = line[needle.len()..].split_whitespace().next().unwrap().trim_end_matches('u');
    tok.parse::<u32>().unwrap_or_else(|e| panic!("bad u32 {tok} for {name}: {e}"))
}

fn rule_of(rules: &[u32], number: usize) -> u32 {
    (rules[number >> 1] >> ((number & 1) * 16)) & 0xffff
}

fn shine_of(shines: &[u32], number: usize) -> usize {
    ((shines[number >> 2] >> ((number & 3) * 8)) & 0xff) as usize
}

fn normal_slot_of(shines: &[u32], finishes: &[u32], number: usize) -> u32 {
    if number >= 512 {
        return 0;
    }
    let row = finishes[shine_of(shines, number) & 31];
    let how = row & 255;
    let pic = (row >> 8) & 255;
    if (how == 1 || how == 4) && pic >= 1 { pic + 1 } else { 0 }
}

#[test]
fn rules_table_integrity_and_bounds() {
    let src = read_path_shader("rules.hlsli");
    let rules = parse_u32_array(&src, "RULES");
    let edges = parse_u32_array(&src, "EDGES");
    let moves = parse_u32_array(&src, "MOVES");
    let layers = parse_u32_array(&src, "LAYERS");
    let shines = parse_u32_array(&src, "SHINES_AS");
    let finishes = parse_u32_array(&src, "FINISHES");
    let layers_shine = parse_u32_array(&src, "LAYERS_SHINE");

    assert_eq!(rules.len(), 256);
    assert_eq!(edges.len(), 64);
    assert_eq!(moves.len(), 128);
    assert_eq!(layers.len(), 209);
    assert_eq!(shines.len(), 128);
    assert_eq!(finishes.len(), 32);
    assert_eq!(layers_shine.len(), 38);

    let layer_rows = layers.len() / 11;
    assert_eq!(layer_rows, 19);
    assert_eq!(layers_shine.len(), layer_rows * 2);

    let mut ruled_count = 0usize;
    let mut shone_count = 0usize;
    let mut normal_mapped_count = 0usize;

    for n in 0..512 {
        let r = rule_of(&rules, n);
        let kind = r & 7;
        let hi = (r >> 3) as usize;
        if r != 0 {
            ruled_count += 1;
        }
        match kind {
            1 | 5 => assert!(hi < edges.len(), "material {n} EDGES index {hi} out of bounds"),
            2 => assert!(hi < layer_rows, "material {n} LAYERS row {hi} out of bounds"),
            _ => {}
        }

        let sh = shine_of(&shines, n);
        assert!(sh < finishes.len(), "material {n} SHINES_AS row {sh} out of bounds");
        if sh != 0 {
            shone_count += 1;
            let fin = finishes[sh];
            let how = fin & 255;
            assert!((1..=4).contains(&how), "material {n} FINISHES[{sh}] has invalid how={how}");
            let norm_slot = normal_slot_of(&shines, &finishes, n);
            if norm_slot != 0 {
                let pic = (fin >> 8) & 255;
                assert_eq!(norm_slot, pic + 1, "material {n} normal slot must follow spec slot");
                normal_mapped_count += 1;
            }
        }
    }

    assert!(ruled_count >= 177, "expected at least 177 ruled materials, got {ruled_count}");
    assert!(shone_count >= 56, "expected at least 56 shone materials (54 baseline + 158 + 358), got {shone_count}");
    assert!(normal_mapped_count >= 48, "expected at least 48 mirror-normal-mapped materials, got {normal_mapped_count}");
}

#[test]
fn offender_material_rules_and_guards() {
    let rules_src = read_path_shader("rules.hlsli");
    let colour_src = read_path_shader("colour.hlsli");
    let trace_src = read_path_shader("trace.hlsl");

    let rules = parse_u32_array(&rules_src, "RULES");
    let shines = parse_u32_array(&rules_src, "SHINES_AS");
    let finishes = parse_u32_array(&rules_src, "FINISHES");

    // 158 (026 taken_for_matte) and sibling 358 match hi=8 (45, 122, 238) -> SHINES_AS row 8 (FINISHES[8] = 0x00190401).
    for &mat in &[45usize, 122, 238, 158, 358] {
        assert_eq!(rule_of(&rules, mat), 0x0041, "material {mat} must share hi=8 rule 0x0041");
        assert_eq!(shine_of(&shines, mat), 8, "material {mat} must use SHINES_AS row 8");
        assert_eq!(normal_slot_of(&shines, &finishes, mat), 5, "material {mat} normal slot must be 5");
    }
    assert_eq!(finishes[8], 0x0019_0401);

    // 27 and 287 (026 materials_without_a_rule) already have valid rules + how=3 FINISHES rows;
    // said() must not flag ruled materials as unruled when per-part rows == 0xffffffffu.
    assert_eq!(rule_of(&rules, 27), 0x0004);
    assert_eq!(finishes[shine_of(&shines, 27)] & 255, 3);
    assert_eq!(rule_of(&rules, 287), 0x0087);
    assert_eq!(finishes[shine_of(&shines, 287)] & 255, 3);
    assert!(colour_src.contains("rows == 0xffffffffu && ruleOf(number & 511u) == 0u"));
    assert!(colour_src.contains("else if (!said(number, instance, 60u, its))"));

    // 84 (hair shell) must short-circuit before titleColour() so it never calls unruled(84).
    let hair_pos = trace_src.find("if (head.x >> 22 == 84u)").expect("hair 84 short-circuit missing");
    let title_pos = trace_src.find("ruled = titleColour(").expect("titleColour call missing");
    assert!(hair_pos < title_pos, "material 84 hair short-circuit must run before titleColour()");

    // Optional texture reads (sheenOf, layered mask 220, EDGES wear 278/122/77/203) must preserve gAmiss & gAmissOf.
    assert!(colour_src.contains("uint amiss = gAmiss, amissOf = gAmissOf;"));
    assert!(colour_src.contains("uint amissM = gAmiss, amissOfM = gAmissOf;"));
    assert!(colour_src.contains("uint amissW = gAmiss, amissOfW = gAmissOf;"));
}

#[test]
fn off_coats_fits_unused_header_gap_with_zero_vram_delta() {
    let shared = read_path_shader("shared.hlsli");
    let off_worn = parse_define_u32(&shared, "OFF_WORN");
    let off_coats = parse_define_u32(&shared, "OFF_COATS");
    let coats = parse_define_u32(&shared, "COATS");
    let off_met = parse_define_u32(&shared, "OFF_MET");
    let off_fg = parse_define_u32(&shared, "OFF_FG");

    assert_eq!(off_worn, 10368);
    assert_eq!(off_coats, 10432);
    assert_eq!(coats, 256);
    assert_eq!(off_coats + coats * 8, off_met);
    assert_eq!(off_met, 12480);
    assert_eq!(off_fg, 65536, "OFF_FG must remain 65536 for 0 MiB VRAM delta");
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let l = dot3(v, v).sqrt();
    [v[0] / l, v[1] / l, v[2] / l]
}

/// CPU mirror of `mirrorNormal()` in `shaders/paths/trace.hlsl`.
fn eval_mirror_normal(
    n: [f32; 3],
    geom_n: [f32; 3],
    d: [f32; 3],
    t_dist: f32,
    spread: f32,
    e1: [f32; 3],
    e2: [f32; 3],
    uv_e: [f32; 2],
    uv_f: [f32; 2],
    ns_xy: [f32; 2],
) -> [f32; 3] {
    const MIRROR_NORM_FAR: f32 = 15.0;
    if !(t_dist < MIRROR_NORM_FAR) || !(spread < 0.1) {
        return n;
    }
    let det = uv_e[0] * uv_f[1] - uv_e[1] * uv_f[0];
    if !(det.abs() > 1e-8) || !det.is_finite() {
        return n;
    }
    let inv_det = 1.0 / det;
    let t_raw = [
        (uv_f[1] * e1[0] - uv_e[1] * e2[0]) * inv_det,
        (uv_f[1] * e1[1] - uv_e[1] * e2[1]) * inv_det,
        (uv_f[1] * e1[2] - uv_e[1] * e2[2]) * inv_det,
    ];
    let b_raw = [
        (-uv_f[0] * e1[0] + uv_e[0] * e2[0]) * inv_det,
        (-uv_f[0] * e1[1] + uv_e[0] * e2[1]) * inv_det,
        (-uv_f[0] * e1[2] + uv_e[0] * e2[2]) * inv_det,
    ];
    let nt = dot3(n, t_raw);
    let mut t = [t_raw[0] - n[0] * nt, t_raw[1] - n[1] * nt, t_raw[2] - n[2] * nt];
    let tl = dot3(t, t);
    if !(tl > 1e-10) || !tl.is_finite() {
        return n;
    }
    let inv_tl = 1.0 / tl.sqrt();
    t = [t[0] * inv_tl, t[1] * inv_tl, t[2] * inv_tl];
    let mut b = cross3(n, t);
    if dot3(b, b_raw) < 0.0 {
        b = [-b[0], -b[1], -b[2]];
    }

    let mut nxy = [ns_xy[0] * 2.0 - 1.0, ns_xy[1] * 2.0 - 1.0];
    let mut len2 = nxy[0] * nxy[0] + nxy[1] * nxy[1];
    if !nxy[0].is_finite() || !nxy[1].is_finite() || len2 >= 0.98 {
        return n;
    }
    let fade = ((MIRROR_NORM_FAR - t_dist) / 3.0).clamp(0.0, 1.0);
    nxy = [nxy[0] * fade, nxy[1] * fade];
    len2 = nxy[0] * nxy[0] + nxy[1] * nxy[1];
    if len2 > 0.7225 {
        let s = 0.85 / len2.sqrt();
        nxy = [nxy[0] * s, nxy[1] * s];
        len2 = 0.7225;
    }
    let nz = (1.0 - len2).max(1e-4).sqrt();
    let mut mapped = normalize3([
        t[0] * nxy[0] + b[0] * nxy[1] + n[0] * nz,
        t[1] * nxy[0] + b[1] * nxy[1] + n[1] * nz,
        t[2] * nxy[0] + b[2] * nxy[1] + n[2] * nz,
    ]);
    let neg_d = [-d[0], -d[1], -d[2]];
    let nd = dot3(mapped, neg_d);
    if nd < 0.05 {
        mapped = normalize3([
            mapped[0] - d[0] * (0.05 - nd),
            mapped[1] - d[1] * (0.05 - nd),
            mapped[2] - d[2] * (0.05 - nd),
        ]);
    }
    if !mapped.iter().all(|v| v.is_finite()) || dot3(mapped, geom_n) < 0.35 || dot3(mapped, neg_d) < 0.02 {
        return n;
    }
    mapped
}

#[test]
fn mirror_normal_tbn_distance_fade_and_hemisphere_guards() {
    let n = [0.0, 0.0, 1.0];
    let d = normalize3([0.0, 0.2, -1.0]);
    let e1 = [1.0, 0.0, 0.0];
    let e2 = [0.0, 1.0, 0.0];
    let uv_e = [1.0, 0.0];
    let uv_f = [0.0, 1.0];

    // Flat normal map (0.5, 0.5) is an exact identity.
    let flat = eval_mirror_normal(n, n, d, 5.0, 0.01, e1, e2, uv_e, uv_f, [0.5, 0.5]);
    assert!((flat[0]).abs() < 1e-6 && (flat[1]).abs() < 1e-6 && (flat[2] - 1.0).abs() < 1e-6);

    // Degenerate/black (0,0) or saturated (1,1) texels are safely ignored.
    assert_eq!(eval_mirror_normal(n, n, d, 5.0, 0.01, e1, e2, uv_e, uv_f, [0.0, 0.0]), n);
    assert_eq!(eval_mirror_normal(n, n, d, 5.0, 0.01, e1, e2, uv_e, uv_f, [1.0, 1.0]), n);

    // Brick relief at 5 m tilts cleanly along +X (+T).
    let relief = eval_mirror_normal(n, n, d, 5.0, 0.01, e1, e2, uv_e, uv_f, [0.75, 0.5]);
    assert!((relief[0] - 0.5).abs() < 1e-5, "expected +0.5 X tilt, got {relief:?}");
    assert!((dot3(relief, relief) - 1.0).abs() < 1e-5);

    // Mirrored UV (negative determinant) flips +V bitangent cleanly.
    let flipped = eval_mirror_normal(n, n, d, 5.0, 0.01, e1, e2, [1.0, 0.0], [0.0, -1.0], [0.5, 0.75]);
    assert!((flipped[1] + 0.5).abs() < 1e-5, "mirrored UV must flip bitangent, got {flipped:?}");

    // Smooth fade 12..15 m and zero perturbation at >= 15 m or wide spread >= 0.1.
    let mid = eval_mirror_normal(n, n, d, 13.5, 0.01, e1, e2, uv_e, uv_f, [0.75, 0.5]);
    assert!((mid[0] - 0.25).abs() < 1e-5, "expected 50% fade at 13.5 m, got {mid:?}");
    assert_eq!(eval_mirror_normal(n, n, d, 15.0, 0.01, e1, e2, uv_e, uv_f, [0.75, 0.5]), n);
    assert_eq!(eval_mirror_normal(n, n, d, 5.0, 0.15, e1, e2, uv_e, uv_f, [0.75, 0.5]), n);

    // Extreme grazing ray + steep relief stays in geometric hemisphere and view-facing half-space.
    let grazing_d = normalize3([0.99, 0.0, -0.14]);
    let guarded = eval_mirror_normal(n, n, grazing_d, 4.0, 0.01, e1, e2, uv_e, uv_f, [0.95, 0.5]);
    assert!(dot3(guarded, n) >= 0.35);
    assert!(dot3(guarded, [-grazing_d[0], -grazing_d[1], -grazing_d[2]]) >= 0.02);
}

#[test]
fn clearcoat_dual_layer_energy_conservation_and_lobe_behaviour() {
    // Sweep viewing angle, metalness, roughness, clearcoat weight/roughness/F0, and albedo.
    for nv_i in 1..=20 {
        let nv = nv_i as f32 / 20.0;
        let k5 = (1.0 - nv).powi(5);
        for &metal in &[0.0f32, 0.5, 0.9, 1.0] {
            for &base_rough in &[0.05f32, 0.35, 0.8] {
                for &coat_w in &[0.0f32, 0.5, 1.0] {
                    for &coat_f0 in &[0.02f32, 0.04] {
                        let albedo = [0.75f32, 0.12, 0.08];
                        let f_coat = coat_w * (coat_f0 + (1.0 - coat_f0) * k5);
                        let under_t = 1.0 - f_coat;
                        assert!((0.0..=1.0).contains(&f_coat));
                        assert!((0.0..=1.0).contains(&under_t));

                        for c in 0..3 {
                            let f0_base = 0.04 * (1.0 - metal) + albedo[c] * metal;
                            let f_base = f0_base + ((1.0 - base_rough).max(f0_base) - f0_base) * k5;
                            let f_base_eff = under_t * f_base;
                            let f_total = (f_coat + f_base_eff).clamp(0.0, 1.0);
                            let diff = albedo[c] * (1.0 - metal) * (1.0 - f_total);
                            assert!(f_total <= 1.0 + 1e-6, "specular energy > 1: {f_total}");
                            assert!(f_total + diff <= 1.0 + 1e-6, "total energy > 1: {}", f_total + diff);
                        }
                    }
                }
            }
        }
    }

    // Grazing-angle dielectric clearcoat over red metallic paint approaches neutral white Fresnel (not tinted red).
    let nv_grazing = 0.02f32;
    let k5 = (1.0 - nv_grazing).powi(5);
    let f_coat = 0.04 + 0.96 * k5;
    let under_t = 1.0 - f_coat;
    let red_metal = [0.75f32, 0.05, 0.05];
    let f_total: [f32; 3] = red_metal.map(|a| {
        let f0 = 0.04 * 0.1 + a * 0.9;
        let f_base = f0 + ((1.0 - 0.35f32).max(f0) - f0) * k5;
        (f_coat + under_t * f_base).clamp(0.0, 1.0)
    });
    assert!(f_total[0] > 0.9 && f_total[1] > 0.9 && f_total[2] > 0.9, "grazing clearcoat must be near-neutral white: {f_total:?}");
    assert!((f_total[0] - f_total[2]).abs() < 0.05, "grazing clearcoat must not tint strongly red: {f_total:?}");
}

#[test]
fn coat_table_pack_unpack_and_expiry() {
    let pack = |tag_shifted: u32, rough: f32, water: bool, mat: u32, share: f32, tick: u32| -> (u32, u32) {
        let r7 = ((rough.clamp(0.0, 1.0) * 126.0 + 0.5) as u32).min(127);
        let s6 = ((share.clamp(0.0, 1.0) * 62.0 + 0.5) as u32).min(63);
        let w0 = (tag_shifted & !0xff) | (r7 << 1) | u32::from(water);
        let w1 = (mat & 1023) | (s6 << 10) | ((tick & 0xffff) << 16);
        (w0, w1)
    };
    let unpack = |w0: u32, w1: u32, tag_shifted: u32, mat: u32, now_tick: u32| -> Option<(f32, f32, f32, bool)> {
        if ((w0 ^ tag_shifted) >> 8) != 0 || (w1 & 1023) != mat {
            return None;
        }
        let age = now_tick.wrapping_sub(w1 >> 16) & 0xffff;
        let share = ((w1 >> 10) & 63) as f32 / 63.0;
        if age > 120 || share < 0.35 {
            return None;
        }
        let water = (w0 & 1) != 0;
        let rough = (((w0 >> 1) & 127) as f32 / 127.0).clamp(0.02, 0.85);
        let f0 = if water { 0.02 } else { 0.04 };
        let weight = ((share - 0.35) / 0.45).clamp(0.0, 1.0);
        Some((weight, rough, f0, water))
    };

    let tag = 0x1234_5600u32;
    let (w0, w1) = pack(tag, 0.12, true, 122, 0.9, 500);
    let (weight, rough, f0, water) = unpack(w0, w1, tag, 122, 520).expect("valid wet coat entry");
    assert!(water && (f0 - 0.02).abs() < 1e-6);
    assert!((rough - 0.12).abs() < 0.02);
    assert!(weight > 0.95);

    // Varnished wood uses f0 = 0.04.
    let (v0, v1) = pack(tag, 0.20, false, 77, 0.8, 100);
    let (_, _, vf0, vwater) = unpack(v0, v1, tag, 77, 150).expect("valid varnish coat entry");
    assert!(!vwater && (vf0 - 0.04).abs() < 1e-6);

    // Stale entry expires cleanly after > 120 ticks (e.g. rain dried up).
    assert!(unpack(w0, w1, tag, 122, 621).is_none());
    // Mismatched tag or material ID is rejected.
    assert!(unpack(w0, w1, tag ^ 0x100, 122, 520).is_none());
    assert!(unpack(w0, w1, tag, 123, 520).is_none());
}

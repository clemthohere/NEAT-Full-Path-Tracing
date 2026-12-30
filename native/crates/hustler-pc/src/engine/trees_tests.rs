use super::*;

#[test]
fn primary_tree_keys_only() {
    let keys = &tree_keys::TREES;
    assert_eq!(keys.len(), 403);
    assert!(keys.windows(2).all(|a| a[0] < a[1]));
    for key in [0xd54aaff52fb779d4, 0x180d045c67d3186b, 0x864a2d1a6219793f] {
        assert!(keys.binary_search(&key).is_ok());
    }
    for proxy in [0xa8d4a1bce1a05953, 0x2d44c0310b64cae6, 0x654053d6ee2187c9] {
        assert!(keys.binary_search(&proxy).is_err());
    }
}

#[test]
fn finite_ends_preserve_high_when_doubling_would_fail() {
    for (end, high, ultra) in [
        (9998.0, 1.5, 2.0),
        (91.0, 1.5, 2.0),
        (90.0, 1.5, 1.5),
        (80.0, 1.5, 1.5),
        (67.5, 1.0, 1.0),
        (40.0, 1.0, 1.0),
        (f32::NAN, 1.0, 1.0),
        (f32::INFINITY, 1.0, 1.0),
    ] {
        let d = [18.0, 30.0, 45.0, end];
        assert_eq!(best_fit(&d, 3, 1.0), 1.0);
        assert_eq!(best_fit(&d, 3, 1.5), high);
        assert_eq!(best_fit(&d, 3, 2.0), ultra);
    }
    assert_eq!(best_fit(&[10.0, 17.0, 0.0, 0.0], 1, 2.0), 1.5);
    assert_eq!(best_fit(&[10.0, 20.0, 30.0, 0.0], 2, 2.0), 1.0);
}

#[test]
fn invalid_inputs_keep_stock() {
    let royal = [18.0, 30.0, 45.0, 9998.0];
    assert_eq!(best_fit(&royal, 0, 2.0), 1.0);
    assert_eq!(best_fit(&royal, 4, 2.0), 1.0);
    assert_eq!(best_fit(&royal, 3, f32::NAN), 1.0);
    assert_eq!(best_fit(&[0.0, 15.0, 30.0, 9998.0], 3, 2.0), 1.0);
    assert_eq!(best_fit(&royal, 3, 1.0), 1.0);
    assert_eq!(best_fit(&royal, 3, 3.0), 1.0);
    assert_eq!(best_fit(&[18.0, 18.0, 45.0, 9998.0], 3, 2.0), 1.0);
    assert_eq!(best_fit(&[18.0, 30.0, 25.0, 9998.0], 3, 2.0), 1.0);
}

#[test]
fn a_lookup_without_a_selector_slot_or_object_keeps_stock() {
    let mesh = [0u8; 0x100];
    let obj = [0u8; 0x200];
    for last in [0, 4, 9] {
        assert_eq!(
            unsafe { factor::<CURRENT>(0, obj.as_ptr(), mesh.as_ptr(), last) },
            1.0
        );
    }
    assert_eq!(
        unsafe { factor::<CURRENT>(0, std::ptr::null(), mesh.as_ptr(), 2) },
        1.0
    );
    assert_eq!(
        unsafe { factor::<CURRENT>(0, obj.as_ptr(), std::ptr::null(), 2) },
        1.0
    );
}

#[test]
fn only_the_retail_build_is_supported() {
    assert!(supported(BUILD));
    assert!(supported(&BUILD.to_ascii_uppercase()));
    assert!(!supported(&"0".repeat(64)));
    assert!(!supported(""));
    assert!(!supported(&BUILD[1..]));
}

#[test]
fn an_image_that_is_not_the_retail_one_is_left_untouched_and_the_hook_stays_inactive() {
    let image = vec![0u8; 0x0770_0000];
    assert!(!unsafe { install_at(image.as_ptr() as usize, 2.0, None) }.unwrap());
    assert!(image.iter().all(|&b| b == 0));
}

#[test]
fn only_high_and_ultra_extend_reach_by_default() {
    for (quality, expected) in [
        (None, 1.0),
        (Some(0.0), 1.0),
        (Some(1.0), 1.0),
        (Some(2.0), 1.5),
        (Some(3.0), 2.0),
        (Some(4.0), 1.0),
        (Some(f64::NAN), 1.0),
    ] {
        for raw in [None, Some("auto"), Some("3x"), Some("NaN"), Some("")] {
            assert_eq!(initial_reach(quality, raw), expected);
            assert_eq!(multiplier(raw), None);
        }
        for raw in ["0", " off ", "1", "1X", "game", "stock", "false"] {
            assert_eq!(initial_reach(quality, Some(raw)), 1.0);
        }
        for (raw, times) in [(" 1.5x ", 1.5), ("1.5", 1.5), ("2X", 2.0), ("2", 2.0)] {
            assert_eq!(initial_reach(quality, Some(raw)), times);
        }
    }
}

#[test]
fn handoff_uses_the_verified_constants_and_only_extended_reach_hooks_the_map() {
    let target =
        |code: [u8; 8]| HANDOFF + 8 + u32::from_le_bytes(code[4..].try_into().unwrap()) as usize;
    assert_eq!(target(STOCK), CURRENT);
    for (times, at) in [(1.0, ONE), (1.5, QUALITIES + 8), (2.0, QUALITIES + 12)] {
        assert_eq!(&handoff(times)[..4], &STOCK[..4]);
        assert_eq!(target(handoff(times)), at);
        let plan = edits(0, times, None);
        assert_eq!(plan.len(), if times == 1.0 { 9 } else { 15 });
        for rva in [
            0x0529_0a8d,
            0x00a5_de36,
            0x0620_8230,
            0x023d_0d35,
            0x0556_436d,
            0x035a_4132,
        ] {
            assert_eq!(plan.iter().any(|e| e.original().0 == rva), times > 1.0);
        }
    }
}

#[test]
fn truncated_map_distances_round_outward_and_never_wrap() {
    let at = |m, k| extended(m, k, 0.0, 0.0);
    assert_eq!(
        [
            at(112, 1.0),
            at(112, 1.5),
            at(80, 1.5),
            at(80, 2.0),
            at(0, 1.5)
        ],
        [112, 170, 122, 162, 2]
    );
    for end in 20..700 {
        for times in [1.5, 2.0] {
            assert!(at(end, times) as f32 >= (end as f32 + 0.999) * times);
        }
    }
    assert_eq!(extended(u32::MAX, 2.0, 60.0, 15.0), u32::MAX);
    assert_eq!(extended(60, 1.5, f32::NAN, 15.0), 92);
    assert_eq!(extended(60, 1.5, 60.0, f32::INFINITY), 92);
    assert_eq!(extended(42, 1.0, 60.0, 30.0), 42);
    assert_eq!(extended(42, 1.5, 60.0, 30.0), 112);
}

#[test]
fn no_gap_from_a_small_palm_to_a_large_tree_at_any_fade_width() {
    // Sample the near fade and the far batch's per-tree and sphere thresholds
    // every 25 cm, including instances smaller than the species' nominal size.
    let part = |v: f32| v.clamp(0.0, 1.0);
    for times in [1.5f32, 2.0] {
        for start in (20..=200).step_by(5) {
            let begins = start as f32;
            for size in [0.7f32, 1.0, 1.04, 1.11, 1.2, 1.25, 1.35, 1.43] {
                let written = begins * size;
                let far = written * times;
                for radius in [1.0f32, 5.0, 8.0, 10.0, 13.0, 16.0, 22.0, 30.0] {
                    let end = extended(written as u32, times, begins, radius) as f32;
                    assert!(end >= far);
                    for width in [5.0, 10.0, 15.0] {
                        let threshold = size.max(1.0) * (begins * times - width);
                        // Outside this interval one side is already whole.
                        for quarter in 0..=80 {
                            let d = end + quarter as f32 * 0.25;
                            let mesh = part((end + 20.0 - d) / 20.0);
                            let photo = part((d - far) / 20.0) * part((d - threshold) / width);
                            assert!(mesh + photo >= 0.9999);
                            let sphere = part((d - radius - threshold) / width);
                            assert!(mesh.max(sphere) >= 0.4999);
                        }
                    }
                }
            }
        }
    }
}


#[test]
fn longer_reach_takes_over_from_the_tree_transition_hooks() {
    use super::super::title_code::image::Image;
    extern "win64" fn theirs() -> u32 {
        1
    }
    extern "win64" fn ours() -> u32 {
        2
    }
    let (theirs, ours) = (theirs as *const () as usize, ours as *const () as usize);
    const SITE: usize = 0x0529_0a8d;
    const SLOT: usize = 0x0620_8230;
    let image = Image::new(&[]);
    let base = image.base;
    let edit = |hook| Edit::call(SITE, GROUP, hook);
    let stock = edit(ours).original().1.to_vec();
    image.write(SITE, &stock);
    assert_eq!(edit(ours).after(base, theirs).original().1, &stock[..]);
    // SAFETY: the test's own image, in which nothing runs.
    unsafe {
        edit(theirs).apply(base).unwrap();
        let live = image.read(SITE, 5);
        assert_ne!(live, stock);
        // Code of an unknown writer keeps the retail check.
        assert_eq!(edit(ours).after(base, ours).original().1, &stock[..]);
        let next = edit(ours).after(base, theirs);
        assert_eq!(next.original().1, &live[..]);
        next.apply(base).unwrap();
        assert!(next.installed(base) && !edit(theirs).installed(base));
        larp_loader::patch(base + SITE, &image.read(SITE, 5), next.original().1).unwrap();
        assert!(edit(theirs).installed(base));
    }
    let retail = (base + SINGLE).to_le_bytes();
    let slot = || Edit::Bytes(SLOT, retail, ours.to_le_bytes());
    image.write(SLOT, &retail);
    assert_eq!(slot().after(base, theirs).original().1, &retail[..]);
    image.write(SLOT, &theirs.to_le_bytes());
    assert_eq!(
        slot().after(base, theirs).original().1,
        &theirs.to_le_bytes()[..]
    );
}

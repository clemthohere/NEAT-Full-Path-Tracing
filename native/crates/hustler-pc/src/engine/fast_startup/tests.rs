use super::*;

#[test]
fn larp_scene_skips_fast_startup_by_default_unless_explicitly_forced() {
    assert!(wanted_with(|_| None));
    assert!(!wanted_with(|k| (k == "LARP_FAST_STARTUP").then(|| "0".into())));
    assert!(!wanted_with(|k| (k == "LARP_FAST_STARTUP").then(|| "off".into())));
    assert!(!wanted_with(|k| (k == "LARP_SCENE").then(|| "docs/scenes/city14.txt".into())));
    assert!(wanted_with(|k| (k == "LARP_SCENE").then(|| "   ".into())));
    assert!(wanted_with(|k| match k {
        "LARP_SCENE" => Some("docs/scenes/city14.txt".into()),
        "LARP_FAST_STARTUP" => Some("1".into()),
        _ => None,
    }));
}

#[test]
fn only_idle_visible_account_is_confirmed() {
    assert!(confirm(1, 0, 0));
    assert!(!confirm(0, 0, 0));
    assert!(!confirm(1, 1, 0));
    assert!(!confirm(1, 0, 0x1234));
}

#[test]
fn only_file_waits_are_shortened() {
    for place in POLLS {
        assert!(polling(place, 1));
        assert!(polling(place, 2));
        assert!(!polling(place, 0));
        assert!(!polling(place, 33));
    }
    for place in [0x23ca9f9, 0x23cef51, 0x23cf729, 0x21b70a5, 0x21b7220, 0x21b7606] {
        assert!(!polling(place, 1));
    }
}

#[test]
fn search_returns_last_nonzero_name_and_ignores_payload() {
    let entries = [[5, 0, 0], [0, 5, 5], [5, 1, 2], [7, 5, 5]];
    assert_eq!(last_named(&entries, 5), Some(2));
    assert_eq!(last_named(&entries, 0), None);
    assert_eq!(last_named(&entries, 2), None);
    assert_eq!(last_named(&[], 5), None);
}

#[test]
fn mismatch_prevents_all_writes_and_late_failure_rolls_back() {
    let mut code = [0x90u8; 24];
    let base = code.as_mut_ptr() as usize;
    let sites = [0, 8, 16].map(|rva| Hook {
        rva,
        entry: &[0x90; 8],
        to: 0,
        original: &UPDATE,
    });
    for i in 0..24 {
        code[i] ^= 1;
        // SAFETY: private, idle test storage.
        assert!(!unsafe { apply(base, &sites, |_| panic!("wrote before checking all sites")) }.unwrap());
        code[i] ^= 1;
    }
    for failed in [0, 8, 16] {
        let result = unsafe {
            apply(base, &sites, |h| {
                if h.rva == failed {
                    return Err("allocation failure".into());
                }
                (base.wrapping_add(h.rva) as *mut u8).write(0xe9);
                Ok(())
            })
        };
        assert_eq!(result, Ok(false));
        assert_eq!(code, [0x90; 24]);
    }
}

#[test]
fn accelerated_reverse_search_matches_scalar_at_all_block_boundaries() {
    for n in 0..70 {
        let all: Vec<_> = (0..n).map(|i| [i % 17, 17, 18]).collect();
        for name in 0..20 {
            assert_eq!(
                last_named(&all, name),
                all.iter().rposition(|item| name != 0 && item[0] == name)
            );
        }
    }
}

#[test]
fn upload_guard_only_covers_startup_without_frame_memory() {
    for phase in [OFF, ACCOUNT, PASSED] {
        assert_eq!(missing_room(phase, 1, 0, 0), phase != OFF);
        assert!(!missing_room(phase, 0, 0, 0));
        assert!(!missing_room(phase, 1, 1, 0));
        assert!(!missing_room(phase, 1, 0, 1024));
    }
}

#[test]
fn only_the_controller_modal_is_answered_between_account_and_world() {
    extern "system" fn disconnected(_: usize, _: i32) -> u8 {
        0
    }
    let was = READY.swap(disconnected as *const () as usize, AcqRel);
    let caller = base() + LOST;
    for phase in [ACCOUNT, PASSED, OFF] {
        PHASE.store(phase, Release);
        assert_eq!(check_device(0, 0, caller), u8::from(phase == PASSED));
        assert_eq!(check_device(0, 0, caller + 1), 0);
    }
    PHASE.store(OFF, Release);
    READY.store(was, Release);
}

#[test]
fn startup_idle_waits_are_limited_to_checked_device_calls() {
    for from in [0x21B_7097, 0x21B_75BD, 0x27E_906C] {
        assert!(idle_wait(from));
        assert!(
            CHECKS
                .iter()
                .any(|&(site, bytes)| site + 5 == from && larp_loader::callhook::is_call_to(bytes, site, 0x41_E8C0))
        );
    }
    assert!(!idle_wait(LOST));
    assert!(!idle_wait(0x41_E838));
}

#[test]
fn pad_claim_binds_once_without_simulated_press_and_forwards_otherwise() {
    unsafe extern "system" fn fake_is_one(entry: *const u8) -> bool {
        // SAFETY: test entry buffer.
        unsafe { *entry == 0x5a }
    }
    unsafe extern "system" fn fake_copy(out: *mut u8, entry: *const u8) {
        // SAFETY: test entry buffers of ENTRY_STRIDE bytes.
        unsafe { std::ptr::copy_nonoverlapping(entry, out, ENTRY_STRIDE) };
    }

    let mut entries = [[0u8; ENTRY_STRIDE]; 2];
    entries[1][0] = 0x5a;
    entries[1][1] = 0x42;
    let mut out = [0u8; ENTRY_STRIDE];

    AUTO_CLAIM_PAD.store(false, Release);
    // SAFETY: local buffers matching ENTRY_STRIDE.
    assert!(!unsafe { try_auto_claim(out.as_mut_ptr(), 2, entries.as_ptr().cast(), fake_is_one, fake_copy) });
    assert_eq!(out[0], 0);

    // Armed: claims the matching pad once and clears the flag.
    AUTO_CLAIM_PAD.store(true, Release);
    assert!(unsafe { try_auto_claim(out.as_mut_ptr(), 2, entries.as_ptr().cast(), fake_is_one, fake_copy) });
    assert_eq!((out[0], out[1]), (0x5a, 0x42));
    assert!(!AUTO_CLAIM_PAD.load(Acquire));

    // Subsequent poll does not claim again.
    out.fill(0);
    assert!(!unsafe { try_auto_claim(out.as_mut_ptr(), 2, entries.as_ptr().cast(), fake_is_one, fake_copy) });
    assert_eq!(out[0], 0);
}

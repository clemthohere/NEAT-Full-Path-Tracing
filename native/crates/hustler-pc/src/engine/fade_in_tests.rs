// Adapted from LarpSandwich Native by MochaMishu (GPL-3.0-or-later), via Tequila v1.0.0.
use super::*;

#[test]
fn defaults_on_and_respects_rollback() {
    assert_eq!(
        [None, Some("1"), Some("on"), Some("0"), Some(" Engine "), Some("off")].map(wanted),
        [true, true, true, false, false, false]
    );
}

#[test]
fn only_near_things_and_props_are_in_the_mask() {
    assert_eq!(MASK.2[6..], [0b10_0001, 0, 0, 0]);
    assert_eq!((MASK.1.len(), &MASK.1[..6]), (MASK.2.len(), &MASK.2[..6]));
}

#[test]
fn only_the_immediates_change_and_both_instructions_must_match() {
    assert_eq!(
        MASK.0 + MASK.1.len() + u32::from_le_bytes(MASK.1[2..6].try_into().unwrap()) as usize,
        0x9DF_7330
    );
    assert_eq!(STEP.1[..2], STEP.2[..2]);
    assert_eq!((STEP.1[2] * 5, STEP.2[2] * 15), (255, 255));
    let mut image = vec![0u8; MASK.0 + MASK.1.len()];
    let base = image.as_mut_ptr() as usize;
    for (rva, old, _) in [STEP, MASK] {
        image[rva..rva + old.len()].copy_from_slice(old);
    }
    for (rva, _, _) in [STEP, MASK] {
        image[rva] ^= 1;
        // SAFETY: an idle test image containing both sites.
        unsafe { put_in(base) }.unwrap();
        image[rva] ^= 1;
        for (at, old, _) in [STEP, MASK] {
            assert_eq!(&image[at..at + old.len()], old);
        }
    }
    // SAFETY: same image with both original instructions.
    unsafe { install("unknown", base) }.unwrap();
    assert!(image::matches(base, MASK.0, MASK.1) && image::matches(base, STEP.0, STEP.1));
    // SAFETY: both instructions were restored above.
    unsafe { put_in(base) }.unwrap();
    for (at, _, new) in [STEP, MASK] {
        assert_eq!(&image[at..at + new.len()], new);
    }
}



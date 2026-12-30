//! Tests adapted from LarpSandwich Native by MochaMishu, tree_change_tests.rs and
//! trees_tests.rs (GPL-3.0-or-later). No running game or graphics device required.
use super::super::title_code::image::Image;
use super::*;

fn young(fading: bool, since: u16) -> Young {
    Young { fading, since }
}

// CS_Prop_BatchNoCull (fdd56d97a806bcca), single model with an individual bit.
fn shown(distance: f32, half: u16, width: f32) -> f32 {
    let sign = if half >> 15 == 0 { 1.0 } else { -1.0 };
    let exp = i32::from((half >> 10) & 31);
    let frac = f32::from(half & 1023) / 1024.0;
    let start = if exp == 0 {
        0.0
    } else {
        sign * (1.0 + frac) * 2f32.powi(exp - 15)
    };
    (2.0 * (distance - start) / width).clamp(0.0, 1.0)
}

#[test]
fn late_arrival_holds_until_the_model_is_solid() {
    let mut state = young(false, 100);
    for now in 101..120 {
        state = state.next(now, false, 255).unwrap();
        assert_eq!(state, young(false, now));
    }
    assert_eq!(state.part(120), Some(0.5 / 12.0)); // batch first
    for age in 0..=12 {
        let now = 120 + age;
        state = state.next(now, true, 255).unwrap();
        assert_eq!(state, young(true, 120));
        assert_eq!(state.part(now), Some(f32::from((age + 1).min(12)) / 24.0));
        assert_eq!(state.next(now, true, 255), Some(state)); // repeated pass
    }
    assert_eq!(state.next(133, true, 255), None);
    assert_eq!(state.part(133), None);
}

#[test]
fn offscreen_and_out_of_range_models_do_not_replay_the_fade() {
    let new = young(false, 100);
    assert_eq!(new.next(104, true, 1), Some(young(true, 104)));
    assert_eq!(new.next(105, true, 255), None);
    assert_eq!(new.next(101, true, 0), None);
    assert_eq!(new.part(105), None);
    assert_eq!(young(true, 100).next(500, true, 255), None);
    assert_eq!(young(true, 100).part(500), None);
}

#[test]
fn frame_wrap_and_slot_collisions_preserve_identity() {
    let new = young(false, u16::MAX);
    let active = young(true, u16::MAX - 1);
    assert_eq!(new.next(1, true, 200), Some(young(true, 1)));
    assert_eq!(active.next(5, true, 200), Some(active));
    assert_eq!(active.part(u16::MAX), Some(1.0 / 12.0));
    let a = 0x7fff_1234_5670usize as Ptr;
    let b = (1usize..100_000)
        .map(|i| (i * 16) as Ptr)
        .find(|&b| std::ptr::eq(slot(a), slot(b)))
        .unwrap();
    for y in [young(false, 0), new, active] {
        assert_eq!(unpack(a, pack(a, y)), Some(y));
        assert_eq!(unpack(b, pack(a, y)), None);
        assert_eq!(unpack(a, pack(b, y)), None);
    }
    assert_eq!(unpack(a, 0), None);
}

#[test]
fn half_distance_tracks_the_requested_opacity_across_the_band() {
    assert_eq!(written(0.0, 0.0), 0);
    assert_eq!(written(1.0, 0.0), 0x3c00);
    assert_eq!(written(0.0, 2.0 / LONG), 0xc000);
    assert_eq!(written(1e9, 0.0), 0x7bff);
    for end in [40.0, 92.0, 212.0, 400.0] {
        for step in 0..=80 {
            let distance = end + step as f32 / 4.0;
            let part = (end + 20.0 - distance) / 20.0;
            let cpu = (255.0 * part) as u8;
            let encoded = written(distance, f32::from(cpu) / 255.0);
            assert!((shown(distance, encoded, LONG) - (2.0 * part).min(1.0)).abs() < 0.01);
        }
        for age in 0..=STEPS {
            let part = young(true, 0).part(age).unwrap();
            for distance in [2.0, end * 0.5, end] {
                let encoded = written(distance, part);
                assert!((shown(distance, encoded, LONG) - 2.0 * part).abs() < 0.001);
            }
        }
    }
    assert_eq!(shown(100.0, written(100.0, 0.3), 20.0), 1.0);
}

#[repr(align(16))]
struct Bytes<const N: usize>([u8; N]);

impl<const N: usize> Bytes<N> {
    fn at(&mut self) -> *mut u8 {
        self.0.as_mut_ptr()
    }

    fn put<T: Copy>(&mut self, offset: usize, value: T) {
        assert!(offset + size_of::<T>() <= N);
        unsafe { self.at().add(offset).cast::<T>().write_unaligned(value) }
    }

    fn get<T: Copy>(&self, offset: usize) -> T {
        assert!(offset + size_of::<T>() <= N);
        unsafe { field(self.0.as_ptr(), offset) }
    }
}

#[test]
fn large_trees_extend_the_member_and_preserve_group_extent() {
    assert_eq!(
        [0.0, 8.0, 8.01, 15.0, 50.0, f32::NAN, f32::INFINITY].map(late),
        [0, 0, 1, 7, 40, 0, 0]
    );
    let mut tree = Bytes([0; 0x200]);
    tree.put(entity::END, 85u16);
    tree.put(entity::MEMBER_END, 60u32);
    unsafe { extend(tree.at(), true, 60.0, 15.0) };
    assert_eq!(tree.get::<u16>(entity::END), 92);
    assert_eq!(tree.get::<u32>(entity::MEMBER_END), 67);
    tree.put(entity::END, 42u16);
    unsafe { extend(tree.at(), false, 60.25, 8.0) };
    assert_eq!(tree.get::<u16>(entity::END), 61);
    assert_eq!(tree.get::<u32>(entity::MEMBER_END), 67);
    tree.put(entity::END, u16::MAX - 1);
    unsafe { extend(tree.at(), true, 60.0, 16.0) };
    assert_eq!(tree.get::<u16>(entity::END), u16::MAX);
    assert_eq!(tree.get::<u32>(entity::MEMBER_END), 68);
}

#[test]
fn the_mesh_covers_the_imposter_start_for_all_native_fade_widths() {
    for begin in [20.0f32, 35.0, 60.0, 100.0, 200.0] {
        for size in [0.7f32, 1.0, 1.2, 1.43] {
            for radius in [1.0, 5.0, 8.0, 10.0, 13.0, 16.0, 22.0, 30.0] {
                let mut tree = Bytes([0; 0x200]);
                tree.put(entity::END, (begin * size) as u16);
                unsafe { extend(tree.at(), false, begin, radius) };
                let end = f32::from(tree.get::<u16>(entity::END));
                for width in [5.0, 10.0, 15.0] {
                    let start = size.max(1.0) * (begin - width);
                    for quarter in 0..1600 {
                        let d = quarter as f32 * 0.25;
                        let mesh = ((end + 20.0 - d) / 10.0).clamp(0.0, 1.0);
                        let picture = (2.0 * (d - radius - start) / width).clamp(0.0, 1.0);
                        assert_eq!(
                            mesh.max(picture),
                            1.0,
                            "{begin} {size} {radius} {width} {d}"
                        );
                    }
                }
            }
        }
    }
}

fn fixture() -> Image {
    let image = Image::new(&[]);
    for &(at, bytes) in GUARDS {
        image.write(at, bytes);
    }
    for (at, bytes, _) in calls() {
        image.write(at, &bytes);
    }
    image.write(SINGLE_SLOT, &(image.base + INIT_SINGLE).to_le_bytes());
    image
}

#[test]
fn verifies_every_site_and_rolls_back_a_refused_final_write() {
    let image = fixture();
    let base = image.base;
    let calls = calls();
    assert_eq!(mismatch(base), None);
    for (at, bytes) in GUARDS
        .iter()
        .copied()
        .chain(calls.iter().map(|(at, bytes, _)| (*at, &bytes[..])))
    {
        image.write(at, &[bytes[0] ^ 1]);
        assert_eq!(mismatch(base), Some(at));
        image.write(at, bytes);
    }
    unsafe { install("other build", base) }.unwrap();
    assert_eq!(mismatch(base), None);
    image.write(SINGLE_SLOT, &[0; 8]);
    assert_eq!(mismatch(base), Some(SINGLE_SLOT));
    // Simulate the slot changing between verification and the last patch.
    assert!(!unsafe { apply(base) }.unwrap());
    for (at, old, _) in calls {
        assert_eq!(image.read(at, 5), old);
    }
    assert_eq!(image.read(SINGLE_SLOT, 8), [0; 8]);
}


#[test]
fn invalid_counts_and_failed_allocations_never_publish_a_bit() {
    unsafe extern "system" fn fail(_: u32, _: u32, _: u32, _: u32) -> *mut u32 {
        std::ptr::null_mut()
    }
    let mut group = Bytes([0; 0x400]);
    for (count, index) in [(0, 0), (32, 32), (65_537, 1), (50, 33)] {
        group.put(batch::NEXT_COUNT, count as u32);
        assert!(!unsafe { mark(group.at(), true, index, fail) });
        assert_eq!(group.get::<usize>(batch::LIST), 0);
        assert_eq!(group.get::<u32>(batch::WORDS), 0);
    }
    let mut mask = [0u32; 2];
    group.put(batch::LIST, mask.as_mut_ptr());
    group.put(batch::COUNT, 50u32);
    group.put(batch::WORDS, 1u32);
    group.put(batch::BITS, 32u32);
    assert!(!unsafe { mark(group.at(), false, 33, fail) });
    assert_eq!(mask, [0; 2]);
    group.put(batch::WORDS, 2u32);
    group.put(batch::BITS, 64u32);
    for index in [0, 31, 32, 49] {
        assert!(unsafe { mark(group.at(), false, index, fail) });
    }
    assert_eq!(mask, [0x8000_0001, 0x0002_0001]);
}



//! Structures from the engine's records to what rays hit in them: built, brought up to date, made smaller, traced, and which way what was hit
//! faces looked up.
use super::super::super::rays::{ALLOW_COMPACTION, ALLOW_UPDATE, Inputs, TOP};
use super::super::super::{records, tape};
use super::*;

#[path = "micromaps_tests.rs"]
mod micromaps;

const TRACES: u64 = 0x7ace;
/// A ray for each of eight places along x, two apart. For each: how far away it hit and what (a hundred numbers of instances, geometries and
/// triangles), and which way the hit triangle faces, as that is kept in the pool.
const RAYS: &str = "
    RaytracingAccelerationStructure scene : register(t248, space1);
    RWByteAddressBuffer places : register(u248, space1);
    RWByteAddressBuffer pool : register(u254, space1);
    RWByteAddressBuffer o : register(u4, space1);
    [numthreads(8, 1, 1)] void main(uint n : SV_DispatchThreadID) {
        RayDesc ray;
        ray.Origin = float3(2 * n + 0.25, 0.25, -10);
        ray.Direction = float3(0, 0, 1);
        ray.TMin = 0;
        ray.TMax = 1000;
        RayQuery<RAY_FLAG_FORCE_OPAQUE> q;
        q.TraceRayInline(scene, 0, 0xff, ray);
        q.Proceed();
        uint2 hit = 0;
        uint all = 0, facing = 0;
        if (q.CommittedStatus() == COMMITTED_TRIANGLE_HIT) {
            uint g = q.CommittedGeometryIndex(), t = q.CommittedPrimitiveIndex();
            hit = uint2(asuint(round(q.CommittedRayT() * 1024) / 1024), q.CommittedInstanceID() * 10000 + g * 100 + t);
            uint at = places.Load(4 * q.CommittedInstanceIndex());
            if (at == 0xffffffff) all = 0xffffffff;
            else {
                uint count = pool.Load(at), first = pool.Load(at + 4 + 4 * g);
                all = pool.Load(at + 4 + 4 * count);
                facing = pool.Load(at + 4 * (count + 2) + 4 * (first + t));
            }
        }
        o.Store4(16 * n, uint4(hit, all, facing));
    }";

#[derive(Debug, PartialEq, Clone, Copy)]
struct Hit {
    far: f32,
    what: u32,
    all: u32,
    facing: u32,
}
const MISS: Hit = Hit { far: 0.0, what: 0, all: 0, facing: 0 };
/// (0, -1/2, 1), the way every triangle of [`corners`] faces: on the octahedron (0, -1/3), of 32,767.
const FACING: u32 = (-10922i16 as u16 as u32) << 16;

/// The same rays, each through the structure of a place of the heap ([`PLACE`] and on) if the place has the mark for that, as a lamp's are.
const LAMPS: &str = "
    RaytracingAccelerationStructure scene : register(t248, space1);
    ByteAddressBuffer shifts : register(t253, space1);
    RWByteAddressBuffer places : register(u248, space1);
    RWByteAddressBuffer pool : register(u254, space1);
    RWByteAddressBuffer o : register(u4, space1);
    [numthreads(8, 1, 1)] void main(uint n : SV_DispatchThreadID) {
        uint2 hit = 0;
        if (shifts.Load(4 * (70 + n)) == 0x80) {
            RayDesc ray;
            ray.Origin = float3(2 * n + 0.25, 0.25, -10);
            ray.Direction = float3(0, 0, 1);
            ray.TMin = 0;
            ray.TMax = 1000;
            RaytracingAccelerationStructure of = ResourceDescriptorHeap[NonUniformResourceIndex(70 + n)];
            RayQuery<RAY_FLAG_FORCE_OPAQUE> q;
            q.TraceRayInline(of, 0, 0xff, ray);
            q.Proceed();
            if (q.CommittedStatus() == COMMITTED_TRIANGLE_HIT) hit = uint2(asuint(round(q.CommittedRayT() * 1024) / 1024), q.CommittedInstanceID());
        }
        o.Store4(16 * n, uint4(hit, 0, 0));
    }";
const PLACE: u32 = 70;

/// Where the test has its things, behind [`HIGH`].
const INSTANCES: u64 = HIGH + 0x4000;
const SIZES: u64 = RESULTS + 0x4000;

struct Scene {
    d: Desk,
    program: usize,
}

impl Scene {
    /// With a program that has the resources of [`RAYS`].
    fn new(name: &str, program: &str) -> Option<Scene> {
        let code = compiled("cs_6_6", program)?;
        let data = Data {
            stage: COMPUTE,
            roots: [vec![], vec![248, 253], vec![ROOT_UAV, 248, 254]],
            raw_srvs: vec![[248, u32::from(TABLE_A), 1, 1]],
            ..Data::default()
        };
        let object = Object { programs: vec![(5, TRACES)], parts: vec![] };
        let mut d = Desk::new(name, &[(TRACES, 3, 0, data.written(), code)], &[object])?;
        d.r.programs.is_there(1).expect("the program that traces rays");
        let table = d.layout(2, &[(3, 1)], &[], &[]);
        let program = d.m.take(0x130);
        put(program + 0x108, [0xffu8, 0xff, TABLE_A, 0xff]);
        put(program + 0xe8 + 16, table);
        put(program + 0x10e, [CONSTANTS, 1]);
        put(program + 0x112, [ROOT_UAV, 1]);
        put(program + 0x120, 1usize);
        d.set(at::PROGRAM, program);
        let (_, _, _, unordered) = Pipe::Compute.values();
        d.set(unordered, RESULTS);
        Some(Scene { d, program })
    }

    /// A geometry of triangles in the engine's own words.
    fn geometry(&self, formats: [u32; 2], counts: [u32; 2], transform: u64, numbers_at: u64, corners_at: u64, stride: u64) -> [u64; 7] {
        let both = |a: [u32; 2]| u64::from(a[0]) | u64::from(a[1]) << 32;
        [1 << 32, transform, both(formats), both(counts), numbers_at, corners_at, stride]
    }

    /// The engine's record of a structure, and memory for it as the engine takes it.
    fn record(&mut self, flags: u32, geometries: &[[u64; 7]], size_to: usize) -> (usize, u64) {
        let list = self.d.m.take(56 * geometries.len());
        geometries.iter().enumerate().for_each(|(i, g)| put(list + 56 * i, *g));
        self.record_of(Inputs::new(1, flags, geometries.len() as u32, list as u64), size_to)
    }

    fn record_of(&mut self, of: Inputs, size_to: usize) -> (usize, u64) {
        let record = self.d.m.take(0x40);
        put(record + 0x20, size_to);
        put(record + 0x28, of);
        // SAFETY: what was just written.
        let sizes = unsafe { self.d.r.rays.sizes_of(record + 0x28) };
        put(record, sizes);
        (record, self.d.r.rays.take(sizes[0]).expect("memory for a structure"))
    }

    /// A buffer of the engine's that takes a size.
    fn size_object(&mut self, at: u64) -> usize {
        let object = self.d.m.take(0x40);
        put(object + 0x38, at);
        object
    }

    /// Instances (an identity moved along x, its number, its structure) from `at` on, and the engine's record of a structure of them.
    fn instances(&mut self, at: u64, instances: &[(f32, u32, u64)]) -> (usize, u64) {
        for (i, &(x, number, of)) in instances.iter().enumerate() {
            let rows = [1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0].map(f32::to_bits);
            let mut words = rows.to_vec();
            words.extend([number | 0xff << 24, 0, of as u32, (of >> 32) as u32]);
            self.d.write(at + 64 * i as u64, &words);
        }
        self.record_of(Inputs::new(TOP, 8, instances.len() as u32, at), 0)
    }

    /// Instances with explicit `(x, id, mask, word13, blas)` from `at` on, and the engine's record of a structure of them.
    fn masked_instances(&mut self, at: u64, instances: &[(f32, u32, u8, u32, u64)]) -> (usize, u64) {
        for (i, &(x, number, mask, word13, of)) in instances.iter().enumerate() {
            let rows = [1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0].map(f32::to_bits);
            let mut words = rows.to_vec();
            words.extend([number | u32::from(mask) << 24, word13, of as u32, (of >> 32) as u32]);
            self.d.write(at + 64 * i as u64, &words);
        }
        self.record_of(Inputs::new(TOP, 8, instances.len() as u32, at), 0)
    }

    /// Such a structure, built and bound to the program.
    fn top(&mut self, instances: &[(f32, u32, u64)]) {
        let (record, to) = self.instances(INSTANCES, instances);
        // SAFETY: records of the test's.
        unsafe { self.d.rec.build(&[record], &[to], &[]) };
        self.show(to);
    }

    /// The engine's record of a view of a structure.
    fn view_of(at: u64) -> records::Words {
        let mut desc = [0u32; 10];
        (desc[1], desc[4], desc[5]) = (11, at as u32, (at >> 32) as u32);
        let words = records::of_object(false, Name::default(), Some(&desc), records::NOWHERE).expect("a view of a structure");
        assert_eq!(records::structure_of(&words), Some(at));
        words
    }

    /// The view of a structure is what persistent place `place` says from now on.
    fn names(&mut self, place: u32, at: u64) {
        let record = self.d.record(place);
        put(record, Scene::view_of(at));
        // SAFETY: a record of the test's heap.
        unsafe { self.d.r.views.record(place, record as u64) };
    }

    /// The view of a structure, bound to the program.
    fn show(&mut self, at: u64) {
        let record = self.d.m.of(Scene::view_of(at));
        self.d.bind(0, 3, record);
        self.d.raise(engine::DISPATCH_MASK);
    }

    fn hits(&mut self) -> Vec<Hit> {
        // SAFETY: the context is as the engine leaves it before a dispatch, and this is its thread.
        unsafe { self.d.rec.dispatch([1, 1, 1], None) };
        let hit = |w: &[u32]| Hit { far: f32::from_bits(w[0]), what: w[1], all: w[2], facing: w[3] };
        self.d.results(32).chunks(4).map(hit).collect()
    }
}

/// A triangle over the first ray's place, `x` to the right, `z` away and half a step further at its top, with its corners in this order.
fn corners(x: f32, z: f32) -> [[f32; 3]; 3] {
    [[x, 0.0, z], [x + 1.0, 0.0, z], [x, 1.0, z + 0.5]]
}
/// (Rays go through at a quarter of its height.)
fn hit(what: u32, z: f32, all: u32) -> Hit {
    Hit { far: z + 10.125, what, all, facing: FACING }
}

/// Whoever records the builds makes the calls, and then a tape's player does: rays hit the same.
#[test]
fn rays_hit_what_the_engine_described() {
    hit_what_was_described();
    let before = tape::played();
    tape::begin(true).unwrap();
    hit_what_was_described();
    tape::over();
    // (A list for each time the rays are looked at. What is built before goes into the same.)
    let played = tape::played() - before;
    assert!(played >= 6, "{played} lists went over a tape");
}

fn hit_what_was_described() {
    let Some(mut s) = Scene::new("rays", RAYS) else { return };
    // Nothing is shown, and then something nobody built: rays hit nothing.
    assert_eq!(s.hits(), [MISS; 8]);
    let floats = |c: &[[f32; 3]]| c.iter().flatten().map(|f| f.to_bits()).collect::<Vec<_>>();

    // Plain: two triangles in one geometry, and one in another, moved by a transform of the record's (3 to the right and 1 away).
    let (plain, numbers) = (HIGH + 0x100, HIGH + 0x400);
    s.d.write(plain, &floats(&[corners(0.0, 5.0), corners(2.0, 6.0)].concat()));
    s.d.write(numbers, &[1 << 16, 2 | 3 << 16, 4 | 5 << 16]);
    let moved = s.d.m.of([1.0f32, 0.0, 0.0, 4.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0]);
    let first = s.geometry([57, 6], [6, 6], 0, numbers, plain, 12);
    let second = s.geometry([0, 6], [0, 3], moved as u64, 0, plain, 12);
    let flags = ALLOW_UPDATE | ALLOW_COMPACTION | 4;
    let size = s.size_object(SIZES);
    s.d.write(SIZES, &[77, 77]);
    let (a, a_at) = s.record(flags, &[first, second], size);
    // The console's: small corners behind their head (z, y, x in steps), triangles packed in two blocks.
    let small = HIGH + 0x800;
    let head = [1.0f32.to_bits(), 0, (-1f32).to_bits(), 0, 0.5f32.to_bits(), 0.25f32.to_bits(), 1f32.to_bits(), 0];
    let one = |[x, y, z]: [f32; 3]| {
        let n = [((z - 1.0) / 0.5) as u32, (y / 0.25) as u32, (x + 1.0) as u32];
        [n[0] << 8 | n[1] & 0xff, n[2] << 16 | n[1] >> 8]
    };
    s.d.write(small, &head);
    let own: Vec<u32> = [corners(0.0, 3.0), corners(1.0, 4.0)].concat().into_iter().flat_map(one).collect();
    s.d.write(small + 32, &own);
    let packed = HIGH + 0xc04;
    // Two blocks: the numbers of the first begin at 1, those of the second at 4. Triangle 0 from the second, 1 from the first.
    let blocks = [2, 2, 9, 0, 1, 0, 0, 0, 4, 0, 0, 1 << 21 | 1 << 7 | 2 << 14, 1 << 7 | 2 << 14];
    s.d.write(packed, &blocks);
    s.d.write(packed + 52, &[7, 1 | 2 << 16, 3 | 4 << 16, 5]);
    let own = s.geometry([53, 16], [6, 6], 0, packed, small + 32, 8);
    let (b, b_at) = s.record(4, &[own], 0);
    // SAFETY: records of the test's.
    unsafe { s.d.rec.build(&[a, b], &[a_at, b_at], &[0, 0]) };
    s.top(&[(0.0, 1, a_at), (8.0, 2, b_at), (12.0, 3, 0)]);
    let want = [
        hit(10000, 5.0, 3),
        hit(10001, 6.0, 3),
        hit(10100, 6.0, 3),
        MISS,
        hit(20001, 3.0, 2),
        MISS,
        MISS,
        MISS,
    ];
    // Numbers of the packed ones: block 0 from 1 on: 1, 2, 3 (of 0-based corners 1, 2, 3); block 1 from 4 on.
    let got = s.hits();
    assert_eq!(got[..4], want[..4]);
    assert!(got[4].what / 10000 == 2 && got[4].all == 2, "{:?}", got[4]);
    assert_eq!(got[5..], want[5..]);
    // SAFETY: a program of the test's.
    assert_eq!(unsafe { get::<usize>(s.program + 0x120) }, 1);

    // Its smaller size is where the engine reads it, for the one that can be.
    let size = s.d.memory(SIZES, 2);
    // SAFETY: the record of the test's.
    let whole = unsafe { get::<u64>(a) };
    assert!(size[1] == 0 && size[0] > 0x40 && u64::from(size[0]) <= whole, "{size:?} of {whole}");

    // Moved corners: brought up to date.
    s.d.write(plain, &floats(&corners(0.0, 7.5)));
    // SAFETY: as above.
    unsafe { s.d.rec.build(&[a], &[a_at], &[1]) };
    s.top(&[(0.0, 1, a_at)]);
    let got = s.hits();
    assert_eq!((got[0], got[1], got[2]), (hit(10000, 7.5, 3), want[1], hit(10100, 8.5, 3)));

    // Made smaller; the first one goes. It can still be brought up to date.
    let small = s.d.r.rays.take(size[0].into()).unwrap();
    // SAFETY: as above.
    unsafe { s.d.rec.make_small(&[a_at], &[small]) };
    s.top(&[(0.0, 4, small)]);
    let got = s.hits();
    assert_eq!((got[0], got[1]), (hit(40000, 7.5, 3), Hit { what: 40001, ..want[1] }));
    assert!(s.d.r.rays.given_back(a_at, ""));
    (0..8).for_each(|_| s.d.r.frame());
    s.d.write(plain, &floats(&corners(0.0, 2.0)));
    // SAFETY: as above.
    unsafe { s.d.rec.build(&[a], &[small], &[1]) };
    s.top(&[(2.0, 5, small)]);
    let got = s.hits();
    assert_eq!((got[0], got[1]), (MISS, hit(50000, 2.0, 3)));
    s.d.rec.tell();
    let line = s.d.r.rays.line();
    assert!(line.contains("2 built (0 of the game's files, 0 in place of an update), 2 brought up to date, 4 of instances (6 instances), 1 made smaller; 2 buffers unpacked"), "{line}");

    // Instances the card's builder must not see (it may never come back from them): of a structure that was given back, of memory nothing was
    // built in, of an address that is not ours or in the middle of ours, and one that lies nowhere. The good one behind them is hit.
    let unbuilt = s.d.r.rays.take(0x1000).unwrap();
    s.top(&[(0.0, 1, a_at), (0.0, 2, unbuilt), (0.0, 3, HIGH), (0.0, 4, small + 8), (f32::NAN, 5, small), (2.0, 6, small)]);
    let got = s.hits();
    assert_eq!((got[0], got[1]), (MISS, hit(60000, 2.0, 3)));
    s.d.rec.segment();
    s.d.quiet();
}

/// The rays of a lamp go through the structure its light names by the number of a place: the place shows it, with the mark, while it is there.
#[test]
fn a_place_shows_the_structure_it_names() {
    use super::super::super::views::structures::try_out;
    let Some(mut s) = Scene::new("lamps", LAMPS) else { return };
    let found = |number: u32, z: f32| Hit { far: z + 10.125, what: number, all: 0, facing: 0 };
    let frames = |s: &Scene| (0..8).for_each(|_| s.d.r.frame());
    let floats = corners(0.0, 5.0).iter().flatten().map(|f| f.to_bits()).collect::<Vec<_>>();
    s.d.write(HIGH + 0x100, &floats);
    let one = s.geometry([0, 6], [0, 3], 0, 0, HIGH + 0x100, 12);
    let (a, a_at) = s.record(4, &[one], 0);
    // SAFETY: records of the test's, here and below.
    unsafe { s.d.rec.build(&[a], &[a_at], &[]) };
    let (room, room_at) = s.instances(INSTANCES, &[(0.0, 1, a_at)]);
    let (next, next_at) = s.instances(INSTANCES + 0x100, &[(4.0, 2, a_at)]);

    // The first and third name structures of instances nobody built yet, the second one that is of triangles: no program may trace that.
    [(PLACE, room_at), (PLACE + 1, a_at), (PLACE + 2, next_at)].iter().for_each(|&(place, at)| s.names(place, at));
    assert_eq!(s.hits(), [MISS; 8]);
    unsafe { s.d.rec.build(&[room, next], &[room_at, next_at], &[]) };
    let both = [found(1, 5.0), MISS, found(2, 5.0), MISS, MISS, MISS, MISS, MISS];
    assert_eq!(s.hits(), both);
    // Written again, and named by another place when it is there already.
    s.names(PLACE, room_at);
    s.names(PLACE + 3, room_at);
    assert!(s.d.r.views.shows_structure(PLACE) && s.d.r.views.shows_structure(PLACE + 3) && !s.d.r.views.shows_structure(PLACE + 1));
    assert_eq!(s.d.r.views.word(PLACE, true), PLACE);
    assert_eq!(s.hits(), both);

    try_out("off").unwrap();
    frames(&s);
    assert_eq!(s.hits(), [MISS; 8]);
    try_out("on").unwrap();
    frames(&s);
    assert_eq!(s.hits(), both);

    // It is given back, and the other place says something else.
    assert!(s.d.r.rays.given_back(room_at, ""));
    frames(&s);
    assert_eq!(s.hits(), [MISS, MISS, both[2], MISS, MISS, MISS, MISS, MISS]);
    s.names(PLACE + 2, 0);
    assert_eq!(s.hits(), [MISS; 8]);
    println!("{}", s.d.r.views.line());
    s.d.rec.segment();
    s.d.quiet();
}

/// Merging `SCENES[1]` into `OF_SUN` with `mask_want = 0x04` compacts only non-duplicate `0x04`/`0x06` non-lamp small props and excludes
/// `0x01` hair shells, `0x08` blockers, `0x10` water, `0x40` solid proxies, mixed masks (`0x05`), lamp-owned props, and null BLAS entries.
#[test]
fn sun_small_props_merge_compacts_only_0x04_and_deduplicates() {
    use std::sync::PoisonError;
    use super::super::super::paths;

    struct ResetScenes([u64; 2], u64);
    impl Drop for ResetScenes {
        fn drop(&mut self) {
            *paths::SCENES.lock().unwrap_or_else(PoisonError::into_inner) = self.0;
            paths::OF_SUN.store(self.1, Relaxed);
        }
    }

    let Some(mut s) = Scene::new("sun-small-props", RAYS) else { return };
    let floats = |c: &[[f32; 3]]| c.iter().flatten().map(|f| f.to_bits()).collect::<Vec<_>>();
    s.d.write(HIGH + 0x100, &floats(&corners(0.0, 5.0)));
    s.d.write(HIGH + 0x200, &floats(&corners(0.0, 3.0)));
    let geo_a = s.geometry([0, 6], [0, 3], 0, 0, HIGH + 0x100, 12);
    let geo_b = s.geometry([0, 6], [0, 3], 0, 0, HIGH + 0x200, 12);
    let (rec_a, blas_a) = s.record(4, &[geo_a], 0);
    let (rec_b, blas_b) = s.record(4, &[geo_b], 0);
    // SAFETY: records of the test's.
    unsafe { s.d.rec.build(&[rec_a, rec_b], &[blas_a, blas_b], &[]) };

    // Sun near TLAS has an existing instance at x = 0.0 (z = 5.0) and an off-screen instance for TLAS headroom.
    let (sun_rec, sun_at) = s.masked_instances(INSTANCES, &[(0.0, 1, 0x40, 0, blas_a), (100.0, 99, 0x40, 0, blas_a)]);
    // Probes near TLAS has a duplicate 0x04 at x = 0.0 (closer z = 3.0 to catch broken dedup), valid 0x04/0x24/0x84 props, and excluded masks/flags.
    let (probes_rec, probes_at) = s.masked_instances(
        INSTANCES + 0x400,
        &[
            (0.0, 11, 0x04, 0, blas_b),       // x=0: duplicate translation -> must be deduplicated
            (2.0, 2, 0x04, 0, blas_a),        // x=2: new 0x04 small prop -> must be hit
            (4.0, 3, 0x01, 0, blas_a),        // x=4: 0x01 hair shell -> excluded
            (4.0, 12, 0x05, 0, blas_b),       // x=4: 0x04 | 0x01 hair mixed -> excluded
            (6.0, 4, 0x08, 0, blas_a),        // x=6: 0x08 blocker -> excluded
            (6.0, 13, 0x44, 0, blas_b),       // x=6: 0x04 | 0x40 tree-proxy mixed -> excluded
            (8.0, 5, 0x10, 0, blas_a),        // x=8: 0x10 water -> excluded
            (10.0, 6, 0x40, 0, blas_a),       // x=10: 0x40 solid tree proxy -> excluded
            (10.0, 9, 0x24, 0, blas_b),       // x=10: new 0x24 small prop -> must be hit
            (12.0, 7, 0x04, 1 << 14, blas_a), // x=12: 0x04 lamp-owned -> excluded
            (12.0, 10, 0x04, 0, 0),           // x=12: 0x04 null BLAS -> excluded
            (14.0, 8, 0x84, 0, blas_b),       // x=14: new 0x84 small prop -> must be hit
        ],
    );

    let _scene_guard = paths::TEST_SCENES_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let prev_scenes = *paths::SCENES.lock().unwrap_or_else(PoisonError::into_inner);
    let prev_sun = paths::OF_SUN.load(Relaxed);
    let _reset = ResetScenes(prev_scenes, prev_sun);
    *paths::SCENES.lock().unwrap_or_else(PoisonError::into_inner) = [0x1000, probes_at];
    paths::OF_SUN.store(sun_at, Relaxed);

    // Build both TLASes in one batch as the engine does when batched together.
    // SAFETY: records of the test's.
    unsafe { s.d.rec.build(&[probes_rec, sun_rec], &[probes_at, sun_at], &[]) };

    s.show(sun_at);
    let got = s.hits();
    assert_eq!(
        got,
        [
            hit(10000, 5.0, 1),
            hit(20000, 5.0, 1),
            MISS,
            MISS,
            MISS,
            hit(90000, 3.0, 1),
            MISS,
            hit(80000, 3.0, 1),
        ],
        "sun TLAS must compact only non-duplicate 0x04/0x06/0x24/0x84/0xA4 small props"
    );

    // Source probes TLAS must remain completely untouched.
    // At x=4.0, (4.0, 12, 0x05, 0, blas_b) at z=3.0 stands in front of (4.0, 3, 0x01, 0, blas_a) at z=5.0.
    s.show(probes_at);
    let probes_got = s.hits();
    assert_eq!(probes_got[0], hit(110000, 3.0, 1));
    assert_eq!(probes_got[2], hit(120000, 3.0, 1));
    assert_eq!(probes_got[5], hit(90000, 3.0, 1));
    println!("sun_small_props WARP verified: {} sun hits, {} probes hits", got.iter().filter(|&&h| h != MISS).count(), probes_got.iter().filter(|&&h| h != MISS).count());

    s.d.rec.segment();
    s.d.quiet();
}

/// When `SCENES[1]` and `OF_SUN` are built in SEPARATE `Recorder::build` calls (same frame or across frames),
/// `SCENES[1]`'s GPU snapshot ring feeds `OF_SUN`'s `0x04` small-prop merge cleanly with zero D3D12 errors.
#[test]
fn sun_small_props_cross_batch_snapshot_merges_0x04() {
    use std::sync::PoisonError;
    use super::super::super::paths;

    struct ResetScenes([u64; 2], u64);
    impl Drop for ResetScenes {
        fn drop(&mut self) {
            *paths::SCENES.lock().unwrap_or_else(PoisonError::into_inner) = self.0;
            paths::OF_SUN.store(self.1, Relaxed);
        }
    }

    let Some(mut s) = Scene::new("sun-small-props-cross-batch", RAYS) else { return };
    let floats = |c: &[[f32; 3]]| c.iter().flatten().map(|f| f.to_bits()).collect::<Vec<_>>();
    s.d.write(HIGH + 0x100, &floats(&corners(0.0, 5.0)));
    s.d.write(HIGH + 0x200, &floats(&corners(0.0, 3.0)));
    let geo_a = s.geometry([0, 6], [0, 3], 0, 0, HIGH + 0x100, 12);
    let geo_b = s.geometry([0, 6], [0, 3], 0, 0, HIGH + 0x200, 12);
    let (rec_a, blas_a) = s.record(4, &[geo_a], 0);
    let (rec_b, blas_b) = s.record(4, &[geo_b], 0);
    // SAFETY: records of the test's.
    unsafe { s.d.rec.build(&[rec_a, rec_b], &[blas_a, blas_b], &[]) };

    let (sun_rec, sun_at) = s.masked_instances(INSTANCES, &[(0.0, 1, 0x40, 0, blas_a), (100.0, 99, 0x40, 0, blas_a)]);
    let (probes_rec, probes_at) = s.masked_instances(
        INSTANCES + 0x400,
        &[
            (0.0, 11, 0x04, 0, blas_b),       // duplicate -> deduplicated
            (2.0, 2, 0x04, 0, blas_a),        // x=2: 0x04 -> kept
            (4.0, 3, 0x01, 0, blas_a),        // x=4: 0x01 hair -> excluded
            (6.0, 4, 0x08, 0, blas_a),        // x=6: 0x08 blocker -> excluded
            (8.0, 5, 0x10, 0, blas_a),        // x=8: 0x10 water -> excluded
            (10.0, 6, 0x44, 0, blas_a),       // x=10: 0x44 tree proxy -> excluded
            (12.0, 7, 0x04, 1 << 14, blas_a), // x=12: lamp-owned -> excluded
            (14.0, 8, 0xA4, 0, blas_b),       // x=14: 0xA4 small prop -> kept
        ],
    );

    let _scene_guard = paths::TEST_SCENES_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let prev_scenes = *paths::SCENES.lock().unwrap_or_else(PoisonError::into_inner);
    let prev_sun = paths::OF_SUN.load(Relaxed);
    let _reset = ResetScenes(prev_scenes, prev_sun);
    *paths::SCENES.lock().unwrap_or_else(PoisonError::into_inner) = [0x1000, probes_at];
    paths::OF_SUN.store(sun_at, Relaxed);

    let want = [hit(10000, 5.0, 1), hit(20000, 5.0, 1), MISS, MISS, MISS, MISS, MISS, hit(80000, 3.0, 1)];

    // 1. Separate batches within the same frame (same queue, 0-frame lag).
    // SAFETY: records of the test's.
    unsafe {
        s.d.rec.build(&[probes_rec], &[probes_at], &[]);
        s.d.rec.build(&[sun_rec], &[sun_at], &[]);
    }
    s.show(sun_at);
    assert_eq!(s.hits(), want, "same-frame cross-batch snapshot must merge 0x04/0xA4 small props into OF_SUN");

    // 2. Prior-frame snapshot fallback (next frame, OF_SUN built before SCENES[1] is rebuilt).
    s.d.r.rays.frame();
    // SAFETY: records of the test's.
    unsafe { s.d.rec.build(&[sun_rec], &[sun_at], &[]) };
    s.show(sun_at);
    assert_eq!(s.hits(), want, "prior-frame snapshot fallback must keep 0x04/0xA4 small props in OF_SUN");

    s.d.rec.segment();
    s.d.quiet();
}

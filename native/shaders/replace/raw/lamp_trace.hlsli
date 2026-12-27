// Raw local-light (lamp) shadows for DLSS Ray Reconstruction: compact, hand-written replacement for the four
// rate-specific lamp shadow trace programs (96ccb14ef981fd85 eighth / 4 tiles, 0e64f14fae060d04 quarter / 2 tiles,
// 002e93a6cc2aa355 half / 1 tile, dbdbf36298727135 full / 1 tile).
//
// Each wrapper defines:
//   LAMP_TILES    - number of 8x8 tiles owned by one workgroup (1, 2, or 4)
//   LAMP_WORK_OFF - byte offset of the work-item buffer in descriptor table 1 (416u or 448u)
//
// Bindings are a strict subset of the parent .interface / .views for all four hashes:
//   b0 space0 (UserData: ud[1].x = T0, ud[1].y = T1, ud[1].w = group_base)
//   t252 space1 (table_lists), t253 space1 (view_shifts), t248 space1 (scene0), s0 space0 (smp_alpha).
//
// Architecture:
// - Uniform hoisting: all descriptor slots, view shifts, view/world/lamp CBV constants, and per-light record fields
//   are loaded once per workgroup into scalar registers (SGPRs) via WaveReadLaneFirst.
// - Fast !casts light-level short-circuit: writes 255u to vtable_out for all LAMP_TILES with zero surface loads or rays.
//   The same for lamps that path traced light shines for itself (taken_lamps.hlsli).
// - Only pixels that the lamp can light get rays and count (lamp_reach.hlsli, and lamp_surface() for those that face
//   away from it). A tile without one stores 0, and the title's next pass takes the lamp out of it.
// - Per-tile 2-pass adaptive checkerboard (32 lanes x 2 pixels = 64 pixels per 8x8 tile):
//     Pass 0 traces 32 checkerboard pixels, Pass 1 the others, where the first ones cannot speak for them.
//     How many rays a pixel gets is lamp_tile()'s: few where the lamp's light was even last frame, all of them where the
//     tile lies on a shadow's edge.
// - Direct atlas_final output: paged tiles write full 8-bit linear visibility directly to atlas_final (T1 + 608)
//   without appending to the blur tile list (so b1eb5db3 / c0782359 dispatch 0 groups).
// - Single RayQuery + single shadow_rays_body call site inside a unified 2-turn loop keeps DXIL compact.

#ifndef LAMP_TILES
#error "LAMP_TILES must be defined before including lamp_trace.hlsli"
#endif
#ifndef LAMP_WORK_OFF
#error "LAMP_WORK_OFF must be defined before including lamp_trace.hlsli"
#endif

cbuffer UserData : register(b0, space0) { uint4 ud[2]; };

ByteAddressBuffer table_lists : register(t252, space1);
RaytracingAccelerationStructure scene0 : register(t248, space1);
SamplerState smp_alpha : register(s0, space0);

// view_shifts (t253 space1), table_cbv, shifted, shows_structure, ShadowRaysPass, shadow_rays_body come from here.
#include "../trace_shadow_rays.hlsli"
#define RESET_TABLES table_lists
#include "../reset_rays.hlsli"
#ifndef LAMP_RAW
#define LAMP_RAW 1
#endif
#include "../raw_lamps.hlsli"
#include "taken_lamps.hlsli"
#include "lamp_reach.hlsli"

// Wave-uniform descriptor slot and view-shift helpers (hoisted into SGPRs).
uint lamp_slot_u(uint table, uint entry)
{
    return WaveReadLaneFirst(table_lists.Load<uint>(((table + entry) >> 5u) << 2u));
}

uint lamp_tex_slot(uint table, uint entry)
{
    return min(lamp_slot_u(table, entry), 999999u);
}

uint lamp_shift_u(uint slot)
{
    return WaveReadLaneFirst(view_shifts.Load<uint>(min(slot, 2097151u) << 2u));
}

uint lamp_at(uint shift, uint off)
{
    uint sum = off + shift;
    return min((sum < shift) ? off : sum, 2147483584u) & 4294967292u;
}

uint lamp_load_fast(uint slot, uint shift, uint off)
{
    ByteAddressBuffer r = ResourceDescriptorHeap[slot];
    return r.Load<uint>(lamp_at(shift, off));
}

uint2 lamp_load2_fast(uint slot, uint shift, uint off)
{
    ByteAddressBuffer r = ResourceDescriptorHeap[slot];
    return r.Load2(lamp_at(shift, off));
}

uint3 lamp_load3_fast(uint slot, uint shift, uint off)
{
    ByteAddressBuffer r = ResourceDescriptorHeap[slot];
    return r.Load3(lamp_at(shift, off));
}

uint4 lamp_load4_fast(uint slot, uint shift, uint off)
{
    ByteAddressBuffer r = ResourceDescriptorHeap[slot];
    return r.Load4(lamp_at(shift, off));
}

struct LampBlock { uint slot; uint first; };

LampBlock lamp_block_u(uint table, uint entry)
{
    uint e = lamp_slot_u(table, entry);
    bool placed = (e >> 31u) != 0u;
    LampBlock b;
    b.slot = min(placed ? HEAP_VIEW_SLOT : e, 999999u);
    b.first = placed ? (e << 4u) : 0u;
    return b;
}

float4 lamp_block4(LampBlock b, uint row)
{
    ByteAddressBuffer r = ResourceDescriptorHeap[b.slot];
    return asfloat(r.Load4(min(b.first + (row << 4u), 2147483584u)));
}

// Per-dispatch constants and hoisted descriptor slots/shifts (all wave-uniform SGPRs).
struct LampView
{
    // View constants (T1 + 192)
    float reach;
    float top;
    float3 across;
    float3 down;
    float3 ahead;
    float2 size;
    float2 texel;

    // World constants (T0 + 768)
    float bump_half;
    uint world_frame_id;
    uint world_slot;
    uint world_shift;

    // Lamp CBV (T0 + 5696) & global reset CBV (T0 + 5824)
    uint atlas_cols;
    uint max_pages;
    uint frame;
    bool global_reset;

    // Hoisted G-buffer & noise texture slots
    uint depth_slot;
    uint normal_slot;
    uint rough_slot;
    uint stencil_slot;
    uint kind_slot;
    uint thin_slot;
    uint detail_slot;
    uint lower_normal_slot;
    uint marks_slot;
    uint strands_slot;
    uint strands_shift;
    uint fibre_tex_slot;
    uint noise_slot;
    uint shading_cbv_slot;
    uint shading_cbv_first;

    // Hoisted material / curve / RT record / light bias buffer slots & shifts
    uint materials_slot;
    uint materials_shift;
    uint mat_flags_slot;
    uint mat_flags_shift;
    uint curves_slot;
    uint curves_shift;
    uint records_slot;
    uint records_shift;
    uint palette_slot;
    uint light_bias_slot;
    uint light_bias_shift;

    // Hoisted pass output / history slots & shifts
    uint page_counter_slot;
    uint page_counter_shift;
    uint vtable_out_slot;
    uint class_table_out_slot;
    uint atlas_history_slot;
    uint atlas_final_slot;
    uint tile_flags_slot;
    uint prev_vtable_slot;
    uint prev_bounds_slot;
    uint prev_bounds_shift;
    uint prev_offsets_slot;
    uint prev_offsets_shift;
};

// Per-workgroup light record fields (all wave-uniform SGPRs).
struct LampLight
{
    uint index;
    float3 centre;
    float3 axis_a;
    float3 axis_b;
    uint shape;
    bool casts;
    bool light_moved;
    int2 vtable_base;

    // What it can light, and where its record is (for the planes)
    LampReach reach;
    uint record_slot;
    uint record_shift;
    uint record_at;

    // Its tiles in last frame's table: where they begin, how many there are, and which columns are its own
    bool has_before;
    int2 before_base;
    int2 before_size;
    int2 before_columns;
    uint tlas_slot;
    bool has_tlas;
    float gap;
    float disk_edge;
    float2 size;
    float lod_size;
    float light_extent;
    float bias;
    uint key52;
    uint key53;
};

// Per-pixel surface state (held in VGPRs across extra rays on moving shadow edges).
struct LampPixel
{
    float3 pos;
    float3 normal;
    float slope;
    float off_min;
    float off_add;
    float thick;
    float back;
    uint curve;
    uint cls;
    uint material;
    float tmin_add;
    float lod_scale;
};

struct LampRayHit
{
    bool lit;
    bool hit_moved;
};

float3 lamp_unit(float3 n)
{
    return n * rsqrt(dot(n, n));
}

float3 lamp_ahead(LampView v, float2 at)
{
    return v.ahead + (v.across * at.x + v.down * at.y);
}

// 12:12 octahedral normal in three unorm8 channels (.yzw of T0 + 4672 or .xyz of T0 + 3488).
float3 lamp_octahedral12(float3 texel)
{
    uint low = (uint(255.0f * texel.y) << 8u) | uint(255.0f * texel.x);
    float2 e;
    e.x = (0.00024420025874860584735870361328125f * float(4095u & low)) * 2.0f - 1.0f;
    e.y = (0.00024420025874860584735870361328125f * float((((uint(255.0f * texel.z) << 16u) | low) >> 12u) & 4095u)) * 2.0f - 1.0f;
    float z = (1.0f - abs(e.x)) - abs(e.y);
    float fold = clamp(-z, 0.0f, 1.0f);
    e.x += (0.0f <= e.x) ? -fold : fold;
    e.y += (0.0f <= e.y) ? -fold : fold;
    return lamp_unit(float3(e, z));
}

// 8:8 octahedral normal in two unorm8 channels (detail.zw for kind == 6, cls != 5).
float3 lamp_octahedral8(float2 zw)
{
    float2 e = zw * 2.0f - 1.0f;
    float z = (1.0f - abs(e.x)) - abs(e.y);
    float fold = clamp(-z, 0.0f, 1.0f);
    e.x += (0.0f <= e.x) ? -fold : fold;
    e.y += (0.0f <= e.y) ? -fold : fold;
    return lamp_unit(float3(e, z));
}

// Depth-buffer triangle geometric normal (matches 002e93a6 lines 531-703).
float3 lamp_geometric(LampView v, uint2 pixel, float2 at, float3 pos)
{
    int2 last = int2(v.size - 1.0f);
    int step_x = (float(int(pixel.x)) == (v.size.x - 1.0f)) ? -1 : 1;
    int step_y = (float(int(pixel.y)) == (v.size.y - 1.0f)) ? -1 : 1;
    int2 p = int2(pixel);
    int2 here = clamp(p, 0, last);
    Texture2D<float4> depth_tex = ResourceDescriptorHeap[v.depth_slot];
    float d_r = v.reach * (1.0f / (v.top - abs(depth_tex.Load(int3(clamp(p.x + step_x, 0, last.x), here.y, 0)).x)));
    float d_b = v.reach * (1.0f / (v.top - abs(depth_tex.Load(int3(here.x, clamp(p.y + step_y, 0, last.y), 0)).x)));
    float3 right = lamp_ahead(v, float2(v.texel.x * (float(step_x) * 2.0f) + at.x, at.y)) * d_r - pos;
    float3 below = lamp_ahead(v, float2(at.x, v.texel.y * -(float(step_y) * 2.0f) + at.y)) * d_b - pos;
    float3 gn = lamp_unit(cross(below, right));
    return ((step_x != step_y) ? -1.0f : 1.0f) * gn;
}

// Shading normal for fibre/blended materials (kinds 21, 22, 29; matches 002e93a6 lines 1115-1687).
float3 lamp_shading(LampView v, uint2 pixel, uint kind, float3 normal, float4 cover, float4 detail, float height)
{
    uint bit = uint(v.size.x * float(pixel.y) + float(pixel.x));
    Buffer<float4> marks = ResourceDescriptorHeap[v.marks_slot];
    uint marked = (1u << (bit & 31u)) & asuint(marks.Load(min(bit >> 5u, 134217727u)).x);

    Texture2D<float4> lower_tex = ResourceDescriptorHeap[v.lower_normal_slot];
    float4 lower = lower_tex.Load(int3(pixel, 0));
    float3 under = lamp_octahedral12(lower.xyz);
    float weight = 1.0f - lower.w;
    uint blends = (uint(255.0f * height) >> 6u) & 1u;

    if (kind == 29u)
    {
        if ((blends == 0u) || (marked == 0u))
        {
            return normal;
        }
        float3 mixed = lamp_unit((under - normal) * weight + normal);
        return lamp_unit((mixed - normal) * weight + normal);
    }

    uint word = uint(255.0f * detail.y);
    uint strand = ((word << 8u) & 1792u) | uint(255.0f * detail.x);
    float3 along = float3(1.0f, 0.0f, 0.0f);
    float3 beside = float3(0.0f, 1.0f, 0.0f);
    float3 axis = float3(0.0f, 0.0f, 1.0f);
    float3 base = normal;
    LampBlock scbv = { v.shading_cbv_slot, v.shading_cbv_first };
    if (strand != 2047u)
    {
        float3 t = asfloat(lamp_load3_fast(v.strands_slot, v.strands_shift, strand * 32u));
        axis = asfloat(lamp_load3_fast(v.strands_slot, v.strands_shift, strand * 32u + 12u));
        along = lamp_unit(t - axis * dot(t, axis));
        beside = lamp_unit(cross(t, axis));
        if (1.0f > detail.z)
        {
            float2 scale = lamp_block4(scbv, 3u).zw;
            Texture2D<float4> fibre_tex = ResourceDescriptorHeap[v.fibre_tex_slot];
            float2 ripple = scale.x * (fibre_tex.SampleLevel(smp_alpha, scale.y * cover.yz, 0.0f).xy * 2.0f - 1.0f);
            base = lamp_unit((1.0f - detail.z) * (along * ripple.x + beside * ripple.y) + normal);
        }
    }
    float3 mixed = lamp_unit(weight * (under - base) + base);

    float3 bent = normal;
    float amount = ((word & 8u) == 0u) ? detail.z : 0.0f;
    if ((0.01960784383118152618408203125f < amount) && (strand != 2047u))
    {
        float2 e = cover.yz * 2.0f - 1.0f;
        float3 w = along * e.x + beside * e.y;
        float3 shape = lamp_block4(scbv, 5u).xyz;
        float3 low = shape.y * (w * -rsqrt(max(dot(w, w), 1e-12f)) - axis) + axis;
        float rad = clamp(length(e) * shape.x, 0.0f, 1.0f);
        float3 high = (axis - low) * ((rad > 0.0f) ? exp2(shape.z * log2(rad)) : 0.0f) + low;
        bent = lamp_unit(amount * (lamp_unit(high) - normal) + normal);
    }
    return (blends != 0u) ? lamp_unit((mixed - bent) * weight + bent) : bent;
}

// What lamp_surface() says of a pixel besides its surface.
static const uint LAMP_MOVES = 1u;     // of a person or of something that can move
static const uint LAMP_SMOOTH = 2u;
static const uint LAMP_SKIN = 4u;
static const uint LAMP_INDOORS = 8u;

// Per-pixel surface setup with conservative opaque back-face early-reject.
// Returns true if strictly back-facing opaque (vis = 0, skip remaining G-buffer loads & RayQuery).
bool lamp_surface(LampView v, LampLight l, uint2 pixel, float dist, out LampPixel s, out uint marks)
{
    s = (LampPixel)0;
    marks = 0u;

    float2 at = v.texel * (0.5f + float2(pixel)) * float2(2.0f, -2.0f) + float2(-1.0f, 1.0f);
    float3 pos = dist * lamp_ahead(v, at);

    Texture2D<float4> normal_tex = ResourceDescriptorHeap[v.normal_slot];
    float4 norm_raw = normal_tex.Load(int3(pixel, 0));
    float3 normal = lamp_octahedral12(norm_raw.yzw);
    Texture2D<float4> kind_tex = ResourceDescriptorHeap[v.kind_slot];
    uint kind_raw = uint(255.0f * kind_tex.Load(int3(pixel, 0)).w);
    uint kind = 31u & kind_raw;
    bool skin = (kind == 19u) || (kind == 20u);
    bool has_thin_back = ((0x101c18fcu >> kind) & 1u) != 0u;
    bool back_possible = has_thin_back || (kind == 27u) || (kind == 29u);
    bool is_fibre = (kind == 21u) || (kind == 22u);

    Texture2D<float4> stencil_tex = ResourceDescriptorHeap[v.stencil_slot];
    uint stencil = asuint(stencil_tex.Load(int3(pixel, 0)).y);
    // What the title takes for movable (ffd9788ba9fec033: (s & 3) == 1, (s & 7) == 2, bit 6). Bit 3 says that the pixel is
    // indoors (tiled_lighting.hlsli), where nothing need move.
    bool movable = ((stencil & 3u) == 1u) || ((stencil & 7u) == 2u) || ((stencil & 64u) != 0u) || skin;
    marks = (movable ? LAMP_MOVES : 0u)
        | ((norm_raw.x > 0.75f) ? LAMP_SMOOTH : 0u)
        | (skin ? LAMP_SKIN : 0u)
        | (((stencil & 8u) != 0u) ? LAMP_INDOORS : 0u);

    // Conservative opaque back-face reject: entire area light lies behind surface tangent plane and back == 0.
    // `marks` is read above so back-facing moving/character contours still trigger elevated spp.
    float3 to_center = l.centre - pos;
    if (!back_possible && !is_fibre && (dot(normal, to_center) <= -l.light_extent))
    {
        return true;
    }

    uint cls = 7u & stencil;
    Texture2D<float4> rough_tex = ResourceDescriptorHeap[v.rough_slot];
    float4 rough = rough_tex.Load(int3(pixel, 0));

    float4 thin = 0.0f;
    float back = 0.0f;
    if (has_thin_back || (kind == 27u))
    {
        Texture2D<float4> thin_tex = ResourceDescriptorHeap[v.thin_slot];
        thin = thin_tex.Load(int3(pixel, 0));
        back = (kind == 27u)
            ? (0.066666670143604278564453125f * float((uint(255.0f * thin.w) >> 4u) & 15u))
            : thin.w;
    }

    uint curve = 0u;
    float4 detail = 0.0f;
    bool has_detail = false;
    if ((kind == 6u) || (kind == 19u) || (kind == 29u))
    {
        Texture2D<float4> detail_tex = ResourceDescriptorHeap[v.detail_slot];
        detail = detail_tex.Load(int3(pixel, 0));
        has_detail = true;
        if (kind == 19u)
        {
            bool late = 32767u < ((uint(255.0f * detail.w) << 8u) + uint(255.0f * detail.z));
            curve = lamp_load_fast(v.world_slot, v.world_shift, late ? 1504u : 1508u);
        }
        else if (kind == 29u)
        {
            back = detail.w;
            curve = uint(255.0f * detail.x) & 127u;
        }
    }

    // Shading normal (replaces ray normal for kinds 21, 22, 29; kind 6 with cls != 5 uses 8-bit oct detail.zw).
    float3 shading = normal;
    if (is_fibre || (kind == 29u))
    {
        if (!has_detail)
        {
            Texture2D<float4> detail_tex = ResourceDescriptorHeap[v.detail_slot];
            detail = detail_tex.Load(int3(pixel, 0));
        }
        if (is_fibre)
        {
            Texture2D<float4> thin_tex = ResourceDescriptorHeap[v.thin_slot];
            thin = thin_tex.Load(int3(pixel, 0));
        }
        shading = lamp_shading(v, pixel, kind, normal, thin, detail, rough.x);
    }

    float3 ray_normal = ((kind == 6u) && (cls != 5u)) ? lamp_octahedral8(detail.zw) : shading;

    // Bit-exact slope skip: slope <= 1 and u3 < 1 imply slope * unit * (1 + u3) < 2 * unit.
    float unit = ((0.0f < back) && (kind != 19u) && (kind != 29u) && (cls != 5u))
        ? 0.004999999888241291046142578125f
        : 0.001000000047497451305389404296875f;
    float off_min = ((cls & 3u) == 1u) ? 0.0f : (0.004999999888241291046142578125f * (0.5f * dist));
    float slope = 0.0f;
    if (off_min < (2.0f * unit))
    {
        float3 geometric = lamp_geometric(v, pixel, at, pos);
        float lean = dot(geometric, shading);
        float lean2 = lean * lean;
        slope = clamp(1.0f - lean2 * lean2, 0.0f, 1.0f) * unit;
    }

    uint material = (uint(255.0f * rough.w) << 8u) | uint(255.0f * rough.z);
    float thick = 0.0f;
    if (material != 65535u)
    {
        uint entry = lamp_load_fast(v.materials_slot, v.materials_shift, material * 48u + 12u) >> 16u;
        uint flags_word = lamp_load_fast(v.mat_flags_slot, v.mat_flags_shift, entry * 32u + 24u);
        thick = 0.0039215688593685626983642578125f * float((flags_word >> 24u) & 255u);
    }

    bool kind_hi_bit = ((kind_raw >> 7u) & 1u) != 0u;
    float off_add = ((cls == 4u) && (kind_hi_bit || (75.0f < dist))) ? 0.1550000011920928955078125f : 0.0f;

    float tmin_add = 0.0f;
    if ((kind != 6u) && !is_fibre && (kind != 29u))
    {
        float h = rough.x * 2.0f - 1.0f;
        float sunk = (h * abs(h)) * (5.75904178619384765625f * v.bump_half);
        tmin_add = 3.0f * min(abs(sunk), v.bump_half);
    }

    s.pos = pos;
    s.normal = ray_normal;
    s.slope = slope;
    s.off_min = off_min;
    s.off_add = off_add;
    s.thick = thick;
    s.back = back;
    s.curve = curve;
    s.cls = cls;
    s.material = material;
    s.tmin_add = tmin_add;
    s.lod_scale = l.lod_size * rsqrt(max(dot(to_center, to_center), 1e-12f));
    return false;
}

// Load one 128x128x8 STBN slice per pixel per frame so Cranley-Patterson shifted Sobol
// preserves 2D spatial blue noise and 8-frame inter-frame temporal STBN anti-correlation.
float3 lamp_noise(LampView v, LampLight l, uint2 pixel)
{
    Buffer<float4> noise_buf = ResourceDescriptorHeap[v.noise_slot];
    uint noise = asuint(noise_buf.Load(lamp_noise_index(pixel, l.index, v.frame)).x);
    return 0.00390625f * (0.5f + float3((noise >> 8u) & 255u, noise & 255u, (noise >> 16u) & 255u));
}

// Single unified ray trace helper: one RayQuery and one shadow_rays_body call site for both fixed and heap TLAS.
LampRayHit lamp_trace_ray(LampView v, LampLight l, LampPixel s, float3 base_u, uint r_idx)
{
    LampRayHit res;
    res.lit = true;
    res.hit_moved = false;

    if (!l.has_tlas)
    {
        return res;
    }

    // Exact 16-point 2D Sobol (0,4,2)-net scaled by 1/16: every power-of-2 prefix
    // (1, 2, 4, 8, 16) is an unbiased stratified (0,m,2)-net on the area light.
    // Because base_u is an odd half-integer / 256 and sob * 0.0625 is an even multiple / 256,
    // u.xy can never equal 0.5 (so `q.x` and `q.y` in reset_light_point are guaranteed non-zero).
    static const uint2 SOBOL16[16] = {
        uint2( 0u,  0u), uint2( 8u,  8u), uint2( 4u, 12u), uint2(12u,  4u),
        uint2( 2u, 10u), uint2(10u,  2u), uint2( 6u,  6u), uint2(14u, 14u),
        uint2( 1u, 15u), uint2( 9u,  7u), uint2( 5u,  3u), uint2(13u, 11u),
        uint2( 3u,  5u), uint2(11u, 13u), uint2( 7u,  9u), uint2(15u,  1u)
    };
    uint2 sob = SOBOL16[r_idx & 15u];
    float3 u = frac(base_u + float3(float(sob.x), float(sob.y), float(sob.x)) * 0.0625f);
    float u1 = u.x;
    float u2 = u.y;
    float u3 = u.z;

    float offset = max(min(0.0500000007450580596923828125f, max(s.slope * (1.0f + u3), s.off_min)) + s.off_add, s.thick);
    float3 origin = s.pos + s.normal * offset;
    float3 to_point = reset_light_point(l.shape, l.centre - origin, l.axis_a, l.axis_b, l.size, u1, u2);
    float d2 = max(dot(to_point, to_point), 1e-12f);
    float reach = sqrt(d2);
    float3 direction = to_point * rsqrt(d2);
    float ndotl = dot(s.normal, direction);

    // Backlit transmission origin flip (matches reset_rays.hlsli lines 133-153 & 002e93a6 lines 2379-2472).
    if ((s.cls != 5u) && (0.0f < s.back) && (0.0f > ndotl))
    {
        bool keep = false;
        if (s.cls == 0u)
        {
            uint entry = lamp_load_fast(v.materials_slot, v.materials_shift, s.material * 48u + 12u) >> 16u;
            keep = ((lamp_load_fast(v.mat_flags_slot, v.mat_flags_shift, entry * 32u + 24u) >> 20u) & 1u) != 0u;
        }
        if (!keep)
        {
            float depth = ((s.cls & 3u) == 1u) ? 0.02999999932944774627685546875f : 0.100000001490116119384765625f;
            if (s.curve != 0u)
            {
                float3 k = asfloat(lamp_load3_fast(v.curves_slot, v.curves_shift, s.curve * 48u + 36u));
                float rem = saturate(1.0f - s.back);
                depth = ((rem > 0.0f) ? exp2(k.x * log2(rem)) : 0.0f) * (k.z - k.y) + k.y;
            }
            origin = s.pos - s.normal * depth;
            offset = -depth;
        }
    }

    float tmin = 0.001000000047497451305389404296875f + 0.001000000047497451305389404296875f * u3 + s.tmin_add;
    float tmax = max(reach - l.gap - l.bias - l.disk_edge - abs(ndotl) * offset, tmin);
    float t0 = max(tmin, 0.0f);

    if (!isfinite(t0) || !isfinite(tmax) || !(t0 < tmax) || !all(isfinite(origin)) || !all(isfinite(direction)))
    {
        return res;
    }

    ShadowRaysPass p;
    p.records = v.records_slot;
    p.palette = v.palette_slot;
    p.key52 = l.key52;
    p.key53 = l.key53;
    p.lod_scale = s.lod_scale;
    p.zero_term = origin;

    RayDesc ray = { origin, t0, direction, tmax };
    RayQuery<RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH | RAY_FLAG_CULL_BACK_FACING_TRIANGLES | RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES> q;
    if (l.tlas_slot == 0u)
    {
        q.TraceRayInline(scene0, RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH | RAY_FLAG_CULL_BACK_FACING_TRIANGLES, 0xD5u, ray);
    }
    else
    {
        RaytracingAccelerationStructure heap_scene = ResourceDescriptorHeap[l.tlas_slot];
        q.TraceRayInline(heap_scene, RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH | RAY_FLAG_CULL_BACK_FACING_TRIANGLES, 0xD5u, ray);
    }

    uint count = 0u;
    while (q.Proceed())
    {
        count += 1u;
        if (count > 65534u)
        {
            q.Abort();
            break;
        }
        ShadowRaysCandidate c;
        c.t = q.CandidateTriangleRayT();
        float2 b = q.CandidateTriangleBarycentrics();
        c.i = b.x;
        c.j = b.y;
        c.contribution = q.CandidateInstanceContributionToHitGroupIndex();
        c.geometry = q.CandidateGeometryIndex();
        c.instance_id = q.CandidateInstanceID();
        c.primitive = q.CandidatePrimitiveIndex();
        if (shadow_rays_body(c, p, smp_alpha) == 4294967295u)
        {
            q.CommitNonOpaqueTriangleHit();
            q.Abort();
        }
    }

    if (q.CommittedStatus() == COMMITTED_TRIANGLE_HIT)
    {
        res.lit = false;
        uint record = q.CommittedGeometryIndex() + (16383u & q.CommittedInstanceContributionToHitGroupIndex());
        uint rec = record * 116u;
        if (lamp_load_fast(v.records_slot, v.records_shift, rec + 8u) == v.world_frame_id)
        {
            uint rec4 = lamp_load_fast(v.records_slot, v.records_shift, rec + 4u);
            if (((rec4 & 8u) != 0u)
                || (lamp_load_fast(v.records_slot, v.records_shift, rec + 20u) != 0u)
                || ((lamp_load_fast(v.records_slot, v.records_shift, rec + 88u) & 0x07fbfdfeu) != 0u))
            {
                res.hit_moved = true;
            }
        }
    }
    else if (count > 65534u)
    {
        res.lit = false;
    }

    return res;
}

// The word last frame's table has for one of the lamp's tiles: 0 dark, 255 lit, 256 and more a page of its own.
// LAMP_NONE where the lamp had none there.
static const uint LAMP_NONE = 4294967295u;

uint lamp_before(LampView v, LampLight l, int2 tile)
{
    int2 at = l.before_base + tile;
    if (!l.has_before || (tile.x < l.before_columns.x) || (tile.x > l.before_columns.y) || any(at < 0) || any(at >= l.before_size))
    {
        return LAMP_NONE;
    }
    Texture2D<float4> last = ResourceDescriptorHeap[v.prev_vtable_slot];
    return asuint(last.Load(int3(at, 0)).x);
}

// Hoist all per-dispatch uniform constants, descriptor slots, and view shifts once per workgroup.
LampView lamp_load_view(uint T0, uint T1, LampBlock lamp_cbv)
{
    LampView v;

    uint view_raw = lamp_slot_u(T1, 192u);
    uint view_slot = min(view_raw, 999999u);
    uint view_shift = lamp_shift_u(view_raw);
    float4 va = asfloat(lamp_load4_fast(view_slot, view_shift, 4u));
    float4 vb = asfloat(lamp_load4_fast(view_slot, view_shift, 20u));
    float4 vc = asfloat(lamp_load4_fast(view_slot, view_shift, 36u));
    float4 vd = asfloat(lamp_load4_fast(view_slot, view_shift, 68u));
    v.reach = va.y;
    v.top = va.z + 1.0f;
    v.across = float3(va.w, vb.z, vc.y);
    v.down = float3(vb.x, vb.w, vc.z);
    v.ahead = float3(vb.y, vc.x, vc.w);
    v.size = vd.xy;
    v.texel = vd.zw;

    uint world_raw = lamp_slot_u(T0, 768u);
    v.world_slot = min(world_raw, 999999u);
    v.world_shift = lamp_shift_u(world_raw);
    v.bump_half = WaveReadLaneFirst(asfloat(lamp_load_fast(v.world_slot, v.world_shift, 308u)) * 0.5f);
    v.world_frame_id = WaveReadLaneFirst(lamp_load_fast(v.world_slot, v.world_shift, 1808u));

    uint4 r5 = asuint(lamp_block4(lamp_cbv, 5u));
    v.atlas_cols = WaveReadLaneFirst(max(r5.x, 1u));
    v.max_pages = WaveReadLaneFirst(r5.y);
    v.frame = WaveReadLaneFirst(uint(lamp_block4(lamp_cbv, 12u).y));

    LampBlock reset_cbv = lamp_block_u(T0, 5824u);
    v.global_reset = WaveReadLaneFirst(asuint(lamp_block4(reset_cbv, 13u).y) != 0u);

    v.depth_slot = lamp_tex_slot(T0, 3968u);
    v.normal_slot = lamp_tex_slot(T0, 4672u);
    v.rough_slot = lamp_tex_slot(T0, 4000u);
    v.stencil_slot = lamp_tex_slot(T0, 1728u);
    v.kind_slot = lamp_tex_slot(T0, 2336u);
    v.thin_slot = lamp_tex_slot(T0, 3008u);
    v.detail_slot = lamp_tex_slot(T0, 5056u);
    v.lower_normal_slot = lamp_tex_slot(T0, 3488u);
    v.marks_slot = lamp_tex_slot(T0, 416u);
    uint strands_raw = lamp_slot_u(T0, 992u);
    v.strands_slot = min(strands_raw, 999999u);
    v.strands_shift = lamp_shift_u(strands_raw);
    v.fibre_tex_slot = lamp_tex_slot(T0, 1472u);
    v.noise_slot = lamp_tex_slot(T0, 1312u);

    LampBlock scbv = lamp_block_u(T0, 5568u);
    v.shading_cbv_slot = scbv.slot;
    v.shading_cbv_first = scbv.first;

    uint mat_raw = lamp_slot_u(T0, 1344u);
    v.materials_slot = min(mat_raw, 999999u);
    v.materials_shift = lamp_shift_u(mat_raw);
    uint mf_raw = lamp_slot_u(T0, 224u);
    v.mat_flags_slot = min(mf_raw, 999999u);
    v.mat_flags_shift = lamp_shift_u(mf_raw);
    uint crv_raw = lamp_slot_u(T0, 1440u);
    v.curves_slot = min(crv_raw, 999999u);
    v.curves_shift = lamp_shift_u(crv_raw);
    uint rec_raw = lamp_slot_u(T0, 640u);
    v.records_slot = min(rec_raw, 999999u);
    v.records_shift = lamp_shift_u(rec_raw);
    v.palette_slot = lamp_tex_slot(T0, 448u);
    uint lb_raw = lamp_slot_u(T0, 320u);
    v.light_bias_slot = min(lb_raw, 999999u);
    v.light_bias_shift = lamp_shift_u(lb_raw);

    uint pc_raw = lamp_slot_u(T1, 384u);
    v.page_counter_slot = min(pc_raw, 999999u);
    v.page_counter_shift = lamp_shift_u(pc_raw);
    v.vtable_out_slot = lamp_tex_slot(T1, 640u);
    v.class_table_out_slot = lamp_tex_slot(T1, 544u);
    v.atlas_history_slot = lamp_tex_slot(T1, 576u);
    v.atlas_final_slot = lamp_tex_slot(T1, 608u);
    v.tile_flags_slot = lamp_tex_slot(T1, 672u);

    v.prev_vtable_slot = lamp_tex_slot(T1, 320u);
    uint pb_raw = lamp_slot_u(T1, 128u);
    v.prev_bounds_slot = min(pb_raw, 999999u);
    v.prev_bounds_shift = lamp_shift_u(pb_raw);
    uint po_raw = lamp_slot_u(T1, 160u);
    v.prev_offsets_slot = min(po_raw, 999999u);
    v.prev_offsets_shift = lamp_shift_u(po_raw);

    return v;
}

// Hoist all per-light record fields once per workgroup into scalar SGPRs.
LampLight lamp_load_light(LampView v, uint T0, uint T1, uint light_idx)
{
    LampLight l;
    l.index = light_idx;

    uint lights_raw = lamp_slot_u(T0, 864u);
    uint lights_slot = min(lights_raw, 999999u);
    uint lights_shift = lamp_shift_u(lights_raw);
    uint at = light_idx << 9u;

    uint3 r0 = lamp_load3_fast(lights_slot, lights_shift, at);
    uint4 r20 = lamp_load4_fast(lights_slot, lights_shift, at + 20u);
    uint r36 = lamp_load_fast(lights_slot, lights_shift, at + 36u);
    uint r52 = lamp_load_fast(lights_slot, lights_shift, at + 52u);
    uint r84 = lamp_load_fast(lights_slot, lights_shift, at + 84u);
    uint4 r96 = lamp_load4_fast(lights_slot, lights_shift, at + 96u);
    uint4 r128 = lamp_load4_fast(lights_slot, lights_shift, at + 128u);

    l.centre = WaveReadLaneFirst(asfloat(r0));
    l.shape = WaveReadLaneFirst(r20.y >> 30u);
    bool casts_flag_28 = (r20.y & 0x10000000u) != 0u;
    bool casts_traced = ((r96.w >> 21u) & 1u) != 0u;
    l.casts = WaveReadLaneFirst(casts_flag_28 && casts_traced);
    // Bit 22 only says that the record holds how far the lamp moved (+132). The title asks for more than a thousandth.
    l.light_moved = WaveReadLaneFirst((((r96.w >> 22u) & 1u) != 0u) && (f16tof32(r128.y & 65535u) > 0.001f));

    // Its tiles of last frame, as lamp_prev_value() finds them (raw_lamps.hlsli).
    uint prev_slot = WaveReadLaneFirst((r52 >> 16u) & 511u);
    uint2 prev_columns = lamp_load2_fast(v.prev_bounds_slot, v.prev_bounds_shift, prev_slot << 3u);
    uint2 prev_offset = lamp_load2_fast(v.prev_offsets_slot, v.prev_offsets_shift, prev_slot << 3u);
    Texture2D<float4> last = ResourceDescriptorHeap[v.prev_vtable_slot];
    uint2 last_size;
    last.GetDimensions(last_size.x, last_size.y);
    l.has_before = (prev_slot < 511u) && !v.global_reset;
    l.before_base = WaveReadLaneFirst(int2(prev_offset) >> 3);
    l.before_size = WaveReadLaneFirst(int2(last_size));
    // A tile is one of its own from column x to column y, both told in pixels.
    l.before_columns = WaveReadLaneFirst(int2((min(prev_columns, 0x7ffffff0u) + uint2(7u, 0u)) >> 3u));

    // What it can light.
    uint2 r56 = lamp_load2_fast(lights_slot, lights_shift, at + 56u);
    uint r68 = lamp_load_fast(lights_slot, lights_shift, at + 68u);
    float end = asfloat(lamp_load_fast(v.light_bias_slot, v.light_bias_shift, light_idx << 3u));
    l.reach = lamp_reach_of(WaveReadLaneFirst(lamp_load_fast(lights_slot, lights_shift, at + 12u)), WaveReadLaneFirst(r20),
        WaveReadLaneFirst(uint2(r36, lamp_load_fast(lights_slot, lights_shift, at + 40u))),
        WaveReadLaneFirst(lamp_load_fast(lights_slot, lights_shift, at + 44u)), WaveReadLaneFirst(r56),
        WaveReadLaneFirst(r68), WaveReadLaneFirst(lamp_load_fast(lights_slot, lights_shift, at + 92u)), WaveReadLaneFirst(end));
    l.record_slot = lights_slot;
    l.record_shift = lights_shift;
    l.record_at = at;

    uint cur_slot = WaveReadLaneFirst(r84 & 511u);
    uint cur_off_raw = lamp_slot_u(T1, 64u);
    uint2 cur_off = lamp_load2_fast(min(cur_off_raw, 999999u), lamp_shift_u(cur_off_raw), cur_slot << 3u);
    l.vtable_base = WaveReadLaneFirst(int2(int(cur_off.x) / 8, int(cur_off.y) / 8));

    l.axis_a = WaveReadLaneFirst(lamp_unit(float3(f16tof32(r20.x & 65535u), f16tof32(r20.x >> 16u), f16tof32(r20.y & 65535u))));
    l.axis_b = WaveReadLaneFirst(lamp_unit(float3(f16tof32(r20.w & 65535u), f16tof32(r20.w >> 16u), f16tof32(r36 & 65535u))));

    uint tlas_slot = WaveReadLaneFirst(r96.x & 16777215u);
    l.tlas_slot = tlas_slot;
    l.has_tlas = (tlas_slot == 0u) || WaveReadLaneFirst(shows_structure(tlas_slot));

    l.gap = WaveReadLaneFirst(f16tof32(r96.z & 65535u));
    float disk_edge = 0.0f;
    if (l.shape == 1u)
    {
        uint r64 = lamp_load_fast(lights_slot, lights_shift, at + 64u);
        disk_edge = 0.0039215688593685626983642578125f * float((r64 >> 24u) & 255u);
    }
    l.disk_edge = WaveReadLaneFirst(disk_edge);

    float2 size_raw = float2(f16tof32(r128.x & 65535u), f16tof32(r128.x >> 16u));
    l.size = WaveReadLaneFirst(max(size_raw, 0.00999999977648258209228515625f));
    l.lod_size = WaveReadLaneFirst(max(max(size_raw.x, size_raw.y), 9.9999997473787516355514526367188e-05f));
    // Conservative bounding radius for all 4 shapes (sphere, disk, tube, rectangle).
    l.light_extent = WaveReadLaneFirst(length(l.size) + l.gap + 0.05f);

    l.bias = WaveReadLaneFirst(asfloat(lamp_load_fast(v.light_bias_slot, v.light_bias_shift, (light_idx << 3u) | 4u)));
    l.key52 = WaveReadLaneFirst(((r36 << 5u) & 4292870144u) | (r96.w & 2097151u));
    l.key53 = WaveReadLaneFirst(((((r96.w >> 23u) & 1u) != 0u) ? 2147483648u : 0u) | ((r128.w >> 3u) & 2097151u));
    return l;
}

// The most rays a pixel of a tile gets: where the tile lies on a shadow's edge. `moves`: something that the rays meet, or
// the lamp itself, moved. Rooms get as many as what moves, for their lamps are near and their shadows soft and wide.
uint lamp_most(uint marks, bool moves)
{
    uint fine = marks & (LAMP_MOVES | LAMP_SMOOTH | LAMP_INDOORS);
    return ((marks & LAMP_SKIN) != 0u) ? 16u : ((moves || (fine != 0u)) ? 8u : 4u);
}

// Whether the lamp can light each of the lane's two pixels, `dist` away from the camera. No surface is looked at for it.
bool2 lamp_can_light(LampView v, LampLight l, uint2 p0, uint2 p1, float2 dist, bool2 surface)
{
    float3 to[2];
    [unroll] for (uint i = 0u; i < 2u; i++)
    {
        float2 at = v.texel * (0.5f + float2((i == 0u) ? p0 : p1)) * float2(2.0f, -2.0f) + float2(-1.0f, 1.0f);
        to[i] = l.centre - ((i == 0u) ? dist.x : dist.y) * lamp_ahead(v, at);
    }
    bool can0 = surface.x && lamp_reaches(l.reach, to[0]);
    bool can1 = surface.y && lamp_reaches(l.reach, to[1]);
    [loop] for (uint k = 0u; k < l.reach.planes; k++)
    {
        float4 plane = WaveReadLaneFirst(asfloat(lamp_load4_fast(l.record_slot, l.record_shift, l.record_at + 160u + (k << 5u))));
        can0 = can0 && lamp_reach_plane(plane, to[0]);
        can1 = can1 && lamp_reach_plane(plane, to[1]);
    }
    if (lamp_reach_marked(l.reach.set))
    {
        Texture2D<float4> stencil_tex = ResourceDescriptorHeap[v.stencil_slot];
        can0 = can0 && lamp_reach_marks(l.reach.set, asuint(stencil_tex.Load(int3(p0, 0)).y));
        can1 = can1 && lamp_reach_marks(l.reach.set, asuint(stencil_tex.Load(int3(p1, 0)).y));
    }
    return bool2(can0, can1);
}

// Process one 8x8 tile (32 lanes x 2 checkerboard pixels/lane = 64 pixels).
//
// A pixel that the lamp cannot light, for its reach or because the surface faces away, asks for no ray and has no say.
// The others first get a few rays, and if those see both light and shadow the tile lies on a shadow's edge: every pixel
// gets lamp_most() rays. If they agree, the whole tile is lit or dark. How many the first few are:
//   - a tile that was on an edge last frame gets all of them at once, and is taken for even only when all agree. So a
//     faint edge that few rays find is not there in one frame and gone in the next;
//   - a tile that had the same light as the eight around it is far from every edge: one ray in every second pixel, or two
//     in all where something can move;
//   - all others, beside an edge or new to the lamp: two in all, in rooms and where something moved four.
// Counted on a dump of a room with 14 lamps: a third of the rays that eight in every pixel take, with the same noise.
void lamp_tile(LampView v, LampLight l, uint2 tile, uint lane)
{
    uint2 tile_origin = tile << 3u;
    uint2 vt_coord = uint2(l.vtable_base + int2(tile));

    uint2 pair = tile_origin + uint2(lane & 7u, ((lane >> 3u) & 3u) << 1u);
    uint parity = (v.frame + lane) & 1u;
    uint2 p0 = pair + uint2(0u, parity);
    uint2 p1 = pair + uint2(0u, parity ^ 1u);
    bool in0 = (float(p0.x) < v.size.x) && (float(p0.y) < v.size.y);
    bool in1 = (float(p1.x) < v.size.x) && (float(p1.y) < v.size.y);

    RWTexture2D<float4> tile_flags = ResourceDescriptorHeap[v.tile_flags_slot];
    RWTexture2D<float4> vtable_out = ResourceDescriptorHeap[v.vtable_out_slot];
    RWTexture2D<float4> class_table_out = ResourceDescriptorHeap[v.class_table_out_slot];

    // Single-tile incoming moving-tile flag read (avoids concurrent RW races across workgroups
    // and cross-light vtable atlas bleed from reading neighboring lights' cells).
    uint old_flag = 0u;
    if (WaveIsFirstLane())
    {
        old_flag = asuint(tile_flags[vt_coord].x);
    }
    old_flag = WaveReadLaneFirst(old_flag);
    bool tile_moving = ((old_flag & 2u) != 0u) || l.light_moved || v.global_reset;

    Texture2D<float4> depth_tex = ResourceDescriptorHeap[v.depth_slot];
    float d0 = in0 ? depth_tex.Load(int3(p0, 0)).x : 0.0f;
    float d1 = in1 ? depth_tex.Load(int3(p1, 0)).x : 0.0f;
    bool surf0 = in0 && (d0 != 0.0f);
    bool surf1 = in1 && (d1 != 0.0f);
    float dist0 = surf0 ? (v.reach * (1.0f / (v.top - abs(d0)))) : 0.0f;
    float dist1 = surf1 ? (v.reach * (1.0f / (v.top - abs(d1)))) : 0.0f;

    // The pixels that ask, and later (for the ones whose turn it was) only those that do not face away.
    bool2 can = lamp_can_light(v, l, p0, p1, float2(dist0, dist1), bool2(surf0, surf1));
    bool asks0 = can.x;
    bool asks1 = can.y;

    // Votes are kept as numbers and joined with & and |: DXC -HV 2021 -O3 sinks @dx.op.waveAnyTrue
    // into &&/|| short-circuit arms, miscompiling wave votes over divergent lanes.
    if (!WaveActiveAnyTrue((uint(asks0) | uint(asks1)) != 0u))
    {
        if (WaveIsFirstLane())
        {
            tile_flags[vt_coord] = asfloat(old_flag & 16u).xxxx;
            vtable_out[vt_coord] = asfloat(0u).xxxx;
            class_table_out[vt_coord] = asfloat(0u).xxxx;
        }
        return;
    }

    // What last frame's table had here and in the eight tiles around: nine lanes read one each.
    uint word = LAMP_NONE;
    if (lane < 9u)
    {
        word = lamp_before(v, l, int2(tile) + int2(int(lane % 3u) - 1, int(lane / 3u) - 1));
    }
    uint before = WaveReadLaneAt(word, 4u);
    bool was_edge = (before >= 256u) && (before != LAMP_NONE);
    bool differs = WaveActiveAnyTrue((uint(word != before) & uint(word != LAMP_NONE)) != 0u);
    bool even = (uint(before < 256u) & uint(!differs) & uint(!tile_moving)) != 0u;

    float vis0 = (in0 && !surf0) ? 1.0f : 0.0f;
    float vis1 = (in1 && !surf1) ? 1.0f : 0.0f;
    uint marks = 0u;
    uint any_lit = 0u;
    uint any_dark = 0u;
    uint moved = 0u;
    uint first_rays = (LAMP_TILES <= 2u) ? 2u : 1u;

    // Unified 2-turn loop: one RayQuery and one shadow_rays_body site in the compiled DXIL.
    [loop] for (uint turn = 0u; turn < 2u; turn++)
    {
        bool mine = (turn == 0u) ? asks0 : asks1;
        uint2 px = (turn == 0u) ? p0 : p1;
        float dist = (turn == 0u) ? dist0 : dist1;

        LampPixel s = (LampPixel)0;
        uint own = 0u;
        if (mine)
        {
            mine = !lamp_surface(v, l, px, dist, s, own);
        }
        marks |= WaveActiveBitOr(own);

        if (WaveActiveAnyTrue(mine))
        {
            uint most = lamp_most(marks, tile_moving || (moved != 0u));
            uint wanted = even
                ? (((marks & LAMP_MOVES) != 0u) ? 2u : 1u)
                : ((tile_moving || ((marks & LAMP_INDOORS) != 0u)) ? 4u : 2u);
            first_rays = was_edge ? most : min(max(first_rays, wanted), most);
            uint ray_count = ((any_lit & any_dark) != 0u) ? most : first_rays;

            float3 base_u = mine ? lamp_noise(v, l, px) : float3(0.5f, 0.5f, 0.5f);
            float sum = 0.0f;
            bool hit_m = false;

            [loop] for (uint r_idx = 0u; r_idx < ray_count; r_idx++)
            {
                bool reached = false;
                if (mine)
                {
                    LampRayHit rh = lamp_trace_ray(v, l, s, base_u, r_idx);
                    reached = rh.lit;
                    hit_m = hit_m || rh.hit_moved;
                }
                sum += reached ? 1.0f : 0.0f;

                if (r_idx == (first_rays - 1u))
                {
                    any_lit |= uint(WaveActiveAnyTrue((uint(mine) & uint(sum > 0.0f)) != 0u));
                    any_dark |= uint(WaveActiveAnyTrue((uint(mine) & uint(sum < float(first_rays))) != 0u));
                    moved |= uint(WaveActiveAnyTrue(hit_m));
                    if ((any_lit & any_dark) != 0u)
                    {
                        ray_count = max(ray_count, lamp_most(marks, tile_moving || (moved != 0u)));
                    }
                }
            }
            moved |= uint(WaveActiveAnyTrue(hit_m));

            if (mine)
            {
                float vis = sum * (1.0f / float(ray_count));
                vis0 = (turn == 0u) ? vis : vis0;
                vis1 = (turn == 0u) ? vis1 : vis;
            }
        }

        if (turn == 0u)
        {
            asks0 = mine;
            // Whether the lane's first pixel can speak for its second one: only if it got rays and is about as far away
            // (a direct p0-vs-p1 depth check avoids cross-silhouette bleed from 4-peer scan).
            bool similar = asks0 && asks1 && (0.1f > abs(dist0 / max(dist1, 1e-6f) - 1.0f));
            uint apart = uint(WaveActiveAnyTrue((uint(asks1) & uint(!similar)) != 0u));
            if (((any_lit & any_dark) | apart | uint(!even) | (marks & LAMP_MOVES)) == 0u)
            {
                asks1 = false;
                break;
            }
        }
        else
        {
            asks1 = mine;
        }
    }

    if (WaveIsFirstLane())
    {
        tile_flags[vt_coord] = asfloat(((moved != 0u) ? 2u : 0u) | (old_flag & 16u)).xxxx;
    }

    if ((any_lit & any_dark) == 0u)
    {
        // One word for all. It is 0, too, where every pixel turned out to face away.
        if (WaveIsFirstLane())
        {
            vtable_out[vt_coord] = asfloat((any_lit != 0u) ? 255u : 0u).xxxx;
            class_table_out[vt_coord] = asfloat(0u).xxxx;
        }
        return;
    }

    // Paged tile: allocate one 8x8 page and write full 8-bit linear visibility directly to atlas_final,
    // plus mirrored 6-bit history + class=0 to atlas_history (T1 + 576) and page_id to class_table_out (T1 + 544)
    // so toggling RR off does not read stale non-RR history.
    RWByteAddressBuffer counter = ResourceDescriptorHeap[v.page_counter_slot];
    uint page_id = 0u;
    if (WaveIsFirstLane())
    {
        counter.InterlockedAdd(lamp_at(v.page_counter_shift, 0u), 1u, page_id);
    }
    page_id = WaveReadLaneFirst(page_id);

    if (page_id < v.max_pages)
    {
        if (WaveIsFirstLane())
        {
            uint prev_max;
            counter.InterlockedMax(lamp_at(v.page_counter_shift, 4u), page_id, prev_max);
            uint page_word = 256u + page_id;
            vtable_out[vt_coord] = asfloat(page_word).xxxx;
            class_table_out[vt_coord] = asfloat(page_word).xxxx;
        }
        uint page_row = page_id / v.atlas_cols;
        uint page_col = page_id - page_row * v.atlas_cols;
        uint2 page_xy = uint2(page_col << 3u, page_row << 3u);
        uint2 loc0 = p0 - tile_origin;
        uint2 loc1 = p1 - tile_origin;
        float cv0 = clamp(vis0, 0.0f, 1.0f);
        float cv1 = clamp(vis1, 0.0f, 1.0f);
        uint b0 = uint(mad(cv0, 255.0f, 0.5f));
        uint b1 = uint(mad(cv1, 255.0f, 0.5f));
        uint h0 = uint(mad(cv0, 63.0f, 0.5f)) << 2u;
        uint h1 = uint(mad(cv1, 63.0f, 0.5f)) << 2u;
        RWTexture2D<float4> atlas = ResourceDescriptorHeap[v.atlas_final_slot];
        RWTexture2D<float4> atlas_hist = ResourceDescriptorHeap[v.atlas_history_slot];
        atlas[page_xy + loc0] = asfloat(b0).xxxx;
        atlas[page_xy + loc1] = asfloat(b1).xxxx;
        atlas_hist[page_xy + loc0] = asfloat(h0).xxxx;
        atlas_hist[page_xy + loc1] = asfloat(h1).xxxx;
    }
    else
    {
        // No page is left: the mean of the pixels that count.
        float sum_vis = WaveActiveSum((asks0 ? vis0 : 0.0f) + (asks1 ? vis1 : 0.0f));
        float count = WaveActiveSum((asks0 ? 1.0f : 0.0f) + (asks1 ? 1.0f : 0.0f));
        if (WaveIsFirstLane())
        {
            vtable_out[vt_coord] = asfloat(lamp_constant(false, 0u, sum_vis / max(count, 1.0f), 0u, 64u)).xxxx;
            class_table_out[vt_coord] = asfloat(0u).xxxx;
        }
    }
}

[WaveSize(32)]
[numthreads(32, 1, 1)]
void main(uint3 gid : SV_GroupID)
{
    uint T0 = ud[1].x;
    uint T1 = ud[1].y;
    uint group_base = ud[1].w;

    // Outer packed-mode guard: exit immediately if bit 0 of lamp CBV row 8 .z is set.
    LampBlock lamp_cbv = lamp_block_u(T0, 5696u);
    uint cbv_flags = WaveReadLaneFirst(asuint(lamp_block4(lamp_cbv, 8u).z));
    if ((cbv_flags & 1u) == 1u)
    {
        return;
    }

    uint lane = WaveGetLaneIndex();
    LampView v = lamp_load_view(T0, T1, lamp_cbv);

    // Decode work item once per workgroup.
    uint work_raw = lamp_slot_u(T1, LAMP_WORK_OFF);
    uint work_slot = min(work_raw, 999999u);
    uint work_shift = lamp_shift_u(work_raw);
    RWByteAddressBuffer work_buf = ResourceDescriptorHeap[work_slot];
    uint item = WaveReadLaneFirst(work_buf.Load<uint>(lamp_at(work_shift, (gid.x + group_base) * 4u)));

    uint light_idx = (item >> 22u) & 511u;
    uint2 base_tile = uint2(item & 2047u, (item >> 11u) & 2047u);

    LampLight light = lamp_load_light(v, T0, T1, light_idx);

    // Fast short-circuit: non-shadow-casting lights, and those that path traced light shines for itself, write 255u with zero surface loads or rays.
    uint traced = light.casts ? (1u << LAMP_TILES) - 1u : 0u;
    uint name = light.casts ? WaveReadLaneFirst(taken_lamp(light_idx, v.world_frame_id)) : NOT_TAKEN;
    if (name != NOT_TAKEN)
    {
        traced = 0u;
        [unroll] for (uint k = 0u; k < LAMP_TILES; k++)
        {
            traced |= WaveReadLaneFirst(uint(shows_its_bulb(name, base_tile + uint2(k & 1u, k >> 1u)))) << k;
        }
    }
    if (traced != (1u << LAMP_TILES) - 1u)
    {
        if (WaveIsFirstLane())
        {
            RWTexture2D<float4> tile_flags = ResourceDescriptorHeap[v.tile_flags_slot];
            RWTexture2D<float4> vtable_out = ResourceDescriptorHeap[v.vtable_out_slot];
            RWTexture2D<float4> class_table_out = ResourceDescriptorHeap[v.class_table_out_slot];
            [unroll] for (uint t = 0u; t < LAMP_TILES; t++)
            {
                if (((traced >> t) & 1u) != 0u)
                {
                    continue;
                }
                uint2 tile = base_tile + uint2(t & 1u, t >> 1u);
                uint2 vt_coord = uint2(light.vtable_base + int2(tile));
                tile_flags[vt_coord] = asfloat(0u).xxxx;
                vtable_out[vt_coord] = asfloat(255u).xxxx;
                class_table_out[vt_coord] = asfloat(0u).xxxx;
            }
        }
        if (traced == 0u)
        {
            return;
        }
    }

    [loop] for (uint t = 0u; t < LAMP_TILES; t++)
    {
        if (((traced >> t) & 1u) == 0u)
        {
            continue;
        }
        uint2 tile = base_tile + uint2(t & 1u, t >> 1u);
        lamp_tile(v, light, tile, lane);
    }
}

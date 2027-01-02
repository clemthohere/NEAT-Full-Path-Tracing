cbuffer Constants : register(b0)
{
    uint width;
    uint height;
    // bit 0: hit distance snapshot bound; bit 1: depth inverted (1 near); bit 2: depth bound;
    // bits 3..4: hit filter mode (0 = bilateral3, 1 = nearest, 2 = legacy);
    // bit 5: specular motion vectors; bit 6: the snapshot holds the mirror image's view depth;
    // bit 7: mirrored_in is bound; bit 8: what rough walls mirror is calmed (calm_mirrored), bit 9: what rough ground does;
    // bit 10: films_in is bound; bit 11: calm_mirrored takes all its looks, whatever the first ones say;
    // bit 12: so do with_near_light and along_a_rim
    uint flags;
    float near_plane;
    float far_plane;
    uint hit_width;
    uint hit_height;
    uint paths_say;             // with PATHS: 255ths of the relief from bit 8 on, of the quickness from bit 16 on
    float3 camera_right;
    float projection_x;
    float3 camera_up;
    float projection_y;
    float3 camera_forward;
    float dot_share;            // of what clusters of bright pixels on a wall may give to those around, how much they do
    // The last frame's camera axes in the world, w: this frame's eye along each
    // (a point x from this frame's eye is at dot(axis, x) + w in the last frame's view).
    float4 previous_right;
    float4 previous_up;
    float4 previous_forward;
    float2 previous_projection; // the last frame's view-to-clip [0][0] and [1][1]
    float2 mv_scale;            // a motion vector's value to render pixels (MV.Scale)
    uint layers;                // the LAYER_ bits (rrhit.rs)
    float water_bias;           // the water's roughness bias of the frame
    float dot_times;            // a single bright pixel (without_dot, without_specks): so many times what is around it, 0 as it is,
    float dot_near;             // and up to so many metres away
    float2 haze_slices;         // where in haze_in a distance lies (let_through),
    float haze_reach;           // up to so many metres away; 0: it is not bound
    float near_mirrors;         // up to so many metres away what smooth things mirror gets its light from the picture (with_near_light), 0: not
    float quickness;            // without PATHS: how quickly the denoiser is to follow the picture, -1 to 1 (quick_out)
    float haze_least;           // so much of a surface the guides tell of at the least, however thick the haze is (told_through)
    uint glow_stays;            // without PATHS: for how many pictures what glows is remembered (kept_beside), with bit 8 what is remembered is of another view
};
#define LAYER_WATER 1u      // water_in, water_depth_in and water_hit_in are bound
#define LAYER_WATER_RAYS 2u // with LAYER_WATER: water_rays_in too
#define LAYER_GLASS 4u      // glass_in and glass_hit_in are bound
#define LAYER_GLASS_RAYS 8u // with LAYER_GLASS: glass_rays_in too
#define LAYER_NO_GUIDES 32u // every pixel is told of as if no surface were there (a scene's `set rr_inputs`)
#define LAYER_NO_ALBEDO 64u // of the surfaces one of these is not told: the same is said of every pixel
#define LAYER_NO_SPECULAR 128u
#define LAYER_NO_NORMALS 256u
#define LAYER_NO_ROUGHNESS 512u
#define LAYER_NO_BESIDE 1024u // around what glows (kept_beside) nothing is told of the surfaces
#define LAYER_NO_MEAN 2048u // the light of what glows is given as each picture has it (steady_light)
#define LAYER_ASIDE 16u     // the guides of what is behind the layers, whose place is only marked: 0 water, 0.5 glass in albedo_out.a (never set by rrdecode.rs, as in theirs)

static const float FAR = 65504.0;

Texture2D<float4> albedo_in : register(t0);
Texture2D<float4> normals_in : register(t1);
Texture2D<float4> specular_in : register(t2);
// The reflections' hit distance (rrhit.rs): active guide size (half at GI-High, full at GI-Ultra), signed metres in red
// (with bit 6 of flags the mirror image's view depth, signed).
Texture2D<float4> hit_in : register(t3);
Texture2D<float> depth_in : register(t4);
// The title's motion vectors at the render size (specular motion vectors).
Texture2D<float4> vectors_in : register(t5);
// The water (rrhit.rs): its surface (normal in rgb, roughness bits in alpha), depth, rays' distances and words.
Texture2D<float4> water_in : register(t6);
Texture2D<float> water_depth_in : register(t7);
Texture2D<float2> water_hit_in : register(t8);
Texture2D<uint> water_rays_in : register(t9);
// The glass: its layer (normal bits, roughness, depth), rays' distances and words.
Texture2D<uint2> glass_in : register(t10);
Texture2D<float2> glass_hit_in : register(t11);
Texture2D<uint> glass_rays_in : register(t12);
// The picture, as the upscaler is given it.
Texture2D<float4> color_in : register(t13);
// How much the title's haze lets through (clear_air.rs), as wide and high as the picture and by distance.
Texture3D<float4> haze_in : register(t14);
// What the rays of the reflections brought, one for each pixel, as the title lights the surfaces with it.
Texture2D<float4> mirrored_in : register(t15);
// What the title sends those rays by: the normal of what mirrors at each pixel and in alpha how rough it is (mirrors_at).
Texture2D<float4> films_in : register(t16);
// The sixth of the title's pictures of the surfaces. Of a glowing one it is the light's colour and in alpha how strong it is; of other kinds it is something
// else, as the sheen of cloth or a second normal (beside_a_glow).
Texture2D<float4> glow_in : register(t17);
RWTexture2D<float4> albedo_out : register(u0);
RWTexture2D<float4> normal_roughness_out : register(u1);
RWTexture2D<float4> specular_out : register(u2);
RWTexture2D<float> hit_distance_out : register(u3);
RWTexture2D<float2> specular_mv_out : register(u4);
RWTexture2D<float4> color_out : register(u5);
RWTexture2D<float> quick_out : register(u6);
// What the reflections' rays brought to blocks of pixels (larp_rr_blocks), for calm_mirrored.
RWTexture2D<float4> blocks_light : register(u8);
RWTexture2D<uint2> blocks_place : register(u9);
// What stays of the last picture around what glows (kept_beside): Beside's held and share, for how many more pictures, and how steady its light is.
#ifdef PATHS
// What goes back into the finished picture (sparks.hlsl): by how much more or less than ground without grain each stone mirrors, and that ground's part of the picture.
RWTexture2D<uint2> sparks_out : register(u10);
#else
RWTexture2D<float4> glow_kept : register(u10);
#endif

#ifdef PATHS
// The path traced light (render/paths.rs): what it knows of each pixel's surface and of what that
// mirrors goes to the guides. From noasden's VIPT (rr/convert.rs), GPL-3.0-or-later. Where things
// lie in its buffer the lines in front of this file say (render/rrdecode.rs).
RWByteAddressBuffer paths : register(u7);
#define RAISE paths
#define RAISE_FACE FACE_AT
#include "paths/raise.hlsli"

uint index_of(uint2 pixel)
{
    return pixel.y * width + pixel.x;
}

// Whether the glass of this frame mirrors what rays of ours found (paths/glass.hlsl): the engine's pass
// that rrhit.rs knows glass by does not run then. The glass may come before the frame is counted.
static bool own_panes = false;
bool find_panes()
{
    return paths.Load(0) - paths.Load(PANES_AT + 184u) <= 1u && all(paths.Load2(PANES_AT + 16u) == uint2(width, height));
}

// The pane there, as glass_in has it.
uint2 pane_at(uint2 pixel)
{
    return paths.Load2(PANES_AT + 256u + PANE_PIXELS * 4u + index_of(pixel) * 8u);
}

// How far its ray went; FAR if it left the scene, 0 for none.
float pane_distance(uint2 pixel)
{
    uint2 found = paths.Load2(PANES_AT + 256u + PANE_PIXELS * 12u + index_of(pixel) * 8u);
    float away = asfloat(found.y);
    return found.x == 0xffffffffu ? 0.0 : away > 5000.0 ? FAR : max(away, 1e-3);
}
#endif

// Depth as rz: 1 at the near plane, 0 at the far one.
float rz_of(float d)
{
    return (flags & 2u) != 0u ? d : 1.0 - d;
}

// The distance along the view of rz; 0 at the far plane (the sky) and for no number.
float view_distance(float rz)
{
    bool ok = rz > 1e-6 && isfinite(rz);
    // Finite for an infinite far plane too (near/far = 0); planes come ordered from Rust.
    return ok ? near_plane / (rz + (1.0 - rz) * (near_plane / far_plane)) : 0.0;
}

float linear_depth(float d)
{
    return view_distance(rz_of(d));
}

// From the eye through the point `at` (pixels) of the screen: one along the view.
float3 ray_at(float2 at)
{
    float2 ndc = (at / float2(width, height) * 2.0 - 1.0) * float2(1.0, -1.0);
    return ndc.x / projection_x * camera_right + ndc.y / projection_y * camera_up + camera_forward;
}

// The title's 24-bit octahedral normal: green, blue, alpha bytes; 12 bits
// of u, then 12 of v, low byte first.
float3 oct24(float4 t)
{
    uint3 b = (uint3)round(saturate(t.yzw) * 255.0);
    uint u = b.x | ((b.y & 15u) << 8);
    uint v = (b.y >> 4) | (b.z << 4);
    float2 e = float2(u, v) * (2.0 / 4095.0) - 1.0;
    float3 n = float3(e, 1.0 - abs(e.x) - abs(e.y));
    float f = saturate(-n.z);
    n.x += n.x >= 0.0 ? -f : f;
    n.y += n.y >= 0.0 ? -f : f;
    return normalize(n);
}

// The same 24 bits as one word (the glass's), safe for a zero vector.
float3 oct_bits(uint p)
{
    float2 e = float2(p & 0xfffu, (p >> 12) & 0xfffu) * (2.0 / 4095.0) - 1.0;
    float3 n = float3(e, 1.0 - abs(e.x) - abs(e.y));
    float t = saturate(-n.z);
    n.x += n.x >= 0.0 ? -t : t;
    n.y += n.y >= 0.0 ? -t : t;
    float l = dot(n, n);
    return l > 1e-8 ? n * rsqrt(l) : float3(0.0, 0.0, 1.0);
}

// What mirrors at a pixel: its normal, and in w how rough it is. Wet ground has a film of water on it and a car its varnish, many times as smooth as what is
// below them, which is all that the G-buffer's normals and smoothness tell of. The title writes down which of them it sends a pixel's ray by.
#define FILMS 1024u
float4 mirrors_at(int2 q)
{
    [branch] if ((flags & FILMS) != 0u)
    {
        float4 film = films_in.Load(int3(q, 0));
        return float4(oct24(film.wxyz), film.a);
    }
    float4 t = normals_in.Load(int3(q, 0));
    return float4(oct24(t), 1.0 - t.x);
}

float valid_sample(float value, float fallback)
{
    return isfinite(value) && value >= 0.0 ? value : fallback;
}

// Environment BRDF fit used by RR guide conversion. The input is
// the material's F0; NGX needs the view-dependent specular albedo.
float3 environment_brdf(float3 f0, float alpha, float n_dot_v)
{
    float nov = saturate(abs(n_dot_v));
    float3 x = float3(1.0, nov, nov * nov * nov);
    float3 y = float3(1.0, alpha, alpha * alpha * alpha);
    float2x2 bias_num = float2x2(0.99044, -1.28514, 1.29678, -0.755907);
    float3x3 bias_den = float3x3(1.0, 2.92338, 59.4188, 20.3225, -27.0302, 222.592, 121.563, 626.13, 316.627);
    float2x2 scale_num = float2x2(0.0365463, 3.32707, 9.0632, -9.04756);
    float3x3 scale_den = float3x3(1.0, 3.59685, -1.36772, 9.04401, -16.3174, 9.22949, 5.56589, 19.7886, -20.2123);
    float bias = dot(mul(bias_num, x.xy), y.xy) / dot(mul(bias_den, x), y);
    float scale = dot(mul(scale_num, x.xy), y.xy) / dot(mul(scale_den, float3(1.0, nov * nov, x.z)), y);
    bias *= saturate(f0.g * 50.0);
    return f0 * max(0.0, scale) + max(0.0, bias);
}

// How much of what such a film mirrors is in the picture, by how rough it is itself and what is below it, as the title does it (measured in a picture
// of a wet street and right to some hundredths there). The wetter ground is, the more of its roughness it loses, by the square. `kind`: the G-buffer's word
// for what the surface is made of; 1 and 13 to 17 have varnish.
#define FILM_LEAST 0.01 // (Less smooth than that it is the surface itself.)
float3 film_mirrors(float film, float below, float kind, float n_dot_v)
{
    uint made_of = uint(kind * 255.0 + 0.5) & 31u;
    if (made_of == 1u || (made_of >= 13u && made_of <= 17u))
        return environment_brdf((float3)0.04, film * film, n_dot_v);
    float seen = saturate((film + 0.1) / 1.1);
    return environment_brdf((float3)0.02, seen * seen, n_dot_v) * sqrt(saturate(1.0 - film / max(below, 1e-3)));
}

// Water or glass in front of a pixel's G-buffer surface (rrhit.rs):
// its depth as rz, its normal, roughness and reflectance (F0).
struct Layer
{
    bool on;
    bool glass;
    float rz;
    float3 normal;
    float roughness;
    float f0;
};

// The water surface's roughness bits: alpha's low six.
uint water_mask(float4 w)
{
    return (uint)(saturate(w.a) * 255.0 + 0.5) & 63u;
}

// The water's normal: 24 bits over red, green and blue, as the G-buffer's.
float3 water_normal(float4 w)
{
    uint3 b = (uint3)(saturate(w.rgb) * 255.0 + 0.5);
    return oct_bits(b.x | (b.y << 8) | (b.z << 16));
}

Layer no_layer(float rz)
{
    Layer l;
    l.on = false;
    l.glass = false;
    l.rz = rz;
    l.normal = float3(0.0, 0.0, 1.0);
    l.roughness = 1.0;
    l.f0 = 0.04;
    return l;
}

// The layer in front of pixel p's G-buffer surface at rz (0: the sky), if
// one is: the water where its surface is drawn and its depth is in front,
// the glass where its layer has a normal and its depth is in front; of the
// two, the nearer (the glass, as near).
Layer layer_at(int2 p, float rz)
{
    Layer l = no_layer(rz);
    int3 p3 = int3(p, 0);
    [branch] if ((layers & LAYER_WATER) != 0u)
    {
        float4 w = water_in.Load(p3);
        float wrz = rz_of(water_depth_in.Load(p3));
        uint mask = water_mask(w);
        if (any(w.rgb) && mask != 0u && wrz > 0.0 && wrz >= rz * 0.999)
        {
            l.on = true;
            l.rz = wrz;
            l.normal = water_normal(w);
            l.roughness = saturate((float)mask / 63.0 + water_bias);
            l.f0 = 0.02;
        }
    }
    bool panes = (layers & LAYER_GLASS) != 0u;
#ifdef PATHS
    panes = panes || own_panes;
#endif
    [branch] if (panes)
    {
        uint2 g = glass_in.Load(p3);
#ifdef PATHS
        if (own_panes)
            g = pane_at((uint2)p);
#endif
        float grz = rz_of(asfloat(g.y));
        if ((g.x & 0xffffffu) != 0u && grz > 0.0 && grz >= rz * 0.999 && (!l.on || grz >= l.rz))
        {
            l.on = true;
            l.glass = true;
            l.rz = grz;
            l.normal = oct_bits(g.x & 0xffffffu);
            l.roughness = (float)((g.x >> 24) & 31u) / 31.0;
            l.f0 = 0.04;
        }
    }
    return l;
}

// A layer's ray at texel t: its distance (below 0: it left the scene), and
// whether it was traced this frame with a distance: by its word where the
// words are bound (the water's: not all ones, bit 29 clear; the glass's: bit
// 31 set, bit 29 clear), else by its distance not being 0.
float layer_ray(int2 t, bool glass, out bool traced)
{
    float d;
    uint word = 0u;
    bool words;
    [branch] if (glass)
    {
        d = glass_hit_in.Load(int3(t, 0)).x;
        words = (layers & LAYER_GLASS_RAYS) != 0u;
        if (words)
            word = glass_rays_in.Load(int3(t, 0));
        traced = !words || (word & 0xa0000000u) == 0x80000000u;
    }
    else
    {
        d = water_hit_in.Load(int3(t, 0)).x;
        words = (layers & LAYER_WATER_RAYS) != 0u;
        if (words)
            word = water_rays_in.Load(int3(t, 0));
        traced = !words || (word != 0xffffffffu && (word & 0x20000000u) == 0u);
    }
    traced = traced && d != 0.0 && (asuint(d) & 0x7f800000u) != 0x7f800000u;
    return d;
}

// The 24 texels around a layer's ray texel, nearest first.
static const int2 AROUND[24] = {
    int2(-1, 0), int2(1, 0), int2(0, -1), int2(0, 1),
    int2(-1, -1), int2(1, -1), int2(-1, 1), int2(1, 1),
    int2(-2, 0), int2(2, 0), int2(0, -2), int2(0, 2),
    int2(-2, -1), int2(-2, 1), int2(2, -1), int2(2, 1),
    int2(-1, -2), int2(1, -2), int2(-1, 2), int2(1, 2),
    int2(-2, -2), int2(2, -2), int2(-2, 2), int2(2, 2)
};

// A layer's rays' distance at pixel p (normal n): its texel's where its ray
// was traced this frame, else the nearest of the 24 texels around whose ray
// was, at a pixel of the layer (glass: facing within 18 degrees of n); FAR
// for a ray that left the scene, 0 for none (Beer's search).
float layer_distance(int2 p, bool glass, float3 n)
{
#ifdef PATHS
    [branch] if (glass && own_panes)
        return pane_distance((uint2)p);
#endif
    uint2 size = uint2(width, height);
    uint2 grid = uint2(0u, 0u);
    [branch] if (glass)
        glass_hit_in.GetDimensions(grid.x, grid.y);
    else
        water_hit_in.GetDimensions(grid.x, grid.y);
    grid = max(grid, uint2(1u, 1u)); // (unbound: a null view reads 0, its distance 0, none)
    int2 centre = (int2)min((uint2)p * grid / size, grid - 1u);
    // A texel's pixels across: 1 at the render size, 2 at half of it.
    int2 step = (int2)max((size + grid / 2u) / grid, uint2(1u, 1u));
    bool own;
    float d = layer_ray(centre, glass, own);
    [branch] if (!own)
    {
        d = 0.0;
        [loop] for (uint i = 0u; i < 24u; ++i)
        {
            int2 t = centre + AROUND[i];
            int2 q = p + AROUND[i] * step;
            if (any(t < 0) || any(t >= (int2)grid) || any(q < 0) || any(q >= (int2)size))
                continue;
            bool traced;
            float o = layer_ray(t, glass, traced);
            [branch] if (traced)
            {
                bool of_layer;
                [branch] if (glass)
                {
                    uint2 g = glass_in.Load(int3(q, 0));
                    of_layer = (g.x & 0xffffffu) != 0u && rz_of(asfloat(g.y)) > 0.0;
                    if (of_layer)
                        of_layer = dot(n, oct_bits(g.x & 0xffffffu)) > 0.95;
                }
                else
                {
                    float4 w = water_in.Load(int3(q, 0));
                    of_layer = any(w.rgb) && water_mask(w) != 0u;
                }
                if (of_layer)
                {
                    d = o;
                    break;
                }
            }
        }
    }
    return d < 0.0 ? FAR : d;
}

// GI Ultra's snapshot holds the view depth at dq with the ray's way added to it, in metres as it is: not
// drawn out by the slant of the view ray, as Fidelity's mirror_distance had it (in a picture's corner that
// made it 1.6 times as far; against the ways the trace itself writes down it is right to 1 % without).
// FAR for a ray that left the scene, 0 where the depth there is none.
float mirror_distance(float d, float zq)
{
    if (d >= FAR)
        return FAR;
    if (zq <= 0.0)
        return 0.0;
    return d - zq;
}

// Where a point (from this frame's eye, world axes) was on the last frame's
// screen had it kept its place, in pixels; false behind that frame's eye.
bool previous_pixel(float3 x, out float2 at)
{
    float z = dot(previous_forward.xyz, x) + previous_forward.w;
    bool ahead = z > 1e-4;
    float2 ndc = float2(dot(previous_right.xyz, x) + previous_right.w, dot(previous_up.xyz, x) + previous_up.w)
                 * previous_projection / max(z, 1e-4);
    at = ahead ? float2(0.5 + 0.5 * ndc.x, 0.5 - 0.5 * ndc.y) * float2(width, height) : float2(0.0, 0.0);
    return ahead;
}

// The specular motion vector at pixel p, in the units of the title's motion
// vectors: its own vector there plus how far the reflection's mirror image
// (on the view ray `ray`, one along the view, `hit` metres beyond the surface
// at view distance z, taken toward the surface as far as it is rough:
// Frostbite's specular dominant direction factor) moved on the last frame's
// screen from the surface itself. A flat mirror; the title's vector where
// that is not known (no surface, behind the last eye). (The motion of the
// reflected thing by itself, through the trace's hit words, is not here:
// theirs leaves those words unbound too.)
float2 specular_motion(int2 p, float z, float3 ray, float3 n, bool layer, float roughness, float hit)
{
    float2 mv = vectors_in.Load(int3(p, 0)).xy;
    float alpha = roughness * roughness;
    float smooth = saturate(1.0 - alpha);
    float follow = smooth * (sqrt(smooth) + alpha);
    float2 r = mv;
    [branch] if (z > 0.0 && follow > 0.0 && hit > 0.0)
    {
        float3 surface = z * ray;
        float3 dir = normalize(ray);
        float3 image = surface + follow * dir * min(hit, FAR);
        float2 from;
        float2 to;
        bool known = previous_pixel(surface, from);
        known = previous_pixel(image, to) && known;
        float2 moved = mv + (to - from) / mv_scale;
        if (known && all(isfinite(moved)))
            r = moved;
    }
    return r;
}

#ifdef PATHS
// Whether the light of this picture was made there.
bool traced()
{
    return paths.Load(16) == width && paths.Load(20) == height;
}

// What this picture shows, for the mirrors of the next one (paths/path.hlsl, "shownThen").
uint pack9(float3 rgb)
{
    float3 c = min(max(rgb, 0.0), 65000.0);
    float m = max(1.52587891e-05, max(c.x, max(c.y, c.z)));
    uint e = (asuint(m) + 125845504u) & 2139095040u;
    float b = asfloat(e);
    return ((e << 4) + 268435456u) | (asuint(b + c.z) << 18) | ((asuint(b + c.y) & 511u) << 9) | (asuint(b + c.x) & 511u);
}

float3 unpack9(uint v)
{
    return float3(v & 511u, (v >> 9) & 511u, (v >> 18) & 511u) * exp2(float(v >> 27) - 24.0);
}

void remember(uint2 pixel, float3 light)
{
    if (all(pixel == 0u))
    {
        uint tick = paths.Load(0), camera = CAMERAS_AT + (tick & 1u) * 96u;
        [unroll] for (uint i = 0u; i < 4u; ++i)
            paths.Store4(SHOWN_AT + i * 16u, paths.Load4(camera + i * 16u));
        paths.Store3(SHOWN_AT + 80u, uint3(width, height, tick));
    }
    uint index = index_of(pixel);
    paths.Store2(SHOWN_AT + 96u + index * 8u, uint2(pack9(light), paths.Load(FACE_AT + index * 16u) & ~1u));
}

// It shows something matte there, which looks the same from everywhere: ways of light that end at it bring what it shows (paths/stages.hlsl, "shownHere"). Not what
// has a varnish or water on it, not what is seen at a slant. (The last bit of how far away it is says so.)
void remember_matte(uint2 pixel, float nov, float rough, float3 specular)
{
    uint at = FACE_AT + index_of(pixel) * 16u, front = paths.Load(at);
    if (front != 0u && (paths.Load(at + 12u) >> 31) == 0u && nov > 0.2 && rough > 0.5 && max(specular.r, max(specular.g, specular.b)) < 0.1)
        paths.Store(SHOWN_AT + 100u + index_of(pixel) * 8u, front | 1u);
}

// How far away the mirrored rays of this very pixel ended; FAR for those that left the scene.
float path_distance(uint2 pixel)
{
    float away = f16tof32(paths.Load(GLOW_AT + index_of(pixel) * 8u + 4u) >> 16);
    return away > 5000.0 ? FAR : max(away, 1e-3);
}

// As much of the relief as is asked for.
float relief(uint2 pixel)
{
    float part = float((paths_say >> 8) & 255u) / 255.0;
    return part > 0.0 ? pow(raised(int2(pixel), int2(width, height)), part) : 1.0;
}

// How much of the light all around cloth gives back as sheen (a fit of Charlie's
// lobe: the finer its fibres, the more it is along the edges).
float sheen_of(float nov, float rough)
{
    float r = max(rough, 0.07), q = r * r;
    float a = r < 0.25 ? -339.2 * q + 161.4 * r - 25.9 : -8.48 * q + 14.3 * r - 9.95;
    float b = r < 0.25 ? 44.0 * q - 23.7 * r + 3.26 : 1.97 * q - 3.27 * r + 0.72;
    return saturate((exp(a * saturate(nov) + b) + (r < 0.25 ? 0.0 : 0.1 * (r - 0.25))) / 3.14159265);
}

// The surface as those rays took it.
void as_traced(uint2 pixel, float3 ray, inout float3 alb, inout float3 specular, inout float3 normal, inout float rough)
{
    float nov = dot(normal, -ray);
    uint2 over = paths.Load2(FACE_AT + index_of(pixel) * 16u + 8u);
    uint stuff = paths.Load(STUFF_AT + index_of(pixel) * 4u);
    bool velvet = (stuff & 0x400000u) != 0u && ((stuff >> 23) & 7u) == (paths.Load(0) & 7u);
    bool hair = (stuff & 0xfc7f0000u) == 0x4000000u && ((stuff >> 23) & 7u) == (paths.Load(0) & 7u);
    bool person = (paths.Load(RAISE_SUN + index_of(pixel) * 4u) & 0xc0000000u) == 0xc0000000u;
    float raise = (hair || person) ? 1.0 : relief(pixel);
    [branch] if ((over.y >> 31) != 0u)
    {
        float second = float((over.y >> 24) & 127u) / 127.0;
        // Water on it, and what else mirrors there ("filmAt" of paths/path.hlsl; not of people's hair).
        uint film = 0u;
        if ((over.x & 128u) != 0u && (paths.Load(PATH_LOOKS) & 32u) != 0u && !hair)
        {
            film = paths.Load(LAYER_AT + index_of(pixel) * 4u);
            film = (film >> 30) != 0u ? film : 1u;
        }
        [branch] if ((film >> 30) == 1u || (film >> 30) == 2u)
        {
            // On vehicles the water is beside the thing itself. Whichever mirrors more is the one that is seen, and how far away what it mirrors is they say.
            float3 wet = oct_bits(film);
            float dry = float((film >> 24) & 63u) / 63.0;
            float wet_w = sqrt(saturate(1.0 - dry));
            float left = dry * float(over.x & 127u) / 127.0;
            float seen = left <= 0.02 ? left : saturate((left + 0.1) / 1.1);
            float3 sheen = environment_brdf((float3)0.02, seen * seen, dot(wet, -ray)) * wet_w;
            specular = specular * (1.0 - sheen) + sheen;
            if ((film >> 30) == 2u && left < rough && wet_w > 0.5)
            {
                normal = wet;
                rough = seen;
            }
        }
        else if (velvet && film == 0u)
        {
            // Velvet has no varnish: taken for one, its fibres were smoothed away.
            float3 tint = ((stuff >> 16) & 63u) == 32u ? float3(stuff & 31u, (stuff >> 5) & 63u, (stuff >> 11) & 31u) / float3(31.0, 63.0, 31.0) : (float3)0.1;
            float3 sheen = tint * sheen_of(nov, second);
            specular = specular * (1.0 - max(sheen.r, max(sheen.g, sheen.b))) + sheen * raise;
            rough = max(rough, second);
        }
        else if (film == 1u)
        {
            // Wet clothing, skin and asphalt: weight the water film by actual wetness (matching film_mirrors).
            float3 coat = oct_bits(over.x >> 8);
            float wet_w = second <= 0.02 ? 1.0 : sqrt(saturate(1.0 - second / max(rough, 1e-3)));
            float seen = second <= 0.02 ? second : saturate((second + 0.1) / 1.1);
            float3 sheen = environment_brdf((float3)0.02, seen * seen, dot(coat, -ray)) * wet_w;
            specular = specular * (1.0 - sheen) + sheen;
            if (second < rough && wet_w > 0.5)
            {
                normal = coat;
                rough = seen;
            }
            else if (second < rough)
            {
                rough = lerp(rough, seen, wet_w);
            }
        }
        else
        {
            // Car paint and varnish: what mirrors is the varnish or the water on them, smoother than
            // the surface the normals' picture is of.
            float3 coat = oct_bits(over.x >> 8);
            float3 sheen = environment_brdf((float3)(film != 0u ? 0.02 : 0.04), second * second, dot(coat, -ray));
            specular = specular * (1.0 - sheen) + sheen;
            if (second < rough)
            {
                normal = coat;
                rough = second;
            }
        }
    }
    // As rough as the rays' own mirrors are there (paths/path.hlsl, mirrorSpread).
    rough *= sqrt(lerp(rough, 1.0, smoothstep(0.12, 0.3, rough)));
    // What is known of the relief is none of the noise.
    alb *= raise;
}

// The sun's shadows in the water, which the title has none of (paths/glass.hlsl, "drowned"): they
// take from the light that comes out of it, not from what it mirrors.
float3 drowned(uint2 pixel, float3 light)
{
    if (any(paths.Load2(SEA_AT + 16u) != uint2(width, height)) || paths.Load(SEA_AT + 184u) != paths.Load(0))
        return light;
    uint side = paths.Load(SEA_AT) & 1u, index = index_of(pixel);
    uint2 mine = paths.Load2(SEA_AT + 256u + (side * SEA_PIXELS + index) * 8u);
    // Something solid may stand before it.
    float front = asfloat(paths.Load(FACE_AT + index * 16u));
    if ((mine.y >> 26) == 0u || (front > 0.0 && f16tof32(mine.y) > front * 1.002 + 0.02))
        return light;
    float sum = 0.0, many = 0.0, root = 0.0, rays = 0.0;
    [loop] for (int y = -2; y <= 2; ++y)
    {
        [loop] for (int x = -2; x <= 2; ++x)
        {
            int2 q = int2(pixel) + int2(x, y);
            if (any(q < 0) || q.x >= int(width) || q.y >= int(height))
                continue;
            // (paths/pane.hlsl, "waterPut", put them there; the mirror's share is never 0)
            uint raw = paths.Load(SEA_AT + 256u + ((side ^ 1u) * SEA_PIXELS + uint(q.y) * width + uint(q.x)) * 8u);
            if ((raw >> 25) == 0u)
                continue;
            float w = 1.0 / (1.0 + 0.3 * float(x * x + y * y));
            root += w * float(raw >> 25) / 127.0;
            rays += w;
            if ((raw & 0x1000000u) == 0u)
                continue;
            sum += w * float((raw >> 16) & 255u) / 255.0;
            many += w;
        }
    }
    float left = many > 0.0 ? sum / many : 1.0;
    if (left > 0.995)
        return light;
    float share = root / rays;
    float3 mirrored = min(float3(mine.x & 511u, (mine.x >> 9) & 511u, (mine.x >> 18) & 511u) * (exp2(float(mine.x >> 27) - 24.0) * share * share), light);
    return mirrored + (light - mirrored) * left;
}
#endif

// A dot: one ray for each pixel makes what it mirrors, and on wet ground now and then one meets the
// lit hand of a pedestrian light or a tail light. Ray Reconstruction shows such a pixel as it is. So
// a pixel of the ground is no brighter than the second brightest of the eight around it, which leaves
// edges, lines and whole mirror images, or than dot_times the mean of those around it, 24 less the
// brightest of the eight, for there are dots of two.
// Rough ground is calmed (calm_mirrored, `known` of it), which alone made more of them: a pixel gets a part of each bright ray near it, and two rays are enough to
// let it through. So it is held as well, to less, as it has no ray of its own to keep: the mean is without the two brightest of all 24, and dot_calm as high.
// (Path traced light has a bound for each ray: paths/trace.hlsl, CLAMP_MAX.)
float peak_at(int2 q)
{
    float4 c = color_in.Load(int3(clamp(q, int2(0, 0), int2(int(width) - 1, int(height) - 1)), 0));
    return min(max(valid_sample(c.x, 0.0), max(valid_sample(c.y, 0.0), valid_sample(c.z, 0.0))), 65000.0);
}

static const float dot_calm = 0.75;
float3 without_dot(int2 at, float3 light, float known)
{
    float own = max(light.x, max(light.y, light.z)), first = 0.0, second = 0.0, sum = 0.0;
    int x, y;
    [unroll] for (y = -1; y <= 1; ++y)
    {
        [unroll] for (x = -1; x <= 1; ++x)
        {
            if (x == 0 && y == 0)
                continue;
            float v = peak_at(at + int2(x, y));
            second = max(second, min(first, v));
            first = max(first, v);
            sum += v;
        }
    }
    float share = 1.0;
    [branch] if (own > second)
    {
        float2 tops = float2(first, second); // the two brightest of all 24
        [loop] for (y = -2; y <= 2; ++y)
        {
            [loop] for (x = -2; x <= 2; ++x)
            {
                [branch] if (max(abs(x), abs(y)) == 2)
                {
                    float v = peak_at(at + int2(x, y));
                    tops = v > tops.x ? float2(v, tops.x) : float2(tops.x, max(tops.y, v));
                    sum += v;
                }
            }
        }
        float usual = dot_times * (sum - first), calm = dot_calm * dot_times * (sum - tops.x - tops.y);
        share = min(1.0, max(second, lerp(usual, calm, known) / 23.0) / own);
    }
    return light * share;
}

// Specks: the same on every other surface, such as the paint of a dim room's wall, where one ray in
// some hundred meets a bright window, where what the rays brought is not at hand (calm_mirrored). A surface that is not smooth (SPECK_ROUGH) shows no mirror image
// as small as a pixel, so what stands out in the 5 x 5 around is noise, unless its shape is that of a line
// or an edge (shape_of), or half of the pixels do: then it is a real light, and stays.
// Up to three such pixels are held to what the surface has beside them (SPECK_HELD), and what they had more
// is lost: one can be hundreds of times as bright (a lamp, a raindrop in front of the wall), and given to
// those around it, it would draw a square. More of them are a soft sheen that few rays find, or a crease that
// glitters: held to the limit, they give to those around what all but the three brightest speak for, from five on.
// Up close (SPECK_NEAR, in metres) the limit is a third as far above the surface as dot_times: Ray Reconstruction shows
// a speck of twice its surroundings, too. Farther away a pixel can be a thing of its own. Only pixels of the
// same surface count, and with too few of those (SPECK_SAME) it is a rim, a wire or a thing of its own.
// Paint that is brighter than what is around it may be brighter by as much.
#define SPECK_ROUGH 0.1
#define SPECK_SAME 12.0
#define SPECK_HELD 1.25
#define SPECK_NEAR float2(8.0, 16.0)
float3 light_at(int2 q)
{
    float4 c = color_in.Load(int3(clamp(q, int2(0, 0), int2(int(width) - 1, int(height) - 1)), 0));
    return min(float3(valid_sample(c.x, 0.0), valid_sample(c.y, 0.0), valid_sample(c.z, 0.0)), 65000.0);
}

// How much of the light on it a pixel's surface gives back, roughly.
float gives_back(int2 q)
{
    float3 a = albedo_in.Load(int3(q, 0)).rgb, s = specular_in.Load(int3(q, 0)).rgb;
    a = saturate(a + s * s);
    return max(a.r, max(a.g, a.b)) + 0.02;
}

// Whether the pixel q is of the surface at `place` (from the eye). Its relief may turn it by up to 60 degrees:
// the creases of cloth and the dirt on it glitter most.
bool same_surface(int2 q, float3 place, float z, float3 normal, float rough)
{
    bool there = all(q >= 0) && q.x < int(width) && q.y < int(height);
    float zq = linear_depth(depth_in.Load(int3(q, 0)));
    float4 t = normals_in.Load(int3(q, 0));
    float off = dot(normal, zq * ray_at(float2(q) + 0.5) - place), rq = 1.0 - t.x;
    return there && zq > 0.0 && abs(off) < 0.005 + 0.01 * z && rq > SPECK_ROUGH && abs(rq - rough) < 0.5 && dot(oct24(t), normal) > 0.5;
}

// 1 where the pixels set in `on` (5 x 5, a bit each, row by row) are lines or areas, 0 where they lie about. In a line, and in two that
// cross, nearly each has its next in one of the four directions or in two of them, and it goes through all 5 rows or columns: specks that
// happen to lie side by side don't. An area has neighbours beside and below. In y the same for less: most only touch.
float2 shape_of(uint on, float many)
{
    float4 pairs = float4(countbits(on & (on >> 1) & 0x0f7bdefu), countbits(on & (on >> 5)),
                          countbits(on & (on >> 6) & 0x0f7bdefu), countbits(on & (on >> 4) & 0x1ef7bdeu)) / many;
    float2 more = max(pairs.xz, pairs.yw), less = min(pairs.xz, pairs.yw);
    float one = max(more.x, more.y), two = one + max(min(more.x, more.y), more.x > more.y ? less.x : less.y);
    uint columns = (on | (on >> 5) | (on >> 10) | (on >> 15) | (on >> 20)) & 31u;
    uint rows = (on | (on >> 1) | (on >> 2) | (on >> 3) | (on >> 4)) & 0x108421u;
    float side_by_side = saturate((two - 0.7) / 0.1);
    float through = columns == 31u || rows == 0x108421u ? max(saturate((one - 0.6) / 0.15), side_by_side) : 0.0;
    return float2(max(through, saturate((less.x - 0.5) / 0.1)), max(saturate((one - 0.5) / 0.15), side_by_side));
}

float3 without_specks(int2 at, float3 light, float3 place, float z, float3 normal, float rough)
{
    float own = max(light.x, max(light.y, light.z)), sum = own, top = own, many = 0.0;
    float far = smoothstep(SPECK_NEAR.x, SPECK_NEAR.y, z);
    float times = lerp(1.0 + (dot_times - 1.0) / 3.0, dot_times, far);
    float own_back = 0.0, paint = 0.0, low = 0.0, lows = 0.0;
    float3 tops = float3(own, 0.0, 0.0); // the three brightest of the surface
    float bright[24], back[24];
    float3 result = light;
    uint i;
    [loop] for (i = 0u; i < 24u; ++i)
    {
        bright[i] = peak_at(at + AROUND[i]);
        back[i] = 0.0; // of another surface
        sum += bright[i];
        top = max(top, bright[i]);
    }
    // (Whether anything stands out at all: most pixels are done here.)
    [loop] for (i = 0u; i < 24u; ++i)
    {
        float dark = bright[i] * 25.0 <= sum ? 1.0 : 0.0;
        low += bright[i] * dark;
        lows += dark;
    }
    [branch] if (top * max(lows, 1.0) > times * low)
    {
        own_back = gives_back(at);
        paint = own_back;
        sum = own;
        many = 1.0;
        [loop] for (i = 0u; i < 24u; ++i)
        {
            int2 q = at + AROUND[i];
            [branch] if (same_surface(q, place, z, normal, rough))
            {
                back[i] = gives_back(q);
                paint += back[i];
                sum += bright[i];
                many += 1.0;
                float v = bright[i];
                tops = v > tops.x ? float3(v, tops.xy) : v > tops.y ? float3(tops.x, v, tops.y) : float3(tops.xy, max(tops.z, v));
            }
        }
    }
    [branch] if (many >= SPECK_SAME)
    {
        float mean = sum / many;
        lows = own <= mean ? 1.0 : 0.0;
        low = own * lows;
        paint /= many;
        [loop] for (i = 0u; i < 24u; ++i)
        {
            if (back[i] > 0.0 && bright[i] <= mean)
            {
                low += bright[i];
                lows += 1.0;
            }
        }
        low /= max(lows, 1.0);
        float most = times * low;
        float may_give = dot_share * dot_times * max((sum - tops.x - tops.y - tops.z) / (many - 3.0) - low, 0.0);
        float own_paint = max(1.0, own_back / paint);
        bool stands_out = own > most * own_paint;
        float found = stands_out ? 1.0 : 0.0;
        uint on = stands_out ? 1u << 12 : 0u;
        float own_more = stands_out ? own - most * own_paint : 0.0;
        // What each gives is more for the nearer ones, 9 parts for itself down to 1 for a corner.
        float parts = 9.0;
        float3 given = light * (9.0 * min(own_more, may_give) / max(own, 1e-6));
        [loop] for (i = 0u; i < 24u; ++i)
        {
            [branch] if (back[i] > 0.0)
            {
                float part = float((3 - abs(AROUND[i].x)) * (3 - abs(AROUND[i].y)));
                float more = bright[i] - most * max(1.0, back[i] / paint);
                parts += part;
                [branch] if (more > 0.0)
                {
                    given += light_at(at + AROUND[i]) * (part * min(more, may_give) / bright[i]);
                    found += 1.0;
                    on |= 1u << uint(AROUND[i].y * 5 + AROUND[i].x + 12);
                }
            }
        }
        float dense = found * 25.0 / many;
        float single = saturate((4.5 - dense) / 1.5);
        // (To a pixel beside some that only touch nothing is given: they may be the corner of a light.)
        float2 shapes = shape_of(on, max(found, 1.0));
        float shape = stands_out ? shapes.x : shapes.y;
        float noise = saturate((13.0 - dense) / 3.0) * (dense > 3.01 ? 1.0 - shape : 1.0);
        float held = low * own_paint * lerp(times, lerp(min(SPECK_HELD, times), times, far), single);
        float left = stands_out ? min(1.0, held / own) : 1.0;
        if (found > 0.0)
            result = lerp(light, light * left + given * (saturate((dense - 4.0) / 3.0) / parts), noise);
    }
    return result;
}

// What rough things mirror. The title gives each pixel one ray, on its way somewhere in the cone the surface's roughness spreads light into: where some
// of the rays meet a window and the others a dim room, a wall is a scatter of single white pixels, and Ray Reconstruction shows it as one, most of
// all while the camera moves. But within that cone pixels beside each other mirror the same, so each gets what the rays of the pixels
// around brought, as far away as the cone is wide where they end (CALM_CONE of its radius) but no farther than the picture's height by CALM_REACH. Seen
// at a slant the cone is flat: narrow across, along the surface. Only what is on the same plane counts, and the more its normal is turned the less.
// A ceiling that mirrors a window at the room's other end has one ray in some hundreds that meets it, so the more rays the better: larp_rr_blocks has
// gathered those of 4 x 4 and of 8 x 8 pixels before, and BLOCK_LOOKS of the blocks, if the cone is wide enough for them, are 1500 rays. Where it is
// too narrow, a streak on wet ground, the pixels themselves are asked, CALM_LOOKS of them and up to CALM_MOST, unless the blocks along it are all alike.
// The card shades some 32 pixels at a time and is done when the last of them is, so the pixels that take the most looks set the price. After every
// 8 looks a pixel stops where no more of them would be seen: what is mirrored is certain to CALM_AGREE of the surface's light, or so even among
// the blocks. (CALM_FULL: it does not, for a comparison, and takes as many as it did before.)
// Where all of it is from a few rays (one bright one among many dark ones, spread out, would draw a disc) it is no measure: fewer than CALM_SURE rays hold back
// what they had more, as far as it could be seen as a grain of CALM_GRAIN of the surface's own light, or as a disc of BLOCK_GRAIN.
// The rest of the picture, paint, lamps, signs, shadows, is not touched: what the picture has of a ray is its light times what the surface mirrors.
#define CALM_FULL 2048u // of `flags`
#define CALM_LOOKS 32u
#define CALM_MOST 64u
#define CALM_LOOKS_FULL 48u
#define CALM_MOST_FULL 144u
#define CALM_AGREE 0.1
#define CALM_CONE 0.7
#define CALM_REACH float2(40.0, 24.0)
#define CALM_SURE float2(1.0, 8.0)
#define CALM_GRAIN 0.25
#define BLOCK_LOOKS 24u
#define BLOCK_LOOKS_FIRST 8u
#define BLOCK_ACROSS float2(4.0, 10.0)
#define BLOCK_GRAIN 0.05
#define BLOCK_ALIKE 0.05
#define BLOCK_OF_ONE 0.5
#define BLOCK_TURNED 0.7
#define BLOCK_UNEVEN float2(0.08, 0.2)

float3 brought(int2 q)
{
    float3 c = mirrored_in.Load(int3(q, 0)).rgb;
    return min(float3(valid_sample(c.x, 0.0), valid_sample(c.y, 0.0), valid_sample(c.z, 0.0)), 65000.0);
}

float most_of(float3 light)
{
    return max(light.x, max(light.y, light.z));
}

// The rays of the pixels of a block that are of one surface.
struct Block
{
    float3 light;  // their mean
    float rms;     // the root of the mean of their squares, of the brightest channel
    float3 normal; // where they point together
    float3 place;  // one of them, from the eye
    float z;       // its depth, 0: nothing there
    float rough;
    float many;    // how many they are
};

// The pixel that says which surface a block of 4 x 4 is of.
int2 middle_of(int2 block)
{
    return block * 4 + 1;
}

bool on_plane(float3 normal, float3 place, float z, float3 other, float zq)
{
    return zq > 0.0 && abs(dot(normal, other - place)) < 0.005 + 0.01 * z;
}

// How far apart the roughness of two pixels of one surface may be. (The ground's changes from stone to stone and with the water between them: where that made
// them two surfaces, single pixels among thousands found no blocks, looked at the pixels around, and all the others waited for them.)
float as_rough(float3 normal)
{
    return normal.z > 0.7 && (flags & CALM_FULL) == 0u ? 0.45 : 0.2;
}

bool of_one(float3 normal, float3 place, float z, float rough, float3 other, float zq, float rq)
{
    return on_plane(normal, place, z, other, zq) && abs(rq - rough) < as_rough(normal);
}

// (`rms` holds the mean of the squares and nothing is divided by `many` until they are put together.)
Block sum_of_four(int2 block)
{
    int2 middle = middle_of(block);
    float4 film = mirrors_at(middle);
    Block b;
    b.light = 0.0;
    b.rms = 0.0;
    b.normal = 0.0;
    b.z = linear_depth(depth_in.Load(int3(middle, 0)));
    b.place = b.z * ray_at(float2(middle) + 0.5);
    b.rough = film.w;
    b.many = 0.0;
    float3 normal = film.xyz;
    [branch] if (b.z > 0.0)
    {
        [loop] for (uint i = 0u; i < 16u; ++i)
        {
            int2 q = block * 4 + int2(i & 3u, i >> 2u);
            float zq = linear_depth(depth_in.Load(int3(q, 0)));
            film = mirrors_at(q);
            [branch] if (of_one(normal, b.place, b.z, b.rough, zq * ray_at(float2(q) + 0.5), zq, film.w))
            {
                float3 light = brought(q);
                float v = most_of(light);
                b.light += light;
                b.rms += v * v;
                b.normal += film.xyz;
                b.many += 1.0;
            }
        }
    }
    return b;
}

Block mean_of(Block b)
{
    float many = max(b.many, 1.0);
    b.light /= many;
    b.rms = sqrt(b.rms / many);
    b.normal = dot(b.normal, b.normal) > 1e-6 ? normalize(b.normal) : float3(0.0, 0.0, 1.0);
    return b;
}

// They lie in two textures, those of 8 x 8 pixels right of those of 4 x 4: the light with rms; and in a word the depth, from bit 16 on how many (0 to 64), from
// 23 on from which of its four a block of 8 x 8 has its place (GLOW_NOTED in those of 4 x 4), from 25 on the roughness, and in another the normal.
int2 large_at(int2 block)
{
    return int2(block.x + 2 * int((width + 7u) / 8u), block.y);
}

void keep_block(int2 at, Block b, uint corner)
{
    float2 flat = b.normal.xy / (abs(b.normal.x) + abs(b.normal.y) + abs(b.normal.z));
    float2 folded = (1.0 - abs(flat.yx)) * (flat.xy >= 0.0 ? 1.0 : -1.0);
    uint2 bits = uint2(round((b.normal.z < 0.0 ? folded : flat) * 32767.0 + 32767.0));
    blocks_light[at] = float4(b.light, b.rms);
    blocks_place[at] = uint2(f32tof16(b.z) | uint(b.many) << 16 | corner << 23 | uint(saturate(b.rough) * 127.0 + 0.5) << 25, bits.x | bits.y << 16);
}

// (Without its light and rms: those are in kept_light.)
Block kept_block(int2 block, bool large)
{
    uint2 words = blocks_place[large ? large_at(block) : block];
    uint corner = (words.x >> 23) & 3u;
    float2 flat = (float2(words.y & 0xffffu, words.y >> 16) - 32767.0) / 32767.0;
    Block b;
    b.light = 0.0;
    b.rms = 0.0;
    b.z = f16tof32(words.x & 0xffffu);
    b.many = float((words.x >> 16) & 127u);
    b.rough = float(words.x >> 25) / 127.0;
    b.normal = float3(flat, 1.0 - abs(flat.x) - abs(flat.y));
    float fold = saturate(-b.normal.z);
    b.normal.xy += b.normal.xy >= 0.0 ? -fold : fold;
    b.normal = normalize(b.normal);
    b.place = b.z * ray_at(float2(middle_of(large ? block * 2 + int2(corner & 1u, corner >> 1) : block)) + 0.5);
    return b;
}

// In w the rms.
float4 kept_light(int2 block, bool large)
{
    return blocks_light[large ? large_at(block) : block];
}

bool glows(int2 q);
#define GLOW_NOTED (1u << 23) // in the word of each block of 4 x 4 (which has no other to say its place): something glows in its 8 x 8 pixels (may_glow)

// Before all else, a thread for each 8 x 8 pixels: its four blocks of 4 x 4, and what of them is of one surface with the fullest as one of 8 x 8.
[numthreads(8, 8, 1)]
void larp_rr_blocks(uint3 id : SV_DispatchThreadID)
{
    int2 tile = int2(id.xy);
    if (tile.x * 8 >= int(width) || tile.y * 8 >= int(height))
        return;
    Block of[4];
    uint i, first = 0u;
    bool any_glows = false;
    [loop] for (i = 0u; i < 64u && !any_glows; ++i)
        any_glows = glows(tile * 8 + int2(i & 7u, i >> 3));
    [loop] for (i = 0u; i < 4u; ++i)
    {
        int2 block = tile * 2 + int2(i & 1u, i >> 1);
        of[i] = sum_of_four(block);
        keep_block(block, mean_of(of[i]), any_glows ? GLOW_NOTED >> 23 : 0u);
        first = of[i].many > of[first].many ? i : first;
    }
    Block whole = of[first];
    float3 normal = mean_of(whole).normal;
    [loop] for (i = 0u; i < 4u; ++i)
    {
        [branch] if (i != first && of[i].many > 0.0 && of_one(normal, whole.place, whole.z, whole.rough, of[i].place, of[i].z, of[i].rough))
        {
            whole.light += of[i].light;
            whole.rms += of[i].rms;
            whole.normal += of[i].normal;
            whole.many += of[i].many;
        }
    }
    keep_block(large_at(tile), mean_of(whole), first);
}

// How far the rays of the pixels around went that ended near, in metres: the harmonic mean, so that where things touch nothing spreads.
float rays_way(int2 at, float z)
{
    float sum = 0.0, many = 0.0;
    [loop] for (int y = -1; y <= 1; ++y)
    {
        [loop] for (int x = -1; x <= 1; ++x)
        {
            int2 q = clamp(at + int2(x, y), int2(0, 0), int2(int(width) - 1, int(height) - 1));
            float d = abs(hit_in.Load(int3(q, 0)).x);
            d = isfinite(d) ? mirror_distance(d, z) : 0.0;
            if (d > 1e-3)
            {
                sum += 1.0 / d;
                many += 1.0;
            }
        }
    }
    return many > 0.0 ? many / sum : 0.0;
}

// How wide the film at a pixel spreads what it mirrors: as it is rough itself, and as the pixels around have theirs turned. In the joints of a wet pavement
// each pixel is a mirror of its own, smaller than the picture can show: one has a headlight in it and the next the night, and as mirrors they were glints
// that jumped about.
#define FILM_BESIDE 0.9
float film_cone(int2 at, float4 film)
{
    float3 sum = film.xyz;
    float many = 1.0;
    [loop] for (uint i = 0u; i < 8u; ++i)
    {
        float3 n = mirrors_at(clamp(at + AROUND[i], int2(0, 0), int2(int(width) - 1, int(height) - 1))).xyz;
        [branch] if (dot(n, film.xyz) > FILM_BESIDE)
        {
            sum += n;
            many += 1.0;
        }
    }
    float own = film.w * film.w;
    return sqrt(own * own + 2.0 * saturate(1.0 - length(sum) / many));
}

// What the looks of one pixel have found.
struct Found
{
    float3 light;  // the sum of what the rays brought, each by its weight
    float weights;
    float squares; // of what each brought, by the brightest channel
    float typical; // the same, but each only once by its weight
    float4 tops;   // the four looks that brought most, falling
};

void add_to(inout Found f, float3 light, float weight, float squares, float typical)
{
    float v = weight * most_of(light);
    f.light += weight * light;
    f.weights += weight;
    f.squares += squares;
    f.typical += typical;
    f.tops = v > f.tops.x ? float4(v, f.tops.xyz) : v > f.tops.y ? float4(f.tops.x, v, f.tops.yz) : v > f.tops.z ? float4(f.tops.xy, v, f.tops.z) : float4(f.tops.xyz, max(f.tops.w, v));
}

// As if so many rays had brought all of it, each as much.
float rays_of(Found f)
{
    float all_light = most_of(f.light);
    return all_light * all_light / max(f.squares, 1e-12);
}

// The mean, or less where it is from fewer rays than `enough`: up to `grain` of the surface's own light `seen` each of the brightest looks may show.
float3 mean_light(Found f, float sure, float grain, float seen, float mirrors)
{
    float all_light = most_of(f.light), others = max(all_light - dot(f.tops, 1.0), 0.0);
    float most = 4.0 * others / f.weights + grain * seen * f.weights / max(mirrors, 1e-4);
    float held = others + dot(min(f.tops, most), 1.0);
    return f.light / f.weights * lerp(held / max(all_light, 1e-12), 1.0, sure);
}

// `raw` is what the pixel's own ray brought, `share` how much of it the surface at `place` (from the eye) mirrors, `rest` all the other light of it.
// `cone` is how wide it spreads what it mirrors: the square of `rough`, or more (film_cone).
// In w how much of what comes out is the others', 0 where the surface is too smooth for that.
float4 calm_mirrored(int2 at, float3 raw, float3 share, float3 rest, float3 place, float z, float3 normal, float rough, float cone)
{
    float away = rays_way(at, z);
    float wide = CALM_CONE * cone * 0.5 * projection_x * float(width) * away / (z + away);
    if (!(wide > 0.5))
        return float4(raw, 0.0);
    bool ground = normal.z > 0.7, full = (flags & CALM_FULL) != 0u;
    float slant = saturate(abs(dot(normal, normalize(place))));
    slant = ground ? slant : max(slant, 0.5); // (Streaks on wet ground stay narrow; walls have more relief than their normals say.)
    float2 along = float2(dot(normal, camera_right), -dot(normal, camera_up)); // where the normal points in the picture
    along = dot(along, along) > 1e-6 ? normalize(along) : float2(1.0, 0.0);
    // (Another turn for each pixel, or the pattern of the looks would show around a bright ray.)
    float first = frac(52.9829189 * frac(dot(float2(at), float2(0.06711056, 0.00583715))));
    float mirrors = most_of(share), seen = most_of(rest), enough = ground ? 0.5 * CALM_SURE.y : CALM_SURE.y; // (On wet ground it is far lamps, and their streaks are to last.)
    Found found;
    found.light = raw;
    found.weights = 1.0;
    found.squares = most_of(raw) * most_of(raw);
    found.typical = found.squares;
    found.tops = float4(most_of(raw), 0.0, 0.0, 0.0);
    Found own = found;
    uint i;
    // Its plane is that of the block it lies in: a pixel's own normal has the relief of plaster or asphalt, and what is around would seem to be off its plane.
    Block home = kept_block(at / 8, true);
    float3 level = home.many >= 16.0 && of_one(home.normal, home.place, home.z, home.rough, place, z, rough) ? home.normal : normal;

    float reach = min(wide, float(height) / CALM_REACH.y), across = min(reach, max(reach * slant, 1.5));
    float narrow = 1.5 * reach * reach / (wide * wide);
    uint most = full ? CALM_LOOKS_FULL : CALM_LOOKS, usual = most;
    {
        // (`few`: the cone is narrower than the blocks. The four around only say whether there is anything to look for.)
        bool few = reach < 2.0 * BLOCK_ACROSS.x, thin = !few && across < BLOCK_ACROSS.x, large = few || (thin ? 0.3 * reach : across) >= BLOCK_ACROSS.y;
        bool alike = false;
        float size = large ? 8.0 : 4.0, places = 0.0, asked = 0.0;
        uint looks = few ? 4u : thin ? BLOCK_LOOKS_FIRST : uint(clamp(3.1416 * reach * across / (size * size), float(BLOCK_LOOKS_FIRST), float(BLOCK_LOOKS)));
        [loop] for (i = 0u; i < looks && !alike; ++i)
        {
            float2 turn;
            float part = thin ? (float(i) + first) / float(looks) : frac((float(i) + 0.5) * 0.7548777);
            sincos(6.2831853 * (first + float(i) * 0.5698403), turn.y, turn.x);
            turn *= float2(reach, across) * sqrt(part);
            if (thin)
            {
                turn = float2(reach * (2.0 * part - 1.0), 0.0);
                part = (2.0 * part - 1.0) * (2.0 * part - 1.0);
            }
            float2 q = float2(at) + 0.5 + turn.x * along + turn.y * float2(-along.y, along.x);
            if (few)
                q = float2(at) + 0.5 + float2(i & 1u ? 4.0 : -4.0, i & 2u ? 4.0 : -4.0);
            [branch] if (all(q >= 0.0) && q.x < float(width) && q.y < float(height))
            {
                Block b = kept_block(int2(q / size), large);
                float turned = max(1.0 - dot(b.normal, normal), 0.0) / (cone * cone);
                asked += 1.0;
                [branch] if (b.many > 0.0 && of_one(level, place, z, rough, b.place, b.z, b.rough) && 1.0 - dot(b.normal, level) < BLOCK_TURNED * cone * cone)
                {
                    float4 light = kept_light(int2(q / size), large);
                    float weight = exp(-narrow * part) * max(exp(-4.0 * turned), 0.05) * b.many;
                    add_to(found, light.rgb, weight, weight * weight / b.many * light.w * light.w, weight * light.w * light.w);
                    places += 1.0;
                }
            }
            // Where the light comes from everywhere alike, or nobody would see the difference, the first few will do.
            uint eights = (i + 1u) / BLOCK_LOOKS_FIRST;
            [branch] if (few ? i == 3u : i + 1u == eights * BLOCK_LOOKS_FIRST && (eights == 1u || !full))
            {
                float bright = most_of(found.light), mean = bright / found.weights;
                if (places < max(3.0, BLOCK_OF_ONE * asked))
                    break;
                alike = (found.typical / max(bright, 1e-12) - mean) * mirrors < BLOCK_ALIKE * max(float(eights), 1.0) * (seen + mean * mirrors);
            }
        }
        // (Along a line the blocks are wider than the cone. In a crease or beside an edge most are of something else, and the few left would show as squares.)
        [branch] if (!few && places >= max(3.0, BLOCK_OF_ONE * asked) && (!thin || alike))
        {
            float rays = rays_of(found), shown = most_of(found.light) / found.weights * mirrors;
            float uneven = shown / max(seen + shown, 1e-12) / sqrt(max(rays, 1e-6));
            float sure = ground ? smoothstep(CALM_SURE.x, enough, rays) : 1.0 - smoothstep(BLOCK_UNEVEN.x, BLOCK_UNEVEN.y, uneven);
            return float4(mean_light(found, sure, BLOCK_GRAIN, seen, mirrors), 1.0);
        }
        usual = alike ? BLOCK_LOOKS_FIRST : most;
    }

    // The pixels themselves, where the cone is narrow or the surface is.
    reach = min(wide, float(height) / CALM_REACH.x);
    across = min(reach, max(reach * slant, 1.5));
    narrow = 1.5 * reach * reach / (wide * wide);
    found = own;
    float pixels = 3.1416 * reach * across;
    usual = min(usual, uint(max(pixels, float(BLOCK_LOOKS_FIRST))));
    uint looks = usual;
    [loop] for (i = 0u; i < looks; ++i)
    {
        // (The first of them are all over the ellipse, as with the blocks: it may be left at them.)
        float2 turn;
        float part = full ? (float(i) + 0.5) / float(usual) : frac((float(i) + 0.5) * 0.7548777);
        sincos(6.2831853 * first + float(i) * (full ? 2.399963 : 3.5804412), turn.y, turn.x);
        turn *= float2(reach, across) * sqrt(part);
        int2 q = at + int2(round(turn.x * along + turn.y * float2(-along.y, along.x)));
        [branch] if (all(q >= 0) && q.x < int(width) && q.y < int(height))
        {
            // (Most of what is not of the surface is told by its depth alone.)
            float zq = linear_depth(depth_in.Load(int3(q, 0)));
            [branch] if (on_plane(level, place, z, zq * ray_at(float2(q) + 0.5), zq))
            {
                float4 film = mirrors_at(q);
                [branch] if (abs(film.w - rough) < as_rough(level))
                {
                    // How far their normals are apart, against the cone.
                    float turned = max(1.0 - dot(film.xyz, normal), 0.0) / (cone * cone);
                    float3 light = brought(q);
                    float weight = exp(-narrow * part) * max(exp(-4.0 * turned), 0.05), v = weight * most_of(light);
                    add_to(found, light, weight, v * v, v * most_of(light));
                }
            }
        }
        [branch] if (!full && ((i + 1u) & 7u) == 0u)
        {
            float shown = most_of(found.light) / found.weights * mirrors, sure_to = CALM_AGREE * (seen + shown);
            if (found.weights > 3.0 && shown * shown < sure_to * sure_to * rays_of(found))
                break;
        }
        // (Not for what nobody sees, nor on the ground, where it is single pixels among those the blocks were enough for.)
        if (i + 1u == most && looks == most && (full || !ground) && rays_of(found) < enough && wide * wide > reach * reach * float(CALM_MOST_FULL / CALM_LOOKS_FULL)
            && most_of(found.light) * mirrors > 0.02 * seen * found.weights)
            looks = full ? CALM_MOST_FULL : CALM_MOST;
    }
    // (Close by, the looks are of a few pixels, and thin metal has few of its own: it shows nothing but what it mirrors, and would turn dark.)
    pixels = lerp(pixels, min(pixels, found.weights), saturate(4.0 * mirrors - 0.6));
    // A rim or a wire has none of its own beside it.
    float known = saturate(reach - 0.5) * saturate(2.0 * found.weights - 2.4);
    float3 calm = mean_light(found, smoothstep(CALM_SURE.x, clamp(0.25 * pixels, 1.5, enough), rays_of(found)), CALM_GRAIN, seen, mirrors);
    return float4(lerp(raw, calm, known), known);
}

// What smooth things mirror from near. The title lights what a ray meets by quick means of its own, and in a corner, a
// bathtub or behind a toilet's lid most of it comes out black: pixels of a chrome tap that mirror the same edge of
// the tub were black or bright, whichever program had lit them, and Ray Reconstruction showed that as small squares.
// But here the whole picture is there, lit as it should be. So a place that is mirrored from up to near_mirrors metres
// away and is itself seen in the picture has its light from there. One that is not seen (behind the tap) stays as it is
// unless it is black (NEAR_BLACK, of what is around it): then it has the light of what is seen within
// NEAR_AROUND metres of it, of its own plane if there is any, else of everything there, NEAR_ELSE of it.
// The same quick means also make some of such places far too bright, side by side with the black ones. So where some of the pixels
// around that mirror the same place are black (NEAR_DOUBT of them), one that is brighter than what is seen there (NEAR_BRIGHT) has the light of that too. A real
// light or a patch of sun has no black in it.
// Metal gives no light to others: what it shows is another's. It shows little but that, so it is mended when rougher as well.
// The search ends as soon as the light is well above what counts as black and below what counts as far too bright (NEAR_KEPT), or less than NEAR_LEAST of what is
// seen. (NEAR_FULL: it does not, for a comparison.)
#define NEAR_FULL 4096u // of `flags`
#define NEAR_ROUGH float2(0.2, 0.3)
#define NEAR_ROUGH_METAL float2(0.45, 0.6)
#define NEAR_DOUBT float2(0.05, 0.2)
#define NEAR_BRIGHT float2(1.5, 3.0)
#define NEAR_BLACK float2(0.04, 0.15)
#define NEAR_AROUND 0.25
#define NEAR_ELSE 0.7
#define NEAR_LOOKS 24u
#define NEAR_KEPT float2(0.3, 0.75)
#define NEAR_LEAST 0.01

// The place that pixel q mirrors, from the eye, and how far its ray went; false if it is none from near.
bool mirrored_place(int2 q, out float3 spot, out float3 way, out float away)
{
    spot = 0.0;
    way = 0.0;
    away = 0.0;
    if (any(q < 0) || q.x >= int(width) || q.y >= int(height))
        return false;
    float z = linear_depth(depth_in.Load(int3(q, 0))), d = abs(hit_in.Load(int3(q, 0)).x);
    away = isfinite(d) ? mirror_distance(d, z) : 0.0;
    bool near = z > 0.0 && away > 0.003 && away < near_mirrors;
    [branch] if (near)
    {
        float3 ray = ray_at(float2(q) + 0.5);
        way = reflect(normalize(ray), mirrors_at(q).xyz);
        spot = z * ray + away * way;
        near = all(isfinite(spot));
    }
    return near;
}

// The plane of the mirrored places around pixel `at`, as its normal towards the ray; 0 where they are not of one.
float3 mirrored_plane(int2 at, float3 way)
{
    float3 a, b = 0.0, c = 0.0, d = 0.0, unused;
    float far;
    bool all_near = mirrored_place(at - int2(2, 0), a, unused, far);
    [branch] if (all_near)
        all_near = mirrored_place(at + int2(2, 0), b, unused, far);
    [branch] if (all_near)
        all_near = mirrored_place(at - int2(0, 2), c, unused, far);
    [branch] if (all_near)
        all_near = mirrored_place(at + int2(0, 2), d, unused, far);
    float3 across = b - a, down = d - c, n = cross(across, down);
    float wide = length(across), high = length(down), size = length(n);
    if (!all_near || !(size > 0.2 * wide * high) || max(wide, high) > NEAR_AROUND || min(wide, high) < 1e-5)
        return 0.0;
    n /= size;
    return dot(n, way) > 0.0 ? -n : n;
}

// The light of pixel q's surface, if it can give any and lies within `reach` metres of `spot`: its place against that, its normal, and what is seen of it.
bool gives_light(int2 q, float3 spot, float reach, out float3 off, out float3 normal, out float3 seen)
{
    off = 0.0;
    normal = 0.0;
    seen = 0.0;
    if (any(q < 0) || q.x >= int(width) || q.y >= int(height))
        return false;
    float z = linear_depth(depth_in.Load(int3(q, 0)));
    off = z * ray_at(float2(q) + 0.5) - spot;
    bool gives = z > 0.0 && dot(off, off) < reach * reach;
    [branch] if (gives)
    {
        float3 s = specular_in.Load(int3(q, 0)).rgb;
        s *= s;
        gives = max(s.r, max(s.g, s.b)) < 0.164; // (Metal: over 0.3 at a right angle.)
        [branch] if (gives)
        {
            normal = oct24(normals_in.Load(int3(q, 0)));
            seen = light_at(q);
        }
    }
    return gives;
}

// How many of the pixels around `at` that mirror something close to `spot` got next to nothing from there, less than `black`: a share.
float left_black(int2 at, float3 spot, float black)
{
    float many = 0.0, blacks = 0.0;
    bool none = false;
    // (Every other one of them first, as on a chessboard: where none of those is black, a few of the others would not count for much.)
    [loop] for (uint i = 0u; i < 16u && !none; ++i)
    {
        uint row = (i >> 1) & 3u;
        int2 q = at + int2(int(((i & 1u) << 1) + ((row + (i >> 3)) & 1u)) * 2 - 3, int(row) * 2 - 3);
        float3 there, way;
        float away;
        [branch] if (mirrored_place(q, there, way, away) && length(there - spot) < 0.5 * NEAR_AROUND)
        {
            many += 1.0;
            blacks += most_of(brought(q)) < black ? 1.0 : 0.0;
        }
        none = i == 7u && many > 3.0 && blacks == 0.0 && (flags & NEAR_FULL) == 0u;
    }
    return many > 3.0 ? blacks / many : 0.0;
}

// The light of what pixel `at` mirrors, and how much of the pixel's own (`raw`) it is to take the place of. `shows` is how much of what the pixel mirrors is
// seen, against all light of it.
float4 with_near_light(int2 at, float3 raw, float shows)
{
    float3 spot, way, off, normal, seen;
    float away;
    bool near = mirrored_place(at, spot, way, away);
    float z = dot(spot, camera_forward);
    if (!near || z < 0.05)
        return 0.0;
    float2 size = float2(width, height);
    float2 centre = (0.5 + float2(0.5, -0.5) * float2(dot(spot, camera_right) * projection_x, dot(spot, camera_up) * projection_y) / z) * size;
    float3 light = raw;
    float part = 1.0;
    bool gives = gives_light(int2(floor(centre)), spot, 0.01 + 0.01 * z, off, normal, seen), full = (flags & NEAR_FULL) != 0u;
    [branch] if (gives && dot(normal, way) < 0.05)
        light = seen;
    else
    {
        float3 plane = mirrored_plane(at, way);
        float reach = min(NEAR_AROUND, 0.05 + away);
        float2 wide = 0.5 * reach / z * float2(projection_x, projection_y) * size;
        float3 of_plane = 0.0, of_all = 0.0;
        float planes = 0.0, alls = 0.0;
        bool sure = false;
        [loop] for (uint i = 0u; i < NEAR_LOOKS && !sure; ++i)
        {
            float2 turn;
            uint k = i * 7u % NEAR_LOOKS; // (The first of them are from near and far.)
            sincos(float(k) * 2.399963, turn.y, turn.x);
            int2 q = int2(floor(centre + turn * wide * pow((float(k) + 0.5) / float(NEAR_LOOKS), 0.75)));
            [branch] if (gives_light(q, spot, reach, off, normal, seen))
            {
                float gone = dot(off, off) / (reach * reach);
                float weight = saturate(1.0 - gone) / (gone + 0.01);
                float beside = abs(dot(off, plane)) / (0.02 + 0.15 * length(off));
                float same = saturate(dot(normal, plane));
                same *= same;
                same *= same * saturate(1.0 - beside * beside) * (dot(normal, way) < 0.05 ? 1.0 : 0.0);
                of_all += weight * seen;
                alls += weight;
                of_plane += weight * same * seen;
                planes += weight * same;
            }
            // Where it is neither black nor far too bright, by a good measure, it stays as it is whatever the rest say; and nobody sees what is dark anyway.
            [branch] if (!full && (i & 3u) == 3u && alls > 0.3)
            {
                float top = most_of(lerp(of_all * (NEAR_ELSE / alls), of_plane / max(planes, 1e-6), saturate(planes))), own = most_of(raw);
                sure = (own > NEAR_KEPT.x * top && own < NEAR_KEPT.y * top) || max(own, top) * shows < NEAR_LEAST;
            }
        }
        of_all *= NEAR_ELSE / max(alls, 1e-6);
        of_plane /= max(planes, 1e-6);
        float3 around = lerp(of_all, of_plane, saturate(planes));
        float top = max(around.r, max(around.g, around.b)), dark = max(raw.r, max(raw.g, raw.b)) / max(top, 1e-6);
        float known = max(saturate(planes), saturate(alls / 1.5));
        light = max(raw, around);
        part = known * (1.0 - smoothstep(NEAR_BLACK.x, NEAR_BLACK.y, dark));
        [branch] if (known > 0.0 && dark > NEAR_BRIGHT.x)
        {
            light = around;
            part = known * smoothstep(NEAR_BRIGHT.x, NEAR_BRIGHT.y, dark) * smoothstep(NEAR_DOUBT.x, NEAR_DOUBT.y, left_black(at, spot, NEAR_BLACK.x * top));
        }
    }
    return float4(light, part * saturate(2.0 - 2.0 * away / near_mirrors));
}

// Rims. An edge that is rounded over less than a pixel or two sends each pixel's one ray another way: the edges of a chrome tap and the frame of a
// door were rows of dots, bright where a ray happened to meet the window. What such a pixel shows is all that the edge mirrors within it, and the pixels
// along the edge have looked at that too. So where the normal turns fast to both sides (RIM_TURN, as the distance of two unit vectors; a flat face right
// beside an edge turns to one side only) it has the mean of the rays within RIM_REACH pixels whose normals are no farther off than it turns from pixel to pixel.
// No ray may carry that mean. Of a rougher edge one ray in a hundred brings fifty times what the others do, another one each frame: Ray Reconstruction holds
// a single bright pixel, but as a plain mean it lit all pixels within reach, and chrome rods at a window had short bright streaks that jumped about. So each
// of the four brightest looks counts for no more than RIM_MOST times what all the others come to: over 200 frames of such rays the mean is then as steady as
// the pixels are without it, seen from near and from afar. (With the mean of the roots it was not.) Of few looks fewer are held, or nothing would be left.
// Leaves, joints and rough stone are full of such rims, in more than half of all groups of 32 pixels that the card shades at a time, and each group waits for the
// one that looks the longest. But next to paint little is seen of what they mirror: a quarter of the pixels within reach is enough (RIM_LEAST of them on the
// rim) where the rest would change what is seen by less than RIM_AGREE. (NEAR_FULL: all are asked, for a comparison.)
#define RIM_TURN float2(0.12, 0.3)
#define RIM_REACH 5
#define RIM_MOST 2.0
#define RIM_FAR 40.0 // metres
#define RIM_AGREE 0.03
#define RIM_LEAST 6.0

// How far the normal of pixel q is off, or 9 if it lies outside of the picture.
float turned_to(int2 q, float3 normal)
{
    float off = 9.0;
    [branch] if (all(q >= 0) && q.x < int(width) && q.y < int(height))
        off = length(mirrors_at(q).xyz - normal);
    return off;
}

// The same, or 9 if q shows something else.
float beside_it(int2 q, float z, float off)
{
    [branch] if (off < 8.0)
        off = abs(linear_depth(depth_in.Load(int3(q, 0))) - z) < 0.02 * z ? off : 9.0;
    return off;
}

// By how much it turns between the two sides: nothing if it is that of one of them, for there the surface goes on flat.
float turns_by(float one, float other)
{
    return one < 8.0 && other < 8.0 ? sqrt(one * other) : one < 8.0 ? one : other < 8.0 ? other : 0.0;
}

// What a pixel on a rim mirrors, and in w how much of that counts. `shows`: as with with_near_light.
float4 along_a_rim(int2 at, float3 raw, float z, float3 normal, float shows)
{
    bool full = (flags & NEAR_FULL) != 0u;
    int2 a = at - int2(1, 0), b = at + int2(1, 0), c = at - int2(0, 1), d = at + int2(0, 1);
    float4 off = float4(turned_to(a, normal), turned_to(b, normal), turned_to(c, normal), turned_to(d, normal));
    [branch] if (!(max(max(off.x, off.y), max(off.z, off.w)) > RIM_TURN.x))
        return float4(raw, 0.0);
    off = float4(beside_it(a, z, off.x), beside_it(b, z, off.y), beside_it(c, z, off.z), beside_it(d, z, off.w));
    float turn = max(turns_by(off.x, off.y), turns_by(off.z, off.w)), counts = smoothstep(RIM_TURN.x, RIM_TURN.y, turn);
    if (!(counts > 0.0))
        return float4(raw, 0.0);
    shows *= counts;
    float wide = min(0.5 * turn, 0.5), looks = 1.0;
    Found found;
    found.light = raw;
    found.weights = 1.0;
    found.squares = most_of(raw) * most_of(raw);
    found.typical = most_of(raw); // (the sum of the brightest channels here: looks of several colours come to more than their sum shows)
    found.tops = float4(most_of(raw), 0.0, 0.0, 0.0);
    bool sure = false;
    // (In four turns, each of every other pixel of every other row.)
    [loop] for (uint turns = 0u; turns < 4u && !sure; ++turns)
    {
        int2 from = int2(turns == 1u || turns == 2u ? 1 : 0, turns & 1u);
        [loop] for (int y = from.y - RIM_REACH - 1; y <= RIM_REACH; y += 2)
            [loop] for (int x = from.x - RIM_REACH - 1; x <= RIM_REACH; x += 2)
            {
                float away = float(x * x + y * y) / float(RIM_REACH * RIM_REACH);
                [branch] if (away > 0.0 && away <= 1.0)
                {
                    int2 q = at + int2(x, y);
                    float gone = turned_to(q, normal);
                    [branch] if (gone < 3.0 * wide && beside_it(q, z, gone) < 8.0)
                    {
                        float3 light = brought(q);
                        gone /= wide;
                        float weight = exp(-0.5 * gone * gone - away), v = most_of(light);
                        add_to(found, light, weight, weight * v * v, weight * v);
                        looks += 1.0;
                    }
                }
            }
        // Where they agree, or nobody would see the difference, the rest would only say the same.
        float mean = found.typical / found.weights, doubt = max(found.squares / found.weights - mean * mean, 0.0) / looks;
        sure = !full && looks >= RIM_LEAST && doubt * shows * shows < RIM_AGREE * RIM_AGREE;
    }
    float4 tops = found.tops * float4(1.0, looks >= 8.0, looks >= 12.0, looks >= 16.0);
    float others = max(found.typical - dot(tops, 1.0), 0.0);
    float held = others + dot(min(tops, RIM_MOST * others / found.weights), 1.0);
    return float4(found.light / found.weights * (held / max(found.typical, 1e-12)), counts * saturate(found.weights - 1.5));
}

// How much of the light of what is seen `z` metres away along the view the title's haze lets through:
// between the eight cells around the place. (The slices' rule is from noasden's VIPT, fogLight in
// paths/instead.hlsl, GPL-3.0-or-later.)
float3 let_through(uint2 pixel, float z)
{
    if (!(haze_reach > 0.0) || !(z > 0.0))
        return 1.0;
    uint3 cells;
    haze_in.GetDimensions(cells.x, cells.y, cells.z);
    float slice = saturate(haze_slices.x * log2(saturate(z / haze_reach) * haze_slices.y + 1.0));
    float3 at = float3((float2(pixel) + 0.5) / float2(width, height), slice) * float3(cells) - 0.5;
    int3 low = int3(floor(at));
    float3 beyond = at - floor(at);
    float3 sum = 0.0;
    [unroll] for (uint i = 0u; i < 8u; ++i)
    {
        int3 corner = int3(i & 1u, (i >> 1u) & 1u, i >> 2u);
        float3 part = lerp(1.0 - beyond, beyond, float3(corner));
        float3 cell = haze_in.Load(int4(clamp(low + corner, int3(0, 0, 0), int3(cells) - 1), 0)).rgb;
        sum += float3(valid_sample(cell.x, 1.0), valid_sample(cell.y, 1.0), valid_sample(cell.z, 1.0)) * (part.x * part.y * part.z);
    }
    return saturate(sum);
}

// The same for what the guides tell of the surface there.
float3 told_through(float3 through)
{
    return lerp(haze_least, 1.0, through);
}

// The letters of a lit sign and the wires of a lamp are a pixel wide from afar, or less: each picture is shifted by a part of a pixel, and has one part of them or
// another or none. Told of what is there in each picture, red paint, the sign's grey body and the bright house far behind it by turns, Ray Reconstruction let the
// letters come and go as fast, for a minute at a time. Their light is their own whatever stands there. So around what glows and is narrow (GLOW_NARROW) all pixels
// are told of the same, softly: the mean of what does not glow there, as it would be told. As much so as that light is more than its paint would give back of the
// light around it. The rims of what is wide, a lit window or a screen, stay as sharp as they are.
#define GLOW_KIND 4u      // the G-buffer's word for what a glowing surface is made of
#define GLOW_LEAST 0.002
#define GLOW_NARROW 2     // so many pixels away on both sides nothing glows
#define GLOW_AROUND 2     // so far from it they are told of the same
#define GLOW_MEAN 3       // and so far around each the mean is taken,
#define GLOW_SOFT 4.5     // over the square of this distance falling to a third
#define GLOW_RIM 0.6      // how much of it counts in the outermost ring
#define GLOW_HELD 3       // so far from it the denoiser is to follow the picture as little as it can (quick_out), for in some pictures no part of a letter is hit
#define GLOW_STILL float2(0.25, 1.0) // where nothing moves so many pixels a frame, wholly and not at all (tail lights, a flying camera)
struct Beside
{
    float share;
    float held;
    float3 albedo;
    float3 specular;
    float3 normal;
    float rough;
    bool near;  // something glows there now
    bool off;   // or could, but does not
    float steady; // how sure it is that what glows there shines as a whole, not in dots that come and go; negative: nothing there says so
    float third; // the light of the third brightest pixel around
    bool many;  // three of those that glow are there now
};

bool can_glow(int2 q)
{
    return (uint(albedo_in.Load(int3(q, 0)).a * 255.0 + 0.5) & 31u) == GLOW_KIND;
}

bool glows(int2 q)
{
    float4 g = glow_in.Load(int3(q, 0));
    bool on = g.a * most_of(g.rgb) > GLOW_LEAST;
    [branch] if (on)
        on = can_glow(q);
    return on;
}

bool narrow_glow(int2 q)
{
    bool narrow = glows(q);
    [branch] if (narrow)
    {
        int2 x = int2(GLOW_NARROW, 0), y = int2(0, GLOW_NARROW);
        bool across = glows(q - x) || glows(q + x), along = glows(q - y) || glows(q + y);
        narrow = !(across && along);
    }
    return narrow;
}

// Whether anything may glow within GLOW_HELD pixels, by what larp_rr_blocks noted: of the 49 around nearly every pixel none does.
bool may_glow(int2 at)
{
    bool may = true;
#ifndef PATHS
    [branch] if ((flags & 0xc4u) == 0xc4u && (flags & 0x300u) != 0u) // (Else that did not go before.)
    {
        int2 low = max(at - GLOW_HELD, int2(0, 0)) >> 2, high = min(at + GLOW_HELD, int2(int(width), int(height)) - 1) >> 2;
        may = ((blocks_place[low].x | blocks_place[high].x | blocks_place[int2(low.x, high.y)].x | blocks_place[int2(high.x, low.y)].x) & GLOW_NOTED) != 0u;
    }
#endif
    return may;
}

// `kept`: something glowed there a moment ago, and the mean is wanted all the same.
Beside beside_a_glow(int2 at, float3 ray, bool kept)
{
    Beside b = (Beside)0;
    bool may = may_glow(at);
    float nearest = 1e3, seen = 0.0, paint = 0.0;
    int x, y;
    [loop] for (y = -GLOW_HELD; y <= GLOW_HELD && may; ++y)
    {
        [loop] for (x = -GLOW_HELD; x <= GLOW_HELD; ++x)
        {
            int2 q = at + int2(x, y);
            [branch] if (narrow_glow(q))
            {
                float v = most_of(light_at(q));
                nearest = min(nearest, float(max(abs(x), abs(y))));
                paint = v > seen ? gives_back(q) : paint;
                seen = max(seen, v);
            }
        }
    }
    b.near = nearest < 100.0;
    [branch] if (b.near || kept)
    {
        float weights = 0.0, solid = 0.0, light = 0.0, lit = 0.0, dark = 0.0;
        float3 top = 0.0;
        [loop] for (y = -GLOW_MEAN; y <= GLOW_MEAN; ++y)
        {
            [loop] for (x = -GLOW_MEAN; x <= GLOW_MEAN; ++x)
            {
                int2 q = at + int2(x, y);
                bool inside = all(q >= 0) && q.x < int(width) && q.y < int(height), on = inside && glows(q);
                lit += on ? 1.0 : 0.0;
                float v = inside ? most_of(light_at(q)) : 0.0;
                top = v > top.x ? float3(v, top.xy) : v > top.y ? float3(top.x, v, top.y) : float3(top.xy, max(top.z, v));
                [branch] if (inside && !on)
                {
                    float w = exp(-float(x * x + y * y) / GLOW_SOFT), z = linear_depth(depth_in.Load(int3(q, 0)));
                    weights += w;
                    bool could = can_glow(q);
                    b.off = b.off || could;
                    dark += could ? 1.0 : 0.0;
                    [branch] if (z > 0.0)
                    {
                        float3 through = told_through(let_through(uint2(q), z)), s = specular_in.Load(int3(q, 0)).rgb;
                        float4 m = mirrors_at(q);
                        float relief = saturate(2.0 * dot(through, 1.0 / 3.0));
                        s *= s;
                        b.albedo += w * lerp((float3)0.5, albedo_in.Load(int3(q, 0)).rgb, through);
                        b.specular += w * through * environment_brdf(s * (2.0 - s), m.w * m.w, dot(m.xyz, -ray));
                        b.normal += w * lerp(-ray, m.xyz, relief);
                        b.rough += w * lerp(1.0, m.w, relief);
                        light += w * v / gives_back(q);
                        solid += w;
                    }
                    else // (The sky, as it is told of.)
                        b.albedo += w * 0.5;
                }
            }
        }
        b.third = top.z;
        b.many = lit >= 3.0;
        b.steady = lit + dark > 0.0 ? saturate(2.0 - 4.0 * dark / (lit + dark)) : -1.0;
        [branch] if (weights > 0.0)
        {
            float painted = solid > 0.0 ? light / solid * paint : 0.0;
            b.held = b.near ? saturate(2.0 - 2.0 * painted / max(seen, 1e-6)) : 0.0;
            b.share = b.held * (nearest < float(GLOW_AROUND) ? 1.0 : nearest > float(GLOW_AROUND) ? 0.0 : GLOW_RIM);
            b.albedo /= weights;
            b.specular /= weights;
            b.normal = dot(b.normal, b.normal) > 1e-4 ? normalize(b.normal) : -ray;
            b.rough = solid > 0.0 ? b.rough / solid : 1.0;
        }
    }
    return b;
}

#ifndef PATHS
// Which part of a letter is in a picture goes by that picture's shift, and with some shifts none is, for some of its pixels or for a whole piece of it. In such a
// picture the place was told of as it is, and the denoiser was to follow the picture again (the likely reason why the letters still broke up in some spells). So
// the place is remembered for a whole round of shifts (glow_stays), what is told there goes over to anything else slowly (`pace`, for tell and eased_hit), and
// a pixel of the sky there is told of as those beside it. What moves takes the memory with it, and so does a light that goes out.
//
// Even so, and told nothing at all, it let them come and go where the letters lay badly on the pixels: every second picture had half as much of them. So where
// nothing moves the light there is the mean of a round of shifts, too (`eases`, for steady_light): then each picture has the same of a letter. Not where much
// could glow and does not: the dots of a board on which words run come and go by themselves.
#define GLOW_LEAVES 16.0 // each pixel that a place moves takes so many pictures off
#define GLOW_SLOW 32.0
Beside kept_beside(int2 at, float3 ray, float moved, out float pace, out float eases)
{
    float4 was = glow_kept[at];
    uint left = (glow_stays & 256u) != 0u ? 0u : uint(was.z * 255.0 + 0.5);
    left -= min(left, uint(min(GLOW_LEAVES * moved, 255.0)));
    bool kept = left > 0u;
    Beside b = beside_a_glow(at, ray, kept);
    float2 stays = 0.0;
    pace = 1.0;
    eases = 1.0;
    float steady = !kept ? max(b.steady, 0.0) : b.steady < 0.0 ? was.w : lerp(was.w, b.steady, 0.125);
    [branch] if (b.near || (kept && !b.off))
    {
        float2 old = kept ? was.xy : 0.0;
        stays = b.near ? max(float2(b.held, b.share), old - 1.0 / 255.0 - 0.3 * moved) : old;
        left = stays.x < 0.5 / 255.0 ? 0u : b.near ? glow_stays & 255u : left - 1u;
        stays = left > 0u ? stays : 0.0;
        [branch] if (kept)
        {
            float slow = saturate(1.0 / GLOW_SLOW + moved);
            pace = lerp(1.0, slow, saturate(2.0 * stays.x));
            eases = (layers & LAYER_NO_MEAN) != 0u ? 1.0 : lerp(1.0, slow, saturate(2.0 * stays.y) * steady);
        }
    }
    else
        left = 0u;
    b.held = stays.x;
    b.share = stays.y;
    float4 is = float4(stays, float(left) / 255.0, left > 0u ? steady : 0.0);
    [branch] if (any(abs(is - was) > 0.001))
        glow_kept[at] = is;
    return b;
}
#endif

// What is told of the pixel's surface. With a `pace` under 1 it goes over to that from what was told in the last picture, which is still there.
void tell(uint2 at, float3 albedo, float marked, float3 specular, float3 normal, float rough, float pace, float3 ray)
{
    [branch] if (pace < 1.0)
    {
        float3 paint = albedo_out[at].rgb, shine = specular_out[at].rgb;
        float4 turned = normal_roughness_out[at];
        [branch] if (all(isfinite(paint)) && all(isfinite(shine)) && all(isfinite(turned)))
        {
            albedo = lerp(paint, albedo, pace);
            specular = lerp(shine, specular, pace);
            normal = lerp(turned.xyz, normal, pace);
            normal = dot(normal, normal) > 1e-4 ? normalize(normal) : (float3)0.0;
            rough = lerp(turned.w, rough, pace);
        }
    }
    [branch] if ((layers & (LAYER_NO_ALBEDO | LAYER_NO_SPECULAR | LAYER_NO_NORMALS | LAYER_NO_ROUGHNESS)) != 0u)
    {
        albedo = (layers & LAYER_NO_ALBEDO) != 0u ? (float3)0.5 : albedo;
        specular = (layers & LAYER_NO_SPECULAR) != 0u ? (float3)0.0 : specular;
        normal = (layers & LAYER_NO_NORMALS) != 0u ? -ray : normal;
        rough = (layers & LAYER_NO_ROUGHNESS) != 0u ? 1.0 : rough;
    }
    albedo_out[at] = float4(albedo, marked);
    normal_roughness_out[at] = float4(normal, rough);
    specular_out[at] = float4(specular, 1.0);
}

float eased_hit(uint2 at, float hit, float pace)
{
    [branch] if (pace < 1.0)
    {
        float last = hit_distance_out[at];
        hit = isfinite(last) && last > 0.0 && hit > 0.0 ? min(1.0 / lerp(1.0 / last, 1.0 / hit, pace), FAR) : hit;
    }
    return hit;
}

float3 no_more_than(float3 light, float most)
{
    return light * min(1.0, most / max(most_of(light), 1e-6));
}

// `before`: what the last picture was given there. A drop of rain that catches a lamp's light in front of a letter is a hundred times as bright, and one such
// picture would be seen for seconds. So a picture brings at most GLOW_MOST times what the third brightest pixel around has, or so many times what was there before
// that a bulb that is hit in only one of so many pictures still has its light (GLOW_RARE, fewer among others that glow). And among others what was there before
// is held to GLOW_HAD times the third brightest, for a drop may have been in the first picture.
#define GLOW_MOST 3.0
#define GLOW_RARE float2(32.0, 8.0)
#define GLOW_HAD 8.0
float3 steady_light(float3 light, float3 before, float eases, Beside b)
{
    [branch] if (eases < 1.0 && all(isfinite(before)))
    {
        before = b.many ? no_more_than(before, GLOW_HAD * b.third) : before;
        light = no_more_than(light, max(GLOW_MOST * b.third, (b.many ? GLOW_RARE.y : GLOW_RARE.x) * most_of(before)));
        light = lerp(before, light, eases);
    }
    return light;
}

[numthreads(8, 8, 1)]
void larp_rr_decode(uint3 id : SV_DispatchThreadID)
{
    if (id.x >= width || id.y >= height)
        return;
    // The picture itself goes through here too, sanitised: without the numbers that would stay in the
    // denoiser's memory for good (no non-finite, no negative, nothing past 65000).
    float4 picture = color_in[id.xy];
    float3 clean = min(float3(valid_sample(picture.x, 0.0), valid_sample(picture.y, 0.0), valid_sample(picture.z, 0.0)), 65000.0);
#ifndef PATHS
    float3 before = color_out[id.xy].rgb;
    float eases = 1.0;
#endif
    color_out[id.xy] = float4(clean, 1.0);
#ifdef PATHS
    bool ours = traced();
    float rr_quick = float((paths_say >> 16) & 255u) / 255.0;
    [branch] if (ours && (paths.Load(PATH_LOOKS) & 0x10000u) != 0u)
    {
        uint pt_tick = paths.Load(0);
        uint2 pt_tile = id.xy >> 3;
        uint pt_tw = (width + 7u) >> 3;
        uint pt_idx = pt_tile.y * pt_tw + pt_tile.x;
        if (pt_idx < TILE_STRIDE_FLUX)
        {
            float tc = f16tof32(paths.Load(TILE_CHANGE_AT + ((pt_tick & 1u) * TILE_STRIDE_FLUX + pt_idx) * 4u) & 65535u);
            if (isfinite(tc) && tc > 0.05)
                rr_quick = max(rr_quick, saturate(rr_quick + tc * 0.85));
        }
    }
    quick_out[id.xy] = rr_quick;
    sparks_out[id.xy] = 0u;
    [branch] if (ours)
    {
        float3 left = drowned(id.xy, clean);
        color_out[id.xy] = float4(left, 1.0);
        remember(id.xy, left);
    }
#else
    quick_out[id.xy] = quickness;
#endif
    bool smv = (flags & 32u) != 0u;
    bool mirror = (flags & 64u) != 0u;
    float3 alb = albedo_in[id.xy].rgb;
    float4 t = normals_in[id.xy];
    float3 s = specular_in[id.xy].rgb;
    bool with_depth = (flags & 4u) != 0u;
    float raw_depth = with_depth ? depth_in[id.xy] : 0.0;
    float sky_rz = with_depth ? rz_of(raw_depth) : 1.0;
    bool clear = !any(alb) && !any(t) && !any(s);
    bool sky = with_depth ? sky_rz <= 0.0 : clear;
    // Water or glass in front of the G-buffer's surface or the sky: the pixel's surface is the layer's.
    Layer layer = no_layer(0.0);
    bool layered = (layers & (LAYER_WATER | LAYER_GLASS)) != 0u;
#ifdef PATHS
    own_panes = find_panes();
    layered = layered || own_panes;
#endif
    [branch] if (with_depth && layered)
        layer = layer_at(int2(id.xy), sky_rz);
    float marked = 1.0;
    if ((layers & LAYER_ASIDE) != 0u)
    {
        marked = !layer.on ? 1.0 : layer.glass ? 0.5 : 0.0;
        layer = no_layer(0.0);
    }
    float3 view_ray = ray_at(float2(id.xy) + 0.5);
    float3 ray = normalize(view_ray);
    bool nothing = (sky || clear) && !layer.on, untold = (layers & LAYER_NO_GUIDES) != 0u;
    float pace = 1.0;
#ifndef PATHS
    Beside beside = (Beside)0;
    [branch] if (!untold)
    {
        float moved = length(vectors_in.Load(int3(id.xy, 0)).xy * mv_scale);
        beside = kept_beside(int2(id.xy), ray, isfinite(moved) ? moved : 100.0, pace, eases);
        // (Told of the same it still let them come and go in some spells, and with -0.75 as well. With path traced light it does not.)
        [branch] if (beside.held > 0.0)
            quick_out[id.xy] = lerp(quickness, -1.0, saturate(2.0 * beside.held) * (1.0 - smoothstep(GLOW_STILL.x, GLOW_STILL.y, moved)));
        untold = (layers & LAYER_NO_BESIDE) != 0u && beside.held > 0.5;
        [branch] if (nothing && !untold && beside.held > 0.0)
        {
            tell(id.xy, lerp((float3)0.5, beside.albedo, beside.share), 1.0, beside.specular * beside.share,
                beside.share > 0.0 ? beside.normal : (float3)0.0, beside.rough * beside.share, pace, ray);
            hit_distance_out[id.xy] = eased_hit(id.xy, (flags & 1u) != 0u ? FAR : 0.0, pace);
            color_out[id.xy] = float4(steady_light(clean, before, eases, beside), 1.0);
            if (smv)
                specular_mv_out[id.xy] = vectors_in.Load(int3(id.xy, 0)).xy;
            return;
        }
    }
#endif
    if (nothing || untold)
    {
        // A clear texel has no surface. Use neutral diffuse albedo and no
        // specular or normal guide, also when these textures were used last frame.
        albedo_out[id.xy] = float4(0.5, 0.5, 0.5, 1.0);
        normal_roughness_out[id.xy] = 0.0;
        specular_out[id.xy] = float4(0.0, 0.0, 0.0, 1.0);
        hit_distance_out[id.xy] = (flags & 1u) != 0u ? FAR : 0.0;
#ifdef PATHS
        if (ours)
            hit_distance_out[id.xy] = FAR;
#endif
        // Nothing reflects there: the sky's own motion.
        if (smv)
            specular_mv_out[id.xy] = vectors_in.Load(int3(id.xy, 0)).xy;
        return;
    }
    alb = float3(valid_sample(alb.x, 0.0), valid_sample(alb.y, 0.0), valid_sample(alb.z, 0.0));
    if (!all(isfinite(t)) || any(t < 0.0))
        t = float4(0.0, 0.0, 8.0 / 255.0, 128.0 / 255.0); // Rough surface, normal near +Z.
    float3 normal = oct24(t);
    float rough = saturate(1.0 - t.x); // Red holds smoothness.
    s = saturate(float3(valid_sample(s.x, 0.0), valid_sample(s.y, 0.0), valid_sample(s.z, 0.0)));
    float3 squared = s * s;
    float3 f0 = squared * (2.0 - squared);
    if (layer.on)
    {
        normal = layer.normal;
        rough = layer.roughness;
        f0 = (float3)layer.f0;
        // Over the sky, the sky's albedo.
        if (clear)
            alb = float3(0.5, 0.5, 0.5);
    }
    float3 specular = environment_brdf(f0, rough * rough, dot(normal, -ray)), mirrors = specular;
    float4 film = 1.0;
    [branch] if ((flags & FILMS) != 0u && !layer.on)
        film = mirrors_at(int2(id.xy));
    bool filmed = rough - film.w > FILM_LEAST;
    float cone = rough * rough, title_rough = rough;
    [branch] if (filmed)
    {
        mirrors = film_mirrors(film.w, rough, albedo_in[id.xy].a, dot(film.xyz, -ray));
        specular = specular * (1.0 - mirrors) + mirrors;
        normal = film.xyz;
        title_rough = film.w;
        cone = film_cone(int2(id.xy), film);
        rough = sqrt(cone);
    }
#ifdef PATHS
    [branch] if (ours && !layer.on)
    {
        // The rays' mirror is that of what lies on top, water or varnish: so much of it is in the picture as the title takes of that, and not of what is below. (Of wet
        // asphalt that would be a tenth of it: the grain of a street in the rain hardly came back into the finished picture, and half of a signal's light was gone.)
        uint idx = index_of(id.xy);
        uint2 over = paths.Load2(FACE_AT + idx * 16u + 8u);
        float top = float((over.y >> 24) & 127u) / 127.0;
        [branch] if ((over.y >> 31) != 0u && (paths_say & 0x1000000u) == 0u)
        {
            uint stuff = paths.Load(STUFF_AT + idx * 4u);
            uint path_film = 0u;
            if ((over.x & 128u) != 0u && (paths.Load(PATH_LOOKS) & 32u) != 0u && ((stuff & 0xfc7f0000u) != 0x4000000u || ((stuff >> 23) & 7u) != (paths.Load(0) & 7u)))
            {
                path_film = paths.Load(LAYER_AT + idx * 4u);
                path_film = (path_film >> 30) != 0u ? path_film : 1u;
            }
            bool swapped = (path_film >> 30) == 1u || (path_film >> 30) == 2u;
            bool velvet = (stuff & 0x400000u) != 0u && ((stuff >> 23) & 7u) == (paths.Load(0) & 7u) && path_film == 0u;
            if (!swapped && !velvet)
            {
                float kind = albedo_in[id.xy].a;
                uint made_of = uint(kind * 255.0 + 0.5) & 31u;
                float film_nov = dot(oct_bits(over.x >> 8), -ray);
                if (made_of == 1u || (made_of >= 13u && made_of <= 17u))
                    mirrors = environment_brdf((float3)(path_film != 0u ? 0.02 : 0.04), top * top, film_nov);
                else if (rough - top > FILM_LEAST)
                    mirrors = film_mirrors(top, rough, kind, film_nov);
            }
        }
        remember_matte(id.xy, dot(normal, -ray), rough, specular);
        as_traced(id.xy, ray, alb, specular, normal, rough);
    }
    bool dots = dot_times > 0.0 && !ours;
#else
    bool dots = dot_times > 0.0;
#endif
    float3 through = let_through(id.xy, layer.on ? view_distance(layer.rz) : with_depth ? linear_depth(raw_depth) : 0.0);
    float dot_away = with_depth ? linear_depth(raw_depth) : FAR;
    // What the pixel's own ray brought, and what is to stand for it. (What is in front of the surface, rain or smoke, the depth does not know: there the
    // picture has less than the ray's light, and stays.)
    bool rays = (flags & 0xc4u) == 0xc4u && !layer.on;
#ifdef PATHS
    rays = rays && !ours;
#endif
    float3 shown = clean, share = mirrors * through, raw = rays ? brought(int2(id.xy)) : (float3)0.0, mirrored = raw;
    float3 rest = 0.0; // the picture's light less the ray's
    float known = 0.0;
    bool calmed = rays && (flags & (normal.z > 0.7 ? 512u : 256u)) != 0u && dot_away > 0.0 && all(raw * share <= (filmed ? 1.3 : 1.1) * clean + 1e-4);
    [branch] if (calmed)
    {
        // (The share is right to some hundredths. Of a ray a hundred times as bright as the wall they would still be a speck.)
        float3 own = raw * share, without = max(clean - own, 0.0);
        rest = max(without - 0.04 * max(own - 4.0 * without, 0.0), 0.1 * without);
        float4 calm = calm_mirrored(int2(id.xy), raw, share, rest, dot_away * view_ray, dot_away, normal, title_rough, cone);
        mirrored = calm.rgb;
        known = calm.a;
        shown = lerp(without, rest, known) + mirrored * share;
    }
    // (Smooth wet ground is not calmed: there each pixel mirrors a place of its own. How far away it is counts only for that, for what is held of calmed ground
    // is never the light it has without the rays, a cat's eye.)
    bool held = dot_away < dot_near;
    [branch] if (dots && !layer.on && normal.z > 0.7 && (held || known > 0.0))
        shown = lerp(shown, max(without_dot(int2(id.xy), shown, known), min(shown, rest * known)), held ? 1.0 : known);
    else if (dots && !layer.on && held && normal.z <= 0.7 && rough > SPECK_ROUGH && !calmed)
        shown = without_specks(int2(id.xy), clean, dot_away * view_ray, dot_away, normal, rough);
    float2 smooth = max(f0.r, max(f0.g, f0.b)) > 0.3 ? NEAR_ROUGH_METAL : NEAR_ROUGH;
    [branch] if (rays && near_mirrors > 0.0 && rough < smooth.y)
    {
        float4 near = with_near_light(int2(id.xy), raw, most_of(share) / max(most_of(shown), 1e-4));
        near.a *= saturate((smooth.y - rough) / (smooth.y - smooth.x));
        // (Never less than what is put there: where the picture had less of the ray than its light, taking all of that away would leave a black or
        // coloured dot.)
        shown = min(max(shown + (near.rgb - mirrored) * (near.a * share), near.rgb * (near.a * share)), 65000.0);
        mirrored = lerp(mirrored, near.rgb, near.a);
    }
    // (Metal keeps most of its own when it is calmed. Of the other calmed ones nothing would be left of what the search finds.)
    float keeps = 1.0 - known * saturate(1.6 - 4.0 * max(share.r, max(share.g, share.b)));
    [branch] if (rays && near_mirrors > 0.0 && keeps > 0.01 && dot_away > 0.0 && dot_away < RIM_FAR && all(raw * share <= (filmed ? 1.3 : 1.1) * clean + 1e-4))
    {
        float4 rim = along_a_rim(int2(id.xy), raw, dot_away, normal, keeps * most_of(share) / max(most_of(shown), 1e-4));
        rim.a *= keeps;
        shown = min(max(shown + (rim.rgb - mirrored) * (rim.a * share), rim.rgb * (rim.a * share)), 65000.0);
    }
#ifdef PATHS
    [branch] if (!ours)
        color_out[id.xy] = float4(shown, 1.0);
    [branch] if (ours && !layer.on)
    {
        uint2 sparks = paths.Load2(SPARKS_AT + index_of(id.xy) * 8u);
        [branch] if (sparks.y != 0u)
            sparks_out[id.xy] = uint2(sparks.x, pack9(unpack9(sparks.y) * share));
    }
#else
    color_out[id.xy] = float4(steady_light(shown, before, eases, beside), 1.0);
#endif
    // Behind a reflecting pane the room's diffuse albedo darkened (beer), so that Ray
    // Reconstruction is less likely to rebuild the room's edges over the reflection.
    if (layer.glass)
    {
        float fresnel = saturate(max(specular.r, max(specular.g, specular.b)));
        alb *= max(1.0 - saturate(fresnel * 1.5 + 0.15 * (1.0 - rough)), 0.35);
    }
    // The picture has the title's haze in it. What that takes of a surface's light goes from the guides
    // too, and they turn to what the sky has: told of black glass where there is next to nothing but
    // haze, Ray Reconstruction took the haze for light on that glass and painted dark panes over it.
    // The relief stays until the haze is more than half of what is seen; then it turns to the eye.
    float3 telling = told_through(through);
    float relief = saturate(2.0 * dot(telling, 1.0 / 3.0));
    float3 facing = lerp(-ray, normal, relief);
    facing = dot(facing, facing) > 1e-4 ? normalize(facing) : normal;
    float3 told_albedo = lerp((float3)0.5, alb, telling), told_specular = specular * telling, told_normal = relief < 1.0 ? facing : normal;
    float told_rough = lerp(1.0, rough, relief);
#ifdef PATHS
    Beside beside = beside_a_glow(int2(id.xy), ray, false);
#endif
    [branch] if (beside.share > 0.0)
    {
        told_albedo = lerp(told_albedo, beside.albedo, beside.share);
        // (Of water or glass in front of it the rest is the pane's.)
        [branch] if (!layer.on)
        {
            float3 between = lerp(told_normal, beside.normal, beside.share);
            told_normal = dot(between, between) > 1e-4 ? normalize(between) : told_normal;
            told_rough = lerp(told_rough, beside.rough, beside.share);
            told_specular = lerp(told_specular, beside.specular, beside.share);
            rough = lerp(rough, beside.rough, beside.share);
        }
    }
    tell(id.xy, told_albedo, marked, told_specular, told_normal, told_rough, pace, ray);

    // The hit distance (after rickestrickster/larp's `DLSSD.SpecularHitDistance` fill, GPL-3.0) and,
    // with it, the mean the specular motion vectors take unfaded. A layer takes its own rays' distance,
    // faded in from roughness 0.48 to 0.36. The snapshot's fill by `LARP_RR_HIT_FILTER`:
    //   0 = bilateral3 (default): 3x3 center-weighted linear filter stopped on BOTH depth (<= max(4%, 0.08 m))
    //       and oct24 normal similarity (dot >= 0.90), rough < 0.85. Sky/far reflection misses
    //       (`abs(raw) >= 9999.0`) map to `max_hit` (`min(far_plane, 1000.0)` or `1000.0` when
    //       `far_plane <= 1.0` / infinite reverse-Z) rather than falling back to `0.0 m`.
    //   1 = nearest: single active-guide sample, rough < 0.85, mapping `abs(raw) >= 9999.0` to `max_hit`.
    //   2 = legacy: prior 5x5 depth-only harmonic mean with rough < 0.48 -> 64.0 m: rough
    //       surfaces (roughness 0.48 and up) hold a steady 64 m, so wide stochastic rays shimmer no
    //       history away; glossy ones take the mean of the snapshot around them, neighbours on another
    //       depth left out (a linear-depth step over 4 %), faded in alike.
    // With bit 6 the snapshot's numbers are mirror depths, turned into distances as they are read.
    uint filter_mode = (flags >> 3u) & 3u;
    float max_hit = (isfinite(far_plane) && far_plane > 1.0) ? min(far_plane, 1000.0) : 1000.0;
    float hit = (filter_mode == 2u) ? 64.0 : 0.0;
    float mv_hit = 0.0;
    float zc = with_depth ? linear_depth(raw_depth) : 0.0;
    [branch] if (layer.on)
    {
        float d = layer_distance(int2(id.xy), layer.glass, normal);
        if (d > 0.0)
        {
            hit = lerp(64.0, clamp(d, 0.12, 64.0), saturate((0.48 - rough) / 0.12));
            mv_hit = d;
        }
        zc = view_distance(layer.rz);
    }
#ifdef PATHS
    else if (ours)
    {
        hit = path_distance(id.xy);
        mv_hit = hit;
    }
#endif
    else if ((flags & 1u) != 0u && hit_width > 0u && hit_height > 0u)
    {
        int2 hit_max = int2(int(hit_width) - 1, int(hit_height) - 1);
        int2 full_max = int2(int(width) - 1, int(height) - 1);
        float2 uv = (float2(id.xy) + 0.5) / float2(width, height);
        int2 hc = clamp(int2(floor(uv * float2(hit_width, hit_height))), int2(0, 0), hit_max);
        float eps = zc > 0.0 ? max(zc * 0.04, 0.08) : 1e9;
        if (filter_mode == 2u)
        {
            if (rough < 0.48 || smv)
            {
                float inv_sum = 0.0;
                float w_sum = 0.0;
                [unroll] for (int dy = -2; dy <= 2; ++dy)
                {
                    [unroll] for (int dx = -2; dx <= 2; ++dx)
                    {
                        int2 q = clamp(hc + int2(dx, dy), int2(0, 0), hit_max);
                        float raw = hit_in.Load(int3(q, 0)).x;
                        float d = abs(raw);
                        if (!isfinite(raw) || d <= 0.001)
                            continue;
                        float w = (dx == 0 && dy == 0) ? 3.0 : 1.0 / (1.0 + 0.5 * float(dx * dx + dy * dy));
                        bool tested = with_depth && zc > 0.0 && (dx != 0 || dy != 0);
                        [branch] if (tested || mirror)
                        {
                            int2 dq = clamp(int2(((2u * uint2(q) + 1u) * uint2(width, height) - 1u) / (2u * uint2(hit_width, hit_height))), int2(0, 0), full_max);
                            float zq = with_depth ? linear_depth(depth_in.Load(int3(dq, 0))) : 0.0;
                            if (tested && (zq <= 0.0 || abs(zq - zc) > eps))
                                continue;
                            [branch] if (mirror)
                            {
                                d = mirror_distance(d, zq);
                                if (!(d > 1e-3))
                                    continue;
                            }
                        }
                        inv_sum += w / clamp(d, 0.12, 64.0);
                        w_sum += w;
                    }
                }
                if (inv_sum > 0.0)
                {
                    float mean = clamp(w_sum / inv_sum, 0.12, 64.0);
                    if (rough < 0.48)
                        hit = lerp(64.0, mean, saturate((0.48 - rough) / 0.12));
                    mv_hit = mean >= 63.9 ? FAR : mean;
                }
            }
        }
        else if (rough < 0.85 || smv)
        {
            if (filter_mode == 1u)
            {
                float raw = hit_in.Load(int3(hc, 0)).x;
                float d = abs(raw);
                if (isfinite(raw) && d > 0.001)
                {
                    [branch] if (mirror)
                        d = mirror_distance(d, zc);
                    if (d > 0.001)
                    {
                        float got = (d >= 9999.0) ? max_hit : clamp(d, 0.05, max_hit);
                        if (rough < 0.85)
                            hit = got;
                        mv_hit = got >= 63.9 ? FAR : got;
                    }
                }
            }
            else
            {
                float d_sum = 0.0;
                float w_sum = 0.0;
                bool center_miss = false;
                uint miss_count = 0u;
                [unroll] for (int dy = -1; dy <= 1; ++dy)
                {
                    [unroll] for (int dx = -1; dx <= 1; ++dx)
                    {
                        int2 q = hc + int2(dx, dy);
                        if (q.x < 0 || q.y < 0 || q.x > hit_max.x || q.y > hit_max.y)
                            continue;
                        float raw = hit_in.Load(int3(q, 0)).x;
                        float d = abs(raw);
                        if (!isfinite(raw) || d <= 0.001)
                            continue;
                        if (dx != 0 || dy != 0)
                        {
                            int2 dq = clamp(int2(((2u * uint2(q) + 1u) * uint2(width, height) - 1u) / (2u * uint2(hit_width, hit_height))), int2(0, 0), full_max);
                            if (with_depth && zc > 0.0)
                            {
                                float zq = linear_depth(depth_in.Load(int3(dq, 0)));
                                if (zq <= 0.0 || abs(zq - zc) > eps)
                                    continue;
                            }
                            float4 tq = normals_in.Load(int3(dq, 0));
                            if (!all(isfinite(tq)) || any(tq < 0.0))
                                continue;
                            if (!any(tq) && !any(albedo_in.Load(int3(dq, 0)).rgb) && !any(specular_in.Load(int3(dq, 0)).rgb))
                                continue;
                            // (What mirrors there, as at the pixel itself: a film is turned otherwise than the stones below it.)
                            if (dot(normal, mirrors_at(dq).xyz) < 0.90)
                                continue;
                            [branch] if (mirror)
                            {
                                float zq = with_depth ? linear_depth(depth_in.Load(int3(dq, 0))) : 0.0;
                                d = mirror_distance(d, zq);
                                if (!(d > 1e-3))
                                    continue;
                            }
                        }
                        else if (mirror)
                        {
                            d = mirror_distance(d, zc);
                            if (!(d > 1e-3))
                                continue;
                        }
                        // Keep sky misses out of the valid-hit average so real reflection hits
                        // near a sky silhouette are never smeared toward max_hit; output max_hit
                        // when the center ray missed to sky or when all surface-matched taps missed.
                        if (d >= 9999.0)
                        {
                            if (dx == 0 && dy == 0)
                                center_miss = true;
                            miss_count += 1u;
                            continue;
                        }
                        float w = (dx == 0 && dy == 0) ? 4.0 : ((dx == 0 || dy == 0) ? 2.0 : 1.0);
                        d_sum += w * clamp(d, 0.05, max_hit);
                        w_sum += w;
                    }
                }
                float got = 0.0;
                if (center_miss)
                    got = max_hit;
                else if (w_sum > 0.0)
                    got = clamp(d_sum / w_sum, 0.05, max_hit);
                else if (miss_count > 0u)
                    got = max_hit;
                if (got > 0.0)
                {
                    if (rough < 0.85)
                        hit = got;
                    mv_hit = got >= 63.9 ? FAR : got;
                }
            }
        }
    }
    hit_distance_out[id.xy] = eased_hit(id.xy, hit, pace);
    // The specular motion vectors take the mean unfaded (FAR beyond 64 m or unknown).
    [branch] if (smv)
        specular_mv_out[id.xy] = specular_motion(int2(id.xy), zc, view_ray, normal, layer.on, rough, mv_hit > 0.0 ? mv_hit : FAR);
}

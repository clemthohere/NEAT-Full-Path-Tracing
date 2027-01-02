// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// Runs on the root signatures of indirect_diffuse_lighting:CS_FinalGather.
// They hand its view and its surfaces to the tracer.
// GATHER_B: 940c2635dc1312f4, else 2dc364df5d3278b8.
#include "shared.hlsli"
cbuffer UserData : register(b0, space0) { uint4 ud[2]; };
cbuffer CbMain : register(b128, space1) { uint4 cbMain_d[32]; };
cbuffer CbTile : register(b129, space1) { uint4 cbTile_d[181]; };
cbuffer CbCam : register(b130, space1) { uint4 cbCam_d[13]; };
ByteAddressBuffer camBuf : register(t128, space1);
ByteAddressBuffer expBuf : register(t131, space1);
ByteAddressBuffer frameBuf : register(t129, space1);
ByteAddressBuffer placeBuf : register(t130, space1);
ByteAddressBuffer lists : register(t252, space1);
#ifdef GATHER_B
Texture2D<float4> depthTex : register(t4, space2);
Texture2D<float4> altDepthTex : register(t6, space2);
Texture2D<float4> normalTex : register(t12, space2);
Texture2D<float4> bentTex : register(t16, space2);
#else
Texture2D<float4> depthTex : register(t3, space2);
Texture2D<float4> altDepthTex : register(t5, space2);
Texture2D<float4> normalTex : register(t6, space2);
Texture2D<float4> bentTex : register(t11, space2);
#endif
RWByteAddressBuffer worldBytes : register(u247, space1);
#include "bounds.hlsli"

uint srvBias(uint i) { return ((ud[1].w >> (i << 1)) & 3u) << 2; }
float3 decodeOct24(float3 rgb)
{
    uint3 n8 = uint3(255.0 * rgb);
    uint n24 = n8.x | (n8.y << 8) | (n8.z << 16);
    float2 e = 0.000488400517 * float2(n24 & 4095u, (n24 >> 12) & 4095u) - 1.0;
    float nz = 1.0 - abs(e.x) - abs(e.y), t = saturate(-nz);
    float2 xy = e + float2(e.x >= 0.0 ? -t : t, e.y >= 0.0 ? -t : t);
    return normalize(float3(xy, nz));
}
void view(out float4 c8, out float4 c24, out float3 c40, out float4 c68)
{
    uint b = srvBias(0);
    c8 = asfloat(camBuf.Load4(b + 8)); c24 = asfloat(camBuf.Load4(b + 24));
    c40 = asfloat(camBuf.Load3(b + 40)); c68 = asfloat(camBuf.Load4(b + 68));
}
// Linear depth of output pixel "pix", as the title computes it.
float linearDepth(uint2 pix, float4 c8, float4 c68)
{
    float own = depthTex.Load(int3(pix, 0)).x;
    if (own == 0.0) return 0.0;
    float2 uv = saturate((float2(pix) + 0.5) * asfloat(cbMain_d[1].zw));
    uint2 full = uint2(c68.xy * uv);
    float d = (cbMain_d[20].y & 1u) ? abs(altDepthTex.Load(int3(full, 0)).x) : all(full == pix) ? own : depthTex.Load(int3(full, 0)).x;
    return c8.x / ((c8.y + 1.0) - d);
}

[numthreads(1, 1, 1)]
void begin()
{
    uint tick = world.Load(4) == MAGIC ? world.Load(0) + 1u : 1u;
    if (tick == 0u) tick = 2u;
    float2 size = asfloat(cbMain_d[1].xy);
    uint2 full = uint2(size + 0.5), last = world.Load2(16);
    // A picture of another size: nothing kept for its pixels is the last frame's any more. The clock never goes back: the light
    // cache's cells keep the frame they were asked for last, and with that ahead of the clock they got no new light.
    if (any(last != full)) tick += 16u;
    world.Store2(0, uint2(tick, MAGIC));
    world.Store2(16, full);
    float4 c8, c24, c68; float3 c40;
    view(c8, c24, c40, c68);
    float exposure = asfloat(expBuf.Load(srvBias(3) + 4));
    uint a = OFF_CAM + (tick & 1u) * 96u;
    world.Store4(a, uint4(asuint(float3(c8.z, c24.y, c40.x)), asuint(exposure)));
    world.Store4(a + 16, uint4(asuint(float3(c8.w, c24.z, c40.y)), 0));
    world.Store4(a + 32, uint4(asuint(float3(c24.x, c24.w, c40.z)), 0));
    world.Store4(a + 48, uint4(asuint(-asfloat(cbCam_d[12].xyz)), 0));
    world.Store(28, asuint(exposure));
    world.Store4(896, uint4(world.Load(808), world.Load2(800), 0));
    world.Store(808, 0);
    MARK(1u)
    // The title does not go over its lamps in every frame: what was taken out
    // of them ("lampsKnown") holds for this one only.
    world.Store(OFF_PATH + 388u, world.Load(OFF_PATH + 396u));
    world.Store(OFF_PATH + 396u, 0u);
    world.Store(OFF_PATH + 636u, 0u); // tiles that show a bulb
    world.Store(OFF_PATH + 512u, 0u);
    world.Store(OFF_PATH + 596u, 0u);
    world.Store3(OFF_PATH + 528u, world.Load3(OFF_PATH + 516u)); // the haze, for the log
    world.Store3(OFF_PATH + 516u, 0u);
    world.Store2(OFF_PATH + 548u, world.Load2(OFF_PATH + 540u)); // what is woven, and velvet
    world.Store2(OFF_PATH + 540u, 0u);
    world.Store2(OFF_PATH + 560u, uint2(0u, world.Load(OFF_PATH + 560u))); // what lets light through
    uint3 leaves = world.Load3(OFF_LEAVES);
    float thin = asfloat(leaves.z);
    if (!(thin > 0.0 && thin <= 1.0)) thin = 0.0;
    if (leaves.y > 500u) thin = lerp(float(leaves.x) / (63.0 * float(leaves.y)), thin, thin > 0.0 ? 0.95 : 0.0);
    world.Store3(OFF_LEAVES, uint3(0u, 0u, asuint(thin)));
    world.Store4(1008, uint4(cbMain_d[14].x, cbMain_d[14].w, cbMain_d[14].z, cbMain_d[13].w));
}

// The title's last gather darkens all light from around near the ground where a mask of the world says so. Its pictures by their numbers and the rule's own numbers,
// as they are in this frame ("cover", trace.hlsl).
uint numberOf(uint entry) { return lists.Load((ud[1].x >> 5u << 2u) + entry * 4u) & 0xfffffffu; }
void noteCover()
{
    uint f = srvBias(1), p = srvBias(2);
    world.Store4(OFF_COVER, uint4(world.Load(0), numberOf(52u), numberOf(107u), numberOf(58u)));
    world.Store4(OFF_COVER + 16u, frameBuf.Load4(f + 1944u));
    world.Store4(OFF_COVER + 32u, uint4(frameBuf.Load3(f + 1960u), frameBuf.Load(f + 1988u)));
    world.Store3(OFF_COVER + 48u, frameBuf.Load3(f + 1972u));
    world.Store4(OFF_COVER + 64u, uint4(placeBuf.Load2(p + 1760u), placeBuf.Load2(p + 1772u)));
    world.Store4(OFF_COVER + 80u, uint4(placeBuf.Load(p + 1744u), placeBuf.Load(p + 1756u), 0u, 0u));
}

// Every pixel of the picture, with what the fourth channel holds.
// (Read-before-write micro-opts from Tequila v2.0.0 f6b5aa27.)
[numthreads(8, 8, 1)]
void gbufferFull(uint3 id : SV_DispatchThreadID)
{
    if (all(id.xy == 0u)) noteCover();
    uint2 f = world.Load2(16);
    if (any(id.xy >= f.xy) || f.x * f.y > PIXELS) return;
    float4 c8 = asfloat(camBuf.Load4(srvBias(0) + 8)), c68 = asfloat(camBuf.Load4(srvBias(0) + 68));
    float z = linearDepth(id.xy, c8, c68);
    float4 t = normalTex.Load(int3(id.xy, 0));
    uint at = OFF_FG + (id.y * f.x + id.x) * 16u;
    uint w2 = uint(saturate(t.w) * 255.0 + 0.5);
    uint n = z > 0.0 ? packNormal(decodeOct24(t.xyz)) : 0u;
    // How open the place is: "wideCone" kept it before it changed it (read before writing OFF_FG).
    if ((world.Load(OFF_PATH + 392u) & 4u) == 0u)
    {
        uint3 c = uint3(saturate(bentTex.Load(int3(id.xy, 0)).xyz) * 255.0 + 0.5);
        world.Store4(at, uint4(asuint(z), n, w2, c.x | c.y << 8 | c.z << 16));
    }
    else
    {
        world.Store3(at, uint3(asuint(z), n, w2));
    }
}

#ifdef PAINT
// Car paint and wet things have two surfaces: the normals' picture is of what
// lies under (its last channel: 7 bits of roughness), "layer" of the varnish,
// the water or the sheen of cloth on it. The title marks them with 8, and says
// with 16 and 32 which of them it is: 0 the thing itself (water is the other then:
// "secondLayer"), 1 the sheen, 2 the varnish, 3 the water.
#ifdef GATHER_B
Texture2D<uint4> kinds : register(t20, space2);
Texture2D<float4> layer : register(t22, space2);
#else
Texture2D<uint4> kinds : register(t14, space2);
Texture2D<float4> layer : register(t16, space2);
#endif
[numthreads(8, 8, 1)]
void paint(uint3 id : SV_DispatchThreadID)
{
    uint2 f = world.Load2(16);
    if (any(id.xy >= f.xy) || f.x * f.y > PIXELS) return;
    uint said = kinds.Load(int3(id.xy, 0)).y;
    if ((said & 8u) == 0u) return;
    float4 t = layer.Load(int3(id.xy, 0));
    uint3 n = uint3(255.0 * t.xyz + 0.5);
    uint index = id.y * f.x + id.x, at = OFF_FG + index * 16u + 8u;
    uint2 v = world.Load2(at);
    // Whether water is one of the two, and OFF_DYE says of the other what fits. (A pixel whose dice fell otherwise there, by a rounding, has nothing in it.)
    uint which = (said >> 4) & 3u, other = 0u;
    bool hair = isHair(world.Load(stuffAt(index)), world.Load(0));
    if (!hair) other = world.Load(OFF_DYE + index * 4u) >> 30;
    if (which == 3u && (other == 1u || other == 2u)) { world.Store(OFF_DYE + index * 4u, 0u); other = 0u; }
    bool water = which == 3u || (which == 0u && (other == 1u || other == 2u));
    v.x = (v.x & 127u) | (water ? 128u : 0u) | n.x << 8 | n.y << 16 | n.z << 24;
    v.y = (v.y & 0xffffffu) | uint(saturate(t.w) * 127.0 + 0.5) << 24 | 0x80000000u;
    world.Store2(at, v);
    if (all((id.xy & 7u) == 3u))
    {
        world.InterlockedAdd(OFF_PATH + 512u, 1u);
        if (water && other) world.InterlockedAdd(OFF_PATH + 596u, other == 3u ? 65536u : 1u);
    }
}
#endif

#ifdef CLOTH
// What the title's own gather goes by for light that comes through cloth of its kind 19, for "throughCloth".
ByteAddressBuffer envBuf : register(t130, space1);
ByteAddressBuffer softBuf : register(t2, space2);
[numthreads(1, 1, 1)]
void cloth()
{
    uint from = ((ud[1].w >> 26) & 3u) << 2;
    [unroll] for (uint i = 0; i < 2u; i++)
    {
        uint at = from + envBuf.Load(srvBias(2) + 1504u + 4u * i) * 48u;
        world.Store4(OFF_CLOTH + 32u * i, uint4(asuint(asfloat(softBuf.Load3(at + 16u)) * 0.001), 0u));
        world.Store4(OFF_CLOTH + 32u * i + 16u, uint4(softBuf.Load3(at + 36u), 0u));
    }
}
#endif

// What the last picture shows, clean: the light that the path traced mirrors and ways of the next frame take from it (`shownThen` of paths/path.hlsl) is
// what Ray Reconstruction made of the picture, not the one ray for each pixel that it was given. `remember` of rr_decode.hlsl has left that there, with how
// far away each pixel is; here only the light is put over it. And the whole picture, as large as it was made, for mirrors. (src/render/shown.rs)

cbuffer Constants : register(b0)
{
    uint2 size;  // of the picture before it is made larger, the one the light is kept for
    uint2 whole; // of the finished one
    uint at;     // where the first is kept in the light's buffer: SHOWN_AT
    uint sharp;  // where the second is; 0: it is not
};
// The finished picture, before it is sharpened.
Texture2D<float4> made : register(t0);
SamplerState even : register(s0);
RWByteAddressBuffer paths : register(u0);

// As `pack9` of rr_decode.hlsl does.
uint pack9(float3 c)
{
    float m = max(1.52587891e-05, max(c.x, max(c.y, c.z)));
    float b = asfloat((asuint(m) + 125845504u) & 2139095040u);
    return ((asuint(b) << 4) + 268435456u) | (asuint(b + c.z) << 18) | ((asuint(b + c.y) & 511u) << 9) | (asuint(b + c.x) & 511u);
}
// (No light is less than none, and what is no number is none.)
uint packed(float3 light)
{
    return pack9(all(abs(light) < 1e6) ? clamp(light, 0.0, 65000.0) : (float3)0.0);
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    uint tick = paths.Load(0);
    // (Of this very frame, or it is left as it is.)
    if (any(id.xy >= size) || any(paths.Load3(at + 80u) != uint3(size, tick)))
        return;
    // The frame's camera looks a part of a pixel past the picture's middle, another one in each frame, which the finished picture does not: its way through the
    // middle is not square to its two sides then. That far beside itself a pixel is found there.
    float3 x = asfloat(paths.Load3(at)), y = asfloat(paths.Load3(at + 16u)), z = asfloat(paths.Load3(at + 32u));
    float2 beside = float2(dot(z, x) / dot(x, x), dot(z, y) / dot(y, y));
    if (!all(abs(beside) * float2(size) < 2.0))
        beside = 0.0;
    if (all(id.xy == 0u))
        paths.Store4(at + 64u, uint4(sharp != 0u ? whole.x | whole.y << 16 : 0u, tick, asuint(beside)));
    // (In a picture twice as large each way that is among four of its pixels.)
    float2 uv = (float2(id.xy) + 0.5) / float2(size) + beside * float2(0.5, -0.5);
    paths.Store(at + 96u + (id.y * size.x + id.x) * 8u, packed(made.SampleLevel(even, uv, 0.0).rgb));
    [branch] if (sharp != 0u)
    {
        uint2 from = (id.xy * whole + size - 1u) / size, to = ((id.xy + 1u) * whole + size - 1u) / size;
        [loop] for (uint row = from.y; row < to.y; ++row)
            [loop] for (uint column = from.x; column < to.x; ++column)
                paths.Store(sharp + (row * whole.x + column) * 4u, packed(made[uint2(column, row)].rgb));
    }
}

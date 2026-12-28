// From VIPT 0.3.4 by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later.
// Changed for NEAT: this file is new and stands on its rays and on how it reads the title's records.
// What glass leaves of the light that goes through it. The rays go through panes as if they were not there ("solid"), but note that
// one was on their way ("gPane"). Only then are they gone through once more, by themselves: each takes what its two faces send back,
// and lets the rest through in its colour. Where there is no glass none of this costs anything.
//  - How dense a pane is is what the title has it by: the alpha of its picture and of its corners. It is taken for a colour of the glass
//    as far as it is thin, and for paint or dirt that sends half of the light back as far as it is dense. (The title's own programs for glass
//    are not known here: they have more to them.) A picture that is dense all over does not say how dense the glass is, for the title draws
//    what is behind that: such a pane has a little of its colour.
//  - Vehicles' pictures are masks for paint, their corners' alpha a number: their panes are all alike.
//  - A pane counts from where it is drawn: from its front, or from both sides if it has two. So does it for the sun and the lamps.
//  - What bends light bends none here: it goes straight on.
#define PANE_ONE 0.03   // sheets no farther apart than this are the sides of one pane
#define PANE_MOST 4u    // more panes than so many on one way do not count
#define PANE_F0 0.04
#define PANE_CAR 0.7    // what a vehicle's leaves, but for its faces
#define PANE_DENSE 0.95 // from this alpha all over a picture says nothing
#define PANE_FAINT 0.25 // how dense glass of such a picture is taken for

// What one face of glass sends back at this angle (a cosine), and what a sheet lets through with all that goes to and fro in it.
float paneFace(float c) { float x = 1.0 - saturate(c), x2 = x * x; return PANE_F0 + (1.0 - PANE_F0) * (x2 * x2 * x); }
float paneThrough(float c) { float f = paneFace(c); return (1.0 - f) / (1.0 + f); }
// What the glass itself leaves at a place.
float3 paneColour(uint record, uint4 head, uint prim, float2 bary)
{
    uint family = head.x & 7u, slot = viewOf(recordWord(record, 52));
    if (family == 1u) return 1.0;
    if (family == 2u) return PANE_CAR;
    uint2 vb = bytesOf(recordWord(record, 16), IS_VERTICES);
    if (slot == 0u || vb.x == NO_BYTES || !isFlat(slot, IS_CUT)) return 1.0;
    gVb = vb.x; gVs = vb.y; gV = corners(head, prim); gW3 = float3(1.0 - bary.x - bary.y, bary);
    Texture2D<float4> t = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
    float2 size, uv = coordinates(12u).at; float mips;
    t.GetDimensions(0, size.x, size.y, mips);
    if (size.x < 1.0) return 1.0;
    if (family == 3u) { float4 xform = asfloat(recordWord4(record, 68)); uv = uv * xform.xy + xform.zw; }
    float4 here = t.SampleLevel(wrapLinear, uv, min(2.0, mips - 1.0)), all_ = t.SampleLevel(wrapLinear, 0.5, mips - 1.0);
    float dense = all_.w > PANE_DENSE ? PANE_FAINT : here.w;
    ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(gVb)];
    if ((b.Load(4u + gVs) >> 7) & 0x1fffffcu)
    {
        dense *= vertexColour(4u).w;
        uint palette = recordWord(record, 60) & 0x7ffffffu;
        if (palette) here.rgb *= paletteTint(palette, uint(clamp(f16tof32(recordWord(record, 112) & 65535u), 0.0, 65535.0)), paletteIndex(16u));
    }
    dense = saturate(dense);
    float3 left = lerp(1.0, saturate(here.rgb) * (1.0 - 0.5 * dense), dense);
    return all(isfinite(left)) ? left : 1.0;
}
static bool gLearns = false; // what panes there are is learned from these rays (suns.hlsli)
// What is left of the light on the way asked for last ("clear", which it got through, or "beyond"), by the panes on it.
float3 panes()
{
    if (!gPane) return 1.0;
    gPane = false;
    // (Which comes first is chance, and one may come twice: what lies in one place is one pane, and the darker of its sides counts.)
    float at[PANE_MOST];
    float3 left[PANE_MOST], all_ = 1.0;
    uint k;
    [unroll] for (k = 0u; k < PANE_MOST; k++) { at[k] = -1.0; left[k] = 1.0; }
    QUERY(RAY_FLAG_CULL_BACK_FACING_TRIANGLES | RAY_FLAG_CULL_OPAQUE) q;
    [loop] for (uint which = 0u; which < 2u; which++)
    {
        RayDesc w = { gWay.o, which ? gWay.tmin : farFrom(gWay.o, gWay.d, gWay.tmin), gWay.d, gWay.tmax };
        if (which ? !isNear(gWay.o) : !(w.TMin < w.TMax)) continue;
        if (which) q.TraceRayInline(scene1, RAY_FLAG_NONE, gWay.sees, w);
        else q.TraceRayInline(scene, RAY_FLAG_NONE, gWay.sees, w);
        uint n = 0u;
        while (q.Proceed())
        {
            if (++n > 96u) { q.Abort(); break; }
            if (q.CandidateType() != CANDIDATE_NON_OPAQUE_TRIANGLE) continue;
            uint record = ((q.CandidateInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CandidateGeometryIndex()) * 116u, prim = q.CandidatePrimitiveIndex();
            uint4 head = recordWord4(record, 0);
            if (!isPane(head.x)) continue;
            float t = q.CandidateTriangleRayT(), stretch;
            float3 facing = facingOf(which, q.CandidateInstanceIndex(), q.CandidateGeometryIndex(), prim, (float3x3)q.CandidateObjectToWorld3x4(), stretch);
            float c = stretch > 0.0 ? abs(dot(facing, gWay.d)) : 0.7;
            float3 its = paneColour(record, head, prim, q.CandidateTriangleBarycentrics()) * paneThrough(c), p = gWay.o + gWay.d * t;
            if (gLearns && which && stretch > 0.0 && (head.x & 7u) == 0u && isNear(p) && sunHigh() && dot(facing, asfloat(world.Load3(48))) > 0.03
                && dot(facing, gWay.d) < 0.0 && mirrorBig(stretch * madeArea(recordWord(record, 16), corners(head, prim))))
                mirrorSeen(p, facing, (head.x >> 22) | MIRROR_CLEAR, true, PANE_F0, 0.03, hash32(asuint(t) ^ gTick));
            bool done = false;
            [unroll] for (k = 0u; k < PANE_MOST; k++)
            {
                bool same = at[k] >= 0.0 && abs(at[k] - t) * max(c, 0.2) < PANE_ONE, room = at[k] < 0.0;
                if (done || !(same || room)) continue;
                left[k] = min(left[k], its); done = true;
                if (room) at[k] = t;
            }
        }
    }
    [unroll] for (k = 0u; k < PANE_MOST; k++) all_ *= left[k];
    return all_;
}

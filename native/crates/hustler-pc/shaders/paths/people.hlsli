// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
// How light goes through people: through skin where it is thin, and along the threads of hair. Written from what is published, nothing is copied:
//  - skin: Christensen and Burley 2015 ("Approximate Reflectance Profiles for Efficient Subsurface Scattering"), with what Jensen and others 2001
//    ("A Practical Model for Subsurface Light Transport", table of measured media, "skin1") measured on an arm;
//  - hair: the lobes of Marschner and others 2003 ("Light Scattering from Human Hair Fibers") as Karis 2016 fitted them to d'Eon and others 2011
//    ("Physically Based Hair Shading in Unreal", SIGGRAPH course "Physically Based Shading in Theory and Practice");
//  - the colour of one hair by that of all of them, and which of it the engine's colour is: Chiang and others 2016 ("A Practical and Controllable Hair and
//    Fur Model for Production Path Tracing"), the fit for hairs as rough around as .3;
//  - many hairs behind each other: the forward part of Zinke and others 2008 ("Dual Scattering Approximation for Fast Multiple Scattering in Hair").

// ---------------------------------------------------------------------- skin
// Light that falls on one side of skin so and so thick (metres), and how much of it leaves on the other: the profile of what leaves around the place
// where it came in, added up from there on where it has gone that far. Jensen's skin lets light go 3.67, 1.37 and 0.68 mm on the average (1 / sqrt(3 a
// (a + s)), a what is taken and s what is scattered in a millimetre); by its colour (0.44, 0.22, 0.13) that is these lengths of the profile. Red goes
// farthest: 3 mm of an ear let 30, 6 and 0.4 hundredths through, 1 cm of a finger 3, 0 and 0.
// The title multiplies it with the colour of the skin that is seen: nothing of that is in here.
#define SKIN_LENGTH float3(0.00104, 0.00039, 0.000186)
#define SKIN_LEAST 0.001 // nobody is thinner than this
#define SKIN_MOST 0.016  // behind so much nothing is left that would be seen
float3 fleshLets(float thick)
{
    float3 e = exp(-max(thick, SKIN_LEAST) / (3.0 * SKIN_LENGTH));
    return 0.25 * e * (e * e + 3.0);
}

// ---------------------------------------------------------------------- hair
#define HAIR_MIRRORS 0.0465 // what the face of a hair mirrors straight on, which bends light by 1.55: the title has the same number
#define HAIR_TILT 0.035  // the scales of a hair stand off from it, open towards its tip (radians)
// How many hairs light passes on a metre through combed hair, about: a hundred thousand of 0.07 mm and 20 cm over a head make some ten in a centimetre,
// but in locks, with gaps between them that much of the light goes by. With so many the light that comes through a head's hair falls off from its outline inwards as it does through heads of
// strands that were followed one by one, whatever a shell around them is like ("hairSeen", people.hlsl).
#define HAIR_NEW (LEVEL == 5u) // "path_order 16896": hair's new colours, all the rest of it is as with 25088
#define HAIR_DENSE (HAIR_NEW ? 400.0 : 200.0)
#define SHELLS_ALONE (LEVEL < 2u) // "path_order 8192": hair on a way by the shells of the rays' scene alone, as it was up to 0.17.2, to compare
float hairFresnel(float c)
{
    float a = 1.0 - saturate(c), b = a * a;
    return HAIR_MIRRORS + (1.0 - HAIR_MIRRORS) * b * b * a;
}
float bell(float wide, float x) { return 0.398942280 / wide * exp(-0.5 * x * x / (wide * wide)); }
// The title's colour of hair, without noughts: that of many hairs together, as an artist paints it.
float3 hairDye(float3 colour) { return clamp(colour, 0.004, 0.95); }
// One hair by itself is much clearer, for light goes through many before it comes back: black hair of .02 is made of threads that are brown against a lamp, .17. In the lobes below it stands for
// light that crossed the hair twice.
float3 hairOwn(float3 dye) { float3 l = log(dye); return HAIR_NEW ? exp(-0.1154 * l * l) : dye; }
// What goes straight on through hair, beside what one hair lets through, held against heads of strands whose light was followed hair by hair: more than all of it in dark hair, for light also comes on
// by two or three threads. The title multiplies it with the hair's colour, which it has already: that is taken out.
float3 hairGoes(float3 dye) { return (HAIR_NEW ? 1.45 - 0.85 * hairOwn(dye) : 1.0 - dye) / dye; }
// And what hair mirrors of the light from all around, held against the same heads: what one thread mirrors falls on others. Dark ones swallow it, light ones send it on.
float3 hairWhite(float3 dye) { return HAIR_NEW ? 0.35 + sqrt(dye) : 1.0; }
// What a hair sends on of light straight ahead, through itself: not what goes around it. "d": the cosine of half the angle between the ways along the
// hair, "azimuth" the cosine of that around it (-1: straight ahead).
float3 hairLets(float3 dye, float d, float azimuth)
{
    float bends = 1.19 / d + 0.36 * d, a = 1.0 / bends;
    float h = saturate((1.0 + a * (0.6 - 0.8 * azimuth)) * sqrt(saturate(0.5 + 0.5 * azimuth))), left = 1.0 - hairFresnel(d * sqrt(1.0 - h * h));
    return left * left * pow(dye, sqrt(max(1.0 - h * h * a * a, 0.0)) / (2.0 * d));
}
// How light goes past a hair that runs along "t": the sines of both ways along it, the cosine of half the angle between those, and that around it.
struct Strand { float si, sr, d, azimuth; };
Strand strand(float3 l, float3 v, float3 t)
{
    Strand o;
    o.si = clamp(dot(t, l), -0.9995, 0.9995); o.sr = clamp(dot(t, v), -0.9995, 0.9995);
    float ci = sqrt(1.0 - o.si * o.si), cr = sqrt(1.0 - o.sr * o.sr);
    o.d = max(sqrt(saturate(0.5 * (1.0 + ci * cr + o.si * o.sr))), 0.05);
    o.azimuth = clamp((dot(l, v) - o.si * o.sr) / (ci * cr), -1.0, 1.0);
    return o;
}
// What a hair sends to the eye for each steradian, of light that comes with a strength of 1 across its way (no cosine of any surface). Around the whole
// hair each lobe has as much as goes into it: all together, a white hair gives back what it gets, within some hundredths. "sure": how surely "t" runs
// towards its tip; "wide": the lamp's size, as a sine.
//  - to the front: "mirror", by its outer face, as if that mirrored all, for the title multiplies this with how much it does; and what went in and comes
//    back from its inner side, in its colour;
//  - "hairThrough": straight through it, seen when the light stands behind.
float hairWide(float rough) { return clamp(rough * rough, 0.01, 1.0); }
float3 hairFront(Strand h, float sure, float rough, float3 dye, float wide, out float mirror)
{
    float w = hairWide(rough), w2 = 0.25 * wide * wide, sum = h.si + h.sr, tilt = HAIR_TILT * sure, inner = hairFresnel(0.5 * h.d), once = 1.0 - inner;
    mirror = bell(sqrt(w * w + w2), sum + 2.0 * tilt) * 0.25 * sqrt(saturate(0.5 + 0.5 * h.azimuth));
    return bell(sqrt(4.0 * w * w + w2), sum - 4.0 * tilt) * exp(17.0 * h.azimuth - 16.78) * once * once * inner * pow(dye, 0.8 / h.d);
}
float3 hairThrough(Strand h, float sure, float rough, float3 dye, float wide)
{
    float w = hairWide(rough);
    return bell(sqrt(0.25 * w * w + 0.25 * wide * wide), h.si + h.sr - HAIR_TILT * sure) * exp(-3.65 * h.azimuth - 3.98) * hairLets(dye, h.d, h.azimuth);
}
// What so much hair (metres) on the way leaves of light that goes on ahead through one hair after the other. They stand at random: where "n" are met on the average, e^(-n (1 - what one
// leaves)) is left on the average, for some of the light meets none.
float3 hairLeaves(float3 own, float deep)
{
    float3 one = HAIR_NEW ? 0.85 * pow(own, 0.46) : 0.83 * pow(own, 0.6);
    return SHELLS_ALONE ? pow(one, min(deep * 400.0, 60.0)) : exp((one - 1.0) * min(deep * HAIR_DENSE, 60.0));
}
// A way ahead through a hair, by its share: from where light comes that it sends to "v". (The bell around the hair is as wide as the lobe above.)
float3 hairAhead(float3 v, float3 t, float sure, float rough, float4 u)
{
    float sr = clamp(dot(t, v), -0.98, 0.98);
    float2 r = sqrt(-2.0 * log(max(u.xz, 1e-6)));
    float si = clamp(-sr + HAIR_TILT * sure + 0.5 * hairWide(rough) * r.x * cos(6.28318530718 * u.y), -0.98, 0.98), turn = clamp(0.57 * r.y * cos(6.28318530718 * u.w), -PI, PI);
    float3 across = normalize(v - t * sr), beside = cross(t, across);
    return normalize(t * si + sqrt(1.0 - si * si) * (beside * sin(turn) - across * cos(turn)));
}

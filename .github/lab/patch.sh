#!/bin/bash
# patch.sh PATHSDIR : what the lab has to make up in the light's programs, for there are none of the title's lists ("gKnown" is false). build.sh runs it, and /tmp/pt/plab.sh may have before: twice does no harm.
# Skin is material 159 (cloth 160, hair 161), and people have the colour their picture says.
d=$1
if ! grep -q '159u) return true' "$d/people.hlsl"; then
    sed -i 's/^\( *\)if (!gKnown || number >= 512u) return false;$/\1if (!gKnown \&\& number == 159u) return true;\n&/' "$d/people.hlsl"
    grep -q '159u) return true' "$d/people.hlsl" || echo "patch.sh: isSkin is not where it was: nobody's skin lets light through"
fi
sed -i 's/^\( *\)if (family == 1u) colour = lerp(clamp/\1if (family == 1u \&\& gKnown) colour = lerp(clamp/' "$d/trace.hlsl"
grep -q 'family == 1u && gKnown' "$d/trace.hlsl" || echo "patch.sh: the colour of people is not where it was: they are grey in the light they send on"
# "flesh" in two halves, one for skin and one for hair: in one piece (690 KB) the software card falls over in it, as in all it was given of 395 KB and more; up to 352 KB it does them right.
# Each pixel is in one of the two, so both after each other are what the whole is.
if ! grep -q 'LAB_HAIR' "$d/people.hlsl"; then
    sed -i 's/^\(.*hair = isHair(stuff, gTick);\)\(\r\?\)$/\1\2\n#ifdef LAB_HAIR\2\n    if (hair != (LAB_HAIR != 0)) return;\2\n#endif\2/' "$d/people.hlsl"
    if grep -q 'LAB_HAIR' "$d/people.hlsl"; then
        sed -i 's/^people flesh flesh\( [^\r]*\)\{0,1\}\(\r\?\)$/&\npeople flesh flesh_skin\1 -D LAB_HAIR=0\2\npeople flesh flesh_hair\1 -D LAB_HAIR=1\2/' "$d/compile.ps1"
    else echo "patch.sh: 'hair = isHair(stuff, gTick);' is not where it was: flesh stays in one piece, and the software card falls over in that"; fi
fi
exit 0

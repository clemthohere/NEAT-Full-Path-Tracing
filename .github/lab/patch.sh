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
exit 0

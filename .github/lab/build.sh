#!/bin/bash
# build.sh OUT : the programs of the light (usual size) and lab.exe, on one of GitHub's computers.
set -e
out=$1; here=$(cd "$(dirname "$0")" && pwd); root=$here/../..; src=$root/native/crates/hustler-pc/shaders/paths
mkdir -p "$out/programs" "$out/new/D3D12"
get() { curl -sSL --retry 3 -o "$2.zip" "https://api.nuget.org/v3-flatcontainer/$1" && 7z x -y -o"$2" "$2.zip" > /dev/null; }
get microsoft.direct3d.dxc/1.9.2609.5/microsoft.direct3d.dxc.1.9.2609.5.nupkg dxc &
get microsoft.direct3d.warp/1.0.23/microsoft.direct3d.warp.1.0.23.nupkg warp &
get microsoft.direct3d.d3d12/1.620.2/microsoft.direct3d.d3d12.1.620.2.nupkg agility &
wait
sh "$here/layout.sh" "$src/shared.hlsli" > "$here/layout.h"
vs="$(cygpath -u "$("$(cygpath -u "$PROGRAMFILES (x86)")/Microsoft Visual Studio/Installer/vswhere.exe" -latest -property installationPath)")"
printf '@call "%s\\VC\\Auxiliary\\Build\\vcvars64.bat" >nul\r\ncl /nologo /O2 /EHsc /std:c++20 /D_CRT_SECURE_NO_WARNINGS /DNOMINMAX /DAGILITY=620 /F1073741824 /Fe:lab.exe %s d3d12.lib dxgi.lib dxguid.lib\r\n' "$(cygpath -w "$vs")" "$(cygpath -w "$here/lab.cpp")" > make.bat
cmd //c make.bat
cp lab.exe "$out/new/lab.exe"; cp warp/build/native/bin/x64/d3d10warp.dll "$out/new/"; cp agility/build/native/bin/x64/D3D12Core.dll agility/build/native/bin/x64/d3d12SDKLayers.dll "$out/new/D3D12/"
dxc=$PWD/dxc/build/native/bin/x64/dxc.exe; out=$(cd "$out" && pwd); cd "$src"
export dxc out
sed -n "/@'/,/^'@/p" compile.ps1 | tr -d '\r' | awk -v want=" settings ready lent hints signs signsNear grid cellsFind cellsAim cellsSettle tally tallyMore starts aim shoot shade shadeHeavy leafSun goOn settle choose look mix evenFind even truth " 'NF >= 3 && index(want, " " $3 " ")' |
  xargs -P 4 -L 1 bash -c 'f=$0; e=$1; n=$2; shift 2; "$dxc" -T cs_6_6 -E "$e" -O3 -Ges -WX -HV 2021 "$@" -Fo "$(cygpath -w "$out/programs/$n.dxil")" "$f.hlsl" > /dev/null || { echo "FAILED $n"; exit 255; }'
main=$src/compile.ps1
for d in "$here"/race/*/; do [ -d "$d" ] || continue
  v=$(basename "$d"); mkdir -p "$out/programs$v"; export v; cd "$d"
  sed -n "/@'/,/^'@/p" "$main" | tr -d '\r' | awk -v want="$(cat names.txt)" 'NF >= 3 && index(want, " " $3 " ")' |
    xargs -P 4 -L 1 bash -c 'f=$0; e=$1; n=$2; shift 2; "$dxc" -T cs_6_6 -E "$e" -O3 -Ges -WX -HV 2021 "$@" -Fo "$(cygpath -w "$out/programs$v/$n.dxil")" "$f.hlsl" > /dev/null || { echo "FAILED $v $n"; exit 255; }'
done
ls "$out/programs" | wc -l

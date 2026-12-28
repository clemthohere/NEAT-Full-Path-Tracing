#!/usr/bin/env bash
# NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
# Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
#
# Signs the list of checksums of a release, as the launcher wants it (verified_digest in launcher/src-tauri/src/updater.rs). GitHub runs it
# (.github/workflows/sign-release.yml) with the private keys, which are secrets of the repository and nowhere else:
#   NEAT_SIGNING_KEY        launcher/src-tauri/update-public.der is its public half
#   NEAT_SIGNING_KEY_SPARE  launcher/src-tauri/update-public-spare.der is its public half
# Every release is signed with both, and the launcher is content with one. So one can be lost or replaced and every launcher still updates:
# put the new key in place of the old one, and its public half (this script prints it) into the next launcher.
#
#   scripts/sign-release.sh v1.2.3    signs that release, a draft too
#   scripts/sign-release.sh           prints the public halves
set -euo pipefail
umask 077
tag=${1:-}
repo=${GITHUB_REPOSITORY:?}
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

known=0
keys=()
for name in NEAT_SIGNING_KEY NEAT_SIGNING_KEY_SPARE; do
  if [[ -z ${!name:-} ]]; then
    echo "::warning::The repository has no secret $name"
    continue
  fi
  if ! openssl pkey -out "$work/$name.pem" <<<"${!name//$'\r'/}" 2>/dev/null || ! openssl rsa -in "$work/$name.pem" -RSAPublicKey_out -outform DER -out "$work/$name.der" 2>/dev/null; then
    echo "::error::The secret $name is no private RSA key"
    exit 1
  fi
  # (PKCS #1 with 3072 bits, the only size that the launcher takes.)
  if [[ $(stat -c %s "$work/$name.der") != 398 ]]; then
    echo "::error::The key in $name does not have 3072 bits"
    exit 1
  fi
  file=launcher/src-tauri/update-public.der
  [[ $name == *_SPARE ]] && file=launcher/src-tauri/update-public-spare.der
  if cmp -s "$work/$name.der" "$root/$file"; then
    known=$((known + 1))
  else
    echo "::warning::$file is not the public half of $name"
  fi
  echo "$name $(base64 -w0 "$work/$name.der")"
  keys+=("$work/$name.pem")
done
[[ -n $tag ]] || exit 0
if ((${#keys[@]} == 0)); then
  echo "::error::There is no key to sign with"
  exit 1
fi

if [[ ! $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "::notice::$tag is no version that launchers install, so it is not signed"
  exit 0
fi
if ((known == 0)); then
  echo "::error::The launcher of this source knows neither key, so it would refuse the release"
  exit 1
fi
gh release download "$tag" --repo "$repo" --dir "$work" --pattern neat-win64.zip --pattern SHA256SUMS.txt
digest=$(sha256sum "$work/neat-win64.zip" | cut -d' ' -f1)
# What was built says itself which ZIP it is: another one is not signed.
if [[ $(awk '$2 == "neat-win64.zip" { print tolower($1) }' "$work/SHA256SUMS.txt" | tr -d '\r') != "$digest" ]]; then
  echo "::error::neat-win64.zip is not the one that SHA256SUMS.txt names"
  exit 1
fi
printf '# NEAT %s %s\n%s  neat-win64.zip\n' "$repo" "$tag" "$digest" >"$work/list"
cp "$work/list" "$work/SHA256SUMS.txt"
for key in "${keys[@]}"; do
  openssl dgst -sha256 -sign "$key" -out "$work/signature" "$work/list"
  # (Not "# RSA-SHA256 ": launchers up to 0.2.0 check that against Whiskey's key and would refuse the release.)
  printf '# NEAT-RSA-SHA256 %s\n' "$(od -An -v -tx1 "$work/signature" | tr -d ' \n')" >>"$work/SHA256SUMS.txt"
done
gh release upload "$tag" "$work/SHA256SUMS.txt" --repo "$repo" --clobber
echo "::notice::$tag is signed with ${#keys[@]} of 2 keys: $digest"

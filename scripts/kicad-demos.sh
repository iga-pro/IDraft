#!/usr/bin/env bash
# Fetches the KiCad 10.0.8 demo projects and, when KiCad 10's kicad-cli is
# installed, exports KiCad's own netlist of every demo as the reference for
# crates/idraft-core/tests/kicad_demos.rs. Nothing here is committed.
#
# Usage: scripts/kicad-demos.sh <cache-dir> >> "$GITHUB_ENV"
# Prints IDRAFT_KICAD_DEMOS=… and, with kicad-cli, IDRAFT_KICAD_NETLISTS=….
set -euo pipefail
ver=10.0.8
dir=${1:?usage: scripts/kicad-demos.sh <cache-dir>}
mkdir -p "$dir"
archive="$dir/kicad-$ver-demos.tar.gz"
[ -s "$archive" ] || curl -fsSL --retry 4 -o "$archive" \
  "https://gitlab.com/kicad/code/kicad/-/archive/$ver/kicad-$ver.tar.gz?path=demos"
rm -rf "$dir/src"
mkdir -p "$dir/src"
tar -xzf "$archive" -C "$dir/src"
demos="$dir/src/kicad-$ver-demos/demos"
echo "IDRAFT_KICAD_DEMOS=$demos"

if ! command -v kicad-cli >/dev/null; then
  echo "kicad-cli not found: only the import is checked" >&2
  exit 0
fi
kicad_ver=$(kicad-cli version)
case "$kicad_ver" in
  10.*) ;;
  *) echo "kicad-cli is $kicad_ver, not KiCad 10" >&2; exit 1 ;;
esac
out="$dir/netlists"
rm -rf "$out"
mkdir -p "$out"
count=0
while IFS= read -r -d '' pro; do
  sch="${pro%.kicad_pro}.kicad_sch"
  [ -e "$sch" ] || continue
  rel="${sch#"$demos"/}"
  name="${rel%.kicad_sch}"
  kicad-cli sch export netlist --format kicadxml -o "$out/${name//\//__}.xml" "$sch" >/dev/null
  count=$((count + 1))
done < <(find "$demos" -name '*.kicad_pro' -print0 | sort -z)
echo "KiCad $kicad_ver exported $count reference netlists" >&2
echo "IDRAFT_KICAD_NETLISTS=$out"

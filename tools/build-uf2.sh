#!/usr/bin/env bash
# Builds the RP2040 UF2 files of the M0 hardware round on the S16
# (docs/spike-m0.md, "How to build and flash") into pad-rp/target/uf2/.
#
#   pad-rp-rp2040-m0.uf2           the default: the four interfaces of the capture
#   pad-rp-rp2040-m0-measure.uf2   + self-timing and the measure stats request
#   pad-rp-rp2040-m0-inject.uf2    + injected presses (implies measure)
#   pad-rp-rp2040-m0-if0.uf2       XInput interface 0 only
#   pad-rp-rp2040-m0-if01.uf2      XInput interface 0 and the security interface
#   pad-rp-rp2040-m0-panic-test.uf2  S1 + S2 + A2 held for 2 s panics (the crash record)
#
# Needs picotool. Usage: tools/build-uf2.sh

set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
firmware="$root/pad-rp"
elf="$firmware/target/thumbv6m-none-eabi/release/pad-rp"
out="$firmware/target/uf2"

command -v picotool >/dev/null || { echo "picotool not found" >&2; exit 1; }
mkdir -p "$out"

# name suffix, then the cargo features ("" for the default build)
variants=(
  ""         ""
  "-measure" "measure"
  "-inject"  "inject"
  "-if0"     "xinput-if0"
  "-if01"    "xinput-if01"
  "-panic-test" "panic-test"
)

for ((i = 0; i < ${#variants[@]}; i += 2)); do
  suffix=${variants[i]}
  features=${variants[i + 1]}
  name="pad-rp-rp2040-m0$suffix"
  echo "== $name${features:+ (features: $features)}"
  (cd "$firmware" && cargo build --release ${features:+--features "$features"})
  cp "$elf" "$out/$name.elf"
  picotool uf2 convert "$out/$name.elf" -t elf "$out/$name.uf2"
done

echo
ls -l "$out"/*.uf2

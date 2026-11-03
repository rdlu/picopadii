#!/usr/bin/env bash
# Builds the RP2040 UF2 files of the hardware rounds on the S16
# (docs/m1-rounds.md; the M0 rounds: docs/spike-m0.md) into
# pad-rp/target/uf2/. Every file has all four input modes; a key held at
# plug-in picks one (docs/m1-rounds.md), and every shipping screen theme
# (the theme is a global setting: a quick function cycles it, the part G
# menu will pick it).
#
#   pad-rp-rp2040-m1.uf2           the default: the four interfaces of the capture and the
#                                  control channel's vendor interface (M2 part C)
#   pad-rp-rp2040-m1-no-channel.uf2  the capture's interfaces only: the channel on EP0 only
#   pad-rp-rp2040-m1-measure.uf2   + self-timing and the measure stats request
#   pad-rp-rp2040-m1-inject.uf2    + injected presses (implies measure)
#   pad-rp-rp2040-m1-inject-key.uf2  B1 goes down and up by itself (queued_us with no hands),
#                                  with the core 1 stall watch (design §6.5.1)
#   pad-rp-rp2040-m1-stall-test.uf2  the watch, and its triggers: S1 + A2 held 2 s stops core 1,
#                                  A1 + A2 held 2 s stops the config service
#   pad-rp-rp2040-m1-if0.uf2       XInput interface 0 only
#   pad-rp-rp2040-m1-if01.uf2      XInput interface 0 and the security interface
#   pad-rp-rp2040-m1-panic-test.uf2  S1 + S2 + A2 held for 2 s panics (the crash record)
#   pad-rp-rp2040-m1-storage-test.uf2  the settings storage: S2 + A2 held for 1 s saves a counter (docs/m2-plan.md)
#   pad-rp-rp2040-m1-lights-time.uf2  the profile bar shows the lights' frame time in µs (docs/m3-plan.md part C)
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
  "-inject-key" "inject-key"
  "-stall-test" "stall-test"
  "-if0"     "xinput-if0"
  "-if01"    "xinput-if01"
  "-panic-test" "panic-test"
  "-storage-test" "storage-test"
  "-lights-time" "lights-time"
  "-no-channel" "no-channel-interface"
)

for ((i = 0; i < ${#variants[@]}; i += 2)); do
  suffix=${variants[i]}
  features=${variants[i + 1]}
  name="pad-rp-rp2040-m1$suffix"
  echo "== $name${features:+ (features: $features)}"
  (cd "$firmware" && cargo build --release ${features:+--features "$features"})
  cp "$elf" "$out/$name.elf"
  picotool uf2 convert "$out/$name.elf" -t elf "$out/$name.uf2"
  # The binary info: the version is this tree's build ID (design §10.11).
  python3 -I "$root/tools/check-binary-info.py" "$out/$name.uf2" --chip rp2040
done

echo
ls -l "$out"/*.uf2

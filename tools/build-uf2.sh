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
#   pad-rp-rp2040-m1-host-port.uf2  the USB host port on GPIO 23/24 (core 1, 132 MHz); `padctl host`
#                                  shows what it saw (docs/m6-rounds.md)
#   pad-rp-rp2040-m1-host-port-inject.uf2  the inject build with the host port: gate 1 of the
#                                  host-port gates round (docs/m6-rounds.md)
#   pad-rp-rp2040-m1-host-port-lights-time.uf2  the lights-time build with the host port: gate 2
#   pad-rp-rp2040-m1-xsm3.uf2      + the XSM3 responder (docs/m6-rounds.md). Only when the xsm3
#                                  checkout is there: ../xsm3 next to this repository, or
#                                  XSM3_CRATE. Do not share this file: it is a build of the
#                                  xsm3 crate, which is not published. The keys are not in it.
#
# Needs picotool. Usage: tools/build-uf2.sh [SUFFIX...]
# With suffixes (`-inject`, `-host-port-inject`; `default` for the
# default build), only those files (`mise run uf2:host-port-gates`).

set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
firmware="$root/pad-rp"
elf="$firmware/target/thumbv6m-none-eabi/release/pad-rp"
out="$firmware/target/uf2"

command -v picotool >/dev/null || { echo "picotool not found" >&2; exit 1; }
mkdir -p "$out"

# name suffix, then the cargo features. The default build has the host
# port since release 2026.46 (owner, 2026-11-13); "-no-port" is the build
# without it.
variants=(
  ""         "host-port"
  "-no-port" ""
  "-measure" "measure"
  "-inject"  "inject"
  "-inject-key" "inject-key"
  "-stall-test" "stall-test"
  "-if0"     "xinput-if0"
  "-if01"    "xinput-if01"
  "-panic-test" "panic-test"
  "-storage-test" "storage-test"
  "-lights-time" "lights-time"
  "-host-port" "host-port"
  "-host-port-inject" "host-port,inject"
  "-host-port-lights-time" "host-port,lights-time"
  "-no-channel" "no-channel-interface"
)

# The XSM3 responder needs the xsm3 crate in place of pad-rp's stub
# (pad-rp/xsm3-stub).
xsm3=${XSM3_CRATE:-$root/../xsm3}
if [[ -f "$xsm3/Cargo.toml" ]]; then
  variants+=("-xsm3" "xsm3")
else
  echo "== no xsm3 checkout at $xsm3: no xsm3 UF2" >&2
fi

# Only the files that the arguments name, in the order of the arguments.
if (($# > 0)); then
  picked=()
  for want in "$@"; do
    [[ $want == default ]] && want=""
    found=0
    for ((i = 0; i < ${#variants[@]}; i += 2)); do
      if [[ ${variants[i]} == "$want" ]]; then
        picked+=("${variants[i]}" "${variants[i + 1]}")
        found=1
      fi
    done
    ((found)) || { echo "no UF2 with the suffix '$want'" >&2; exit 1; }
  done
  variants=("${picked[@]}")
fi

for ((i = 0; i < ${#variants[@]}; i += 2)); do
  suffix=${variants[i]}
  features=${variants[i + 1]}
  name="pad-rp-rp2040-m1$suffix"
  echo "== $name${features:+ (features: $features)}"
  extra=()
  if [[ $features == xsm3 ]]; then
    extra=(--config "patch.crates-io.xsm3.path=\"$xsm3\"")
  fi
  (cd "$firmware" && cargo build --release ${features:+--features "$features"} "${extra[@]}")
  # Core 1's frames and deepest call chain fit its stack (round M).
  python3 -I "$root/tools/stack-frames.py" "$elf" --main "$firmware/src/main.rs" --top 0
  # The code in RAM: the hot functions are there, and core 0's stack fits.
  python3 -I "$root/tools/ram-text.py" "$elf" --main "$firmware/src/main.rs"
  cp "$elf" "$out/$name.elf"
  picotool uf2 convert "$out/$name.elf" -t elf "$out/$name.uf2"
  # The binary info: the version is this tree's build ID (design §10.11).
  python3 -I "$root/tools/check-binary-info.py" "$out/$name.uf2" --chip rp2040
done

echo
ls -l "$out"/*.uf2

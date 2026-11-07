#!/usr/bin/env bash
# The Switch steps of the host port long-packet round (docs/m6-rounds.md).
# It talks to the pad through padctl; the pad runs the host-port build,
# with a Switch controller or dongle on its host port.
#
#   tools/host-switch.sh send BYTES...   send BYTES padded with zeros to 64 bytes (OUT 0x02)
#   tools/host-switch.sh wait81 [S]      wait until the last report starts with 81 01 (S seconds, default 10)
#   tools/host-switch.sh burst           wait81, then the hid_nintendo order, each send as soon as the last ends
#
# Each send prints the pad's time and the result. Run `padctl host --watch`
# in a second terminal for the replies, the reports and the rate.
set -euo pipefail

padctl() {
    cargo run -q -p padctl -- "$@"
}

# The rumble data of a 0x01 output report: no rumble, both motors.
RUMBLE="00 01 40 40 00 01 40 40"

# BYTES padded with zeros to 64 bytes, as one hex word (padctl reads it).
pad64() {
    local -a b
    read -r -a b <<<"$*"
    while ((${#b[@]} < 64)); do
        b+=(00)
    done
    local IFS=
    echo "${b[*]}"
}

send() {
    echo "send: $*"
    # A send that the device does not take is a result, not the end.
    padctl host send "$(pad64 "$@")" || true
}

wait81() {
    local secs=${1:-10}
    local end=$((SECONDS + secs))
    while ((SECONDS < end)); do
        if padctl host | grep -q "last: 81 01"; then
            echo "the 81 01 report is in the record"
            return 0
        fi
    done
    echo "no 81 01 report in ${secs} s" >&2
    return 1
}

burst() {
    wait81 10
    send 80 01
    send 80 02
    send 80 03
    send 80 02
    send 80 04
    send 01 00 "$RUMBLE" 03 30
    send 01 01 "$RUMBLE" 40 01
    padctl host
}

case "${1:-}" in
send)
    shift
    send "$@"
    ;;
wait81) wait81 "${2:-10}" ;;
burst) burst ;;
*)
    sed -n '6,8p' "$0" >&2
    exit 2
    ;;
esac

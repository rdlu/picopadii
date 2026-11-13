#!/usr/bin/env bash
# The crates the public host tool uses as a git dependency fixed to a
# commit (padii-proto, padii-config, padii-boards, padii-core, padii-client,
# padii-screen, padii-lights): no
# firmware name, no firmware crate paths, no home paths, and only each
# other (plus crates.io) as dependencies.
set -euo pipefail
cd "$(dirname "$0")/.."
shared=(padii-proto padii-config padii-boards padii-core padii-client padii-screen padii-lights)
dirs=("${shared[@]/#/crates/}")
fail=0
if grep -rnI -i -e 'picopadii' -e 'pad-rp' -e '/home/' --exclude-dir=target "${dirs[@]}"; then
  echo "check-shared-crates: the lines above name the firmware or a local path" >&2
  fail=1
fi
for d in "${dirs[@]}"; do
  for dep in $(sed -n '/^\[\(dev-\|build-\)\?dependencies\]/,/^\[/p' "$d/Cargo.toml" | grep -o '^pad[a-z]*-[a-z-]*' || true); do
    if [[ ! " ${shared[*]} " == *" $dep "* ]]; then
      echo "check-shared-crates: $d depends on $dep, which is not shared" >&2
      fail=1
    fi
  done
done
exit $fail

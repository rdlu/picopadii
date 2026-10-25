#!/usr/bin/env bash
# Download the preview fonts, check them, and convert them to BDF.
#
# The files land in tools/screen-preview/fonts/ (gitignored: their
# licences are not cleared for the firmware; see FONTS.md). Each download
# goes into its own new directory and is treated as data: nothing inside
# is run, archives are only listed and extracted by member name.
#
# Needs: curl, sha256sum, unzip, tar (xz), python3 with fontTools and
# Pillow (pacman: python-fonttools, python-pillow).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
fonts="$here/fonts"
dl="$fonts/download"
src="$fonts/src"
bdf="$fonts/bdf"
conv=(python3 -I "$here/ttf2bdf.py")
ua="Mozilla/5.0 (X11; Linux x86_64) screen-preview"

mkdir -p "$dl" "$src" "$bdf"

# fetch NAME FILE URL SHA256: download into fonts/download/NAME/FILE.
fetch() {
  local dir="$dl/$1" file="$dl/$1/$2"
  mkdir -p "$dir"
  if [ ! -f "$file" ]; then
    echo "fetch $3"
    curl -sSLf -A "$ua" -o "$file.part" "$3"
    mv "$file.part" "$file"
  fi
  if ! echo "$4  $file" | sha256sum -c --quiet -; then
    echo "sha256 mismatch for $file; delete it and look at the source again" >&2
    exit 1
  fi
}

# 1. iPod / classic Mac: ChiKareGo2 (Chicago 12) and FindersKeepers (Geneva 9), by Giles Booth.
fetch chikarego2 ChiKareGo2.ttf \
  'https://www.pentacom.jp/pentacom/bitfontmaker2/gallery/?action=dl&id=3780' \
  7e31d4396bd058fd4c50d05b49d3a63666e84677e59d2b8a9a3b7f3ec3f0ae84
fetch finderskeepers FindersKeepers.woff \
  https://raw.githubusercontent.com/sakofchit/system.css/a0abaa3bc5fe67dbb42afa5a7ae250e02869fe2d/fonts/FindersKeepers.woff \
  d83bae6c49110e72d27d790bec6aa7618d15afa65121bb987711dcafe872576b

# 2. DOS: The Ultimate Oldschool PC Font Pack v2.2 (VileR, int10h.org).
fetch oldschool oldschool_pc_font_pack_v2.2_linux.zip \
  https://int10h.org/oldschool-pc-fonts/download/oldschool_pc_font_pack_v2.2_linux.zip \
  b30dc3ecc9931ad2dd8be7517dd01813c8834a1911b582ab7643191b41a3d759

# 3. Commodore: Pet Me (Kreative Software).
fetch petme petme.zip \
  https://www.kreativekorp.com/swdownload/fonts/retro/petme.zip \
  5479b901ef7b5f87bbd1a24ca13afe116f56450f97025ac6e28776f5a77edf6e

# 4. Unix: X.Org font-misc-misc 1.1.3 (the misc-fixed BDF sources).
fetch misc-fixed font-misc-misc-1.1.3.tar.xz \
  https://www.x.org/releases/individual/font/font-misc-misc-1.1.3.tar.xz \
  79abe361f58bb21ade9f565898e486300ce1cc621d5285bec26e14b6a8618fed

# Extract only the named members, flat, into fonts/src/NAME/.
mkdir -p "$src/oldschool" "$src/petme" "$src/misc-fixed"
unzip -o -j -q "$dl/oldschool/oldschool_pc_font_pack_v2.2_linux.zip" -d "$src/oldschool" \
  "otb - Bm (linux bitmap)/BmPlus_IBM_VGA_8x14.otb" \
  "otb - Bm (linux bitmap)/BmPlus_IBM_BIOS.otb" \
  LICENSE.TXT README.TXT
unzip -o -j -q "$dl/petme/petme.zip" -d "$src/petme" PetMe.ttf PetMe64.ttf FreeLicense.txt
tar -xJf "$dl/misc-fixed/font-misc-misc-1.1.3.tar.xz" -C "$src/misc-fixed" --strip-components=1 \
  font-misc-misc-1.1.3/6x13B.bdf font-misc-misc-1.1.3/5x8.bdf font-misc-misc-1.1.3/COPYING

# Convert to BDF (the misc-fixed files are BDF already).
"${conv[@]}" "$dl/chikarego2/ChiKareGo2.ttf" 16 "$bdf/chikarego2.bdf"
"${conv[@]}" "$dl/finderskeepers/FindersKeepers.woff" 16 "$bdf/finderskeepers.bdf"
"${conv[@]}" "$src/oldschool/BmPlus_IBM_VGA_8x14.otb" 16 "$bdf/ibm-vga-8x14.bdf"
"${conv[@]}" "$src/oldschool/BmPlus_IBM_BIOS.otb" 8 "$bdf/ibm-bios-8x8.bdf"
"${conv[@]}" "$src/petme/PetMe.ttf" 8 "$bdf/petme.bdf"
"${conv[@]}" "$src/petme/PetMe64.ttf" 8 "$bdf/petme64.bdf"
cp "$src/misc-fixed/6x13B.bdf" "$bdf/misc-fixed-6x13B.bdf"
cp "$src/misc-fixed/5x8.bdf" "$bdf/misc-fixed-5x8.bdf"

echo "fonts ready in $bdf"

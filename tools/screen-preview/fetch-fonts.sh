#!/usr/bin/env bash
# Download the preview fonts, check them, and convert them to BDF.
#
# The files land in tools/screen-preview/fonts/ (gitignored: their
# licences are not cleared for the firmware; see FONTS.md). Each download
# goes into its own new directory and is treated as data: nothing inside
# is run, archives are only listed and extracted by member name.
#
# Needs: curl, sha256sum, unzip, tar (gz, xz), python3 with fontTools
# and Pillow (pacman: python-fonttools, python-pillow).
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

# 1. iPod / classic Mac: ChiKareGo2 (Chicago 12) and FindersKeepers (Geneva 9,
#    preview only), by Giles Booth.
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

# 3. Commodore, preview only: Pet Me (Kreative Software).
fetch petme petme.zip \
  https://www.kreativekorp.com/swdownload/fonts/retro/petme.zip \
  5479b901ef7b5f87bbd1a24ca13afe116f56450f97025ac6e28776f5a77edf6e

# 4. Unix: X.Org font-misc-misc 1.1.3 (the misc-fixed BDF sources).
fetch misc-fixed font-misc-misc-1.1.3.tar.xz \
  https://www.x.org/releases/individual/font/font-misc-misc-1.1.3.tar.xz \
  79abe361f58bb21ade9f565898e486300ce1cc621d5285bec26e14b6a8618fed

# 5. Modern A: Departure Mono 1.500 (Helena Zhang, OFL) and Tiny5 (OFL),
#    the latter from google/fonts at a fixed commit.
fetch departure-mono DepartureMono-1.500.zip \
  https://github.com/rektdeckard/departure-mono/releases/download/v1.500/DepartureMono-1.500.zip \
  bf3e48059aeef4617ec585bdea81dcc3491c576b3e7a472f52faf40e09ee5c3a
gf=https://raw.githubusercontent.com/google/fonts/e7db6ca603fd4862010383ff17ffd6cc4ffac1c0/ofl
fetch tiny5 Tiny5.ttf "$gf/tiny5/Tiny5%5BBLED,JITT,ROND,wdth,wght%5D.ttf" \
  588626f2c1b164f55927c0d8123f4bc134651aad7d257da68fc19b0824b0d8fa
fetch tiny5 OFL.txt "$gf/tiny5/OFL.txt" \
  690fda321d0ebce403249c8d61dadddcee09dc8813424cc5a8f982efcff9a9a3

# 6. Modern B: Cozette 1.30.0 (MIT) and Spleen 2.2.0 (BSD-2-Clause), both BDF.
fetch cozette cozette.bdf \
  https://github.com/the-moonwitch/Cozette/releases/download/v.1.30.0/cozette.bdf \
  8d740166af3a14053773ac7a8846bf288c8818a44f73ab28d4725d91b03a5639
fetch cozette LICENSE \
  https://github.com/the-moonwitch/Cozette/releases/download/v.1.30.0/LICENSE \
  5d7f0dad37ceef2dc1e9c23e85fbf18629c4eaffe9a919fa4f5b618b46766d23
fetch spleen spleen-2.2.0.tar.gz \
  https://github.com/fcambus/spleen/releases/download/2.2.0/spleen-2.2.0.tar.gz \
  ec42925c6b56d2138c862b2f97147c872e472f674bf03423417d827a08d69a89

# 7. Mac small font: Pixel Operator (Jayvee Enaguas, CC0), the 2018 zip
#    from DaFont (the author's NotABug repository is gone; the sum pins it).
fetch pixel-operator pixel_operator.zip \
  'https://dl.dafont.com/dl/?f=pixel_operator' \
  95b33667e4884f5714db33d8324472df28f9d5ffed49108824c5819c1a217dad

# 8. Commodore: BESCII (Damian Vila, CC0) from Codeberg at a fixed commit.
bescii=https://codeberg.org/Dmian/font-bescii/raw/commit/fc8604e7147891d60c2b57ce70e2e4647905a382
fetch bescii Bescii-Mono.ttf "$bescii/fonts/Bescii-Mono.ttf" \
  67fb2a5383caa53db1f78b1a7c659279f6b3be5f004df14cfe56c7a857deaf83
fetch bescii LICENCE "$bescii/LICENCE" \
  f53b6e7b6643701772f2a85eb2ef5f38ce346806d90894a5ef4e0824de2d13fe

# 9. PICO-8 and Arcade: the PICO-8 font sheet (Lexaloffle, CC0 per the
#    PICO-8 FAQ), and Press Start 2P (CodeMan38, OFL with the Reserved Font
#    Name "Press Start 2P") from google/fonts at the commit above. The
#    converted Press Start 2P is a Modified Version under the OFL, so its
#    BDF and its table are called "Arcade", never "Press Start 2P".
fetch pico8 pico-8_font_022.png https://www.lexaloffle.com/gfx/pico-8_font_022.png \
  e8fc7cb3039107f4ed72672d739279afcadeefc6f5f29f28b324a67134039d5f
fetch press-start-2p PressStart2P-Regular.ttf "$gf/pressstart2p/PressStart2P-Regular.ttf" \
  034c77f1f05ec89421e4a63f0e3a4ca1ecf852cc6d2bf611f126f275728e017d
fetch press-start-2p OFL.txt "$gf/pressstart2p/OFL.txt" \
  705960c3281a5765ecc0b59bd4ed7ca59eed165748076bc2fc3e8fdbfeb944b0

# Extract only the named members, flat, into fonts/src/NAME/.
mkdir -p "$src/oldschool" "$src/petme" "$src/misc-fixed" "$src/departure-mono" "$src/spleen" "$src/pixel-operator"
unzip -o -j -q "$dl/oldschool/oldschool_pc_font_pack_v2.2_linux.zip" -d "$src/oldschool" \
  "otb - Bm (linux bitmap)/BmPlus_IBM_VGA_8x14.otb" \
  "otb - Bm (linux bitmap)/BmPlus_IBM_BIOS.otb" \
  LICENSE.TXT README.TXT
unzip -o -j -q "$dl/petme/petme.zip" -d "$src/petme" PetMe.ttf PetMe64.ttf FreeLicense.txt
tar -xJf "$dl/misc-fixed/font-misc-misc-1.1.3.tar.xz" -C "$src/misc-fixed" --strip-components=1 \
  font-misc-misc-1.1.3/6x13B.bdf font-misc-misc-1.1.3/5x8.bdf font-misc-misc-1.1.3/COPYING
unzip -o -j -q "$dl/departure-mono/DepartureMono-1.500.zip" -d "$src/departure-mono" \
  DepartureMono-1.500/DepartureMono-Regular.otf DepartureMono-1.500/LICENSE
tar -xzf "$dl/spleen/spleen-2.2.0.tar.gz" -C "$src/spleen" --strip-components=1 \
  spleen-2.2.0/spleen-5x8.bdf spleen-2.2.0/LICENSE
unzip -o -j -q "$dl/pixel-operator/pixel_operator.zip" -d "$src/pixel-operator" PixelOperator8.ttf LICENSE.txt

# Convert to BDF (the misc-fixed files are BDF already).
"${conv[@]}" "$dl/chikarego2/ChiKareGo2.ttf" 16 "$bdf/chikarego2.bdf"
"${conv[@]}" "$dl/finderskeepers/FindersKeepers.woff" 16 "$bdf/finderskeepers.bdf"
"${conv[@]}" "$src/oldschool/BmPlus_IBM_VGA_8x14.otb" 16 "$bdf/ibm-vga-8x14.bdf"
"${conv[@]}" "$src/oldschool/BmPlus_IBM_BIOS.otb" 8 "$bdf/ibm-bios-8x8.bdf"
"${conv[@]}" "$src/petme/PetMe.ttf" 8 "$bdf/petme.bdf"
"${conv[@]}" "$src/petme/PetMe64.ttf" 8 "$bdf/petme64.bdf"
cp "$src/misc-fixed/6x13B.bdf" "$bdf/misc-fixed-6x13B.bdf"
cp "$src/misc-fixed/5x8.bdf" "$bdf/misc-fixed-5x8.bdf"
"${conv[@]}" "$src/departure-mono/DepartureMono-Regular.otf" 11 "$bdf/departure-mono-11.bdf"
"${conv[@]}" "$dl/tiny5/Tiny5.ttf" 8 "$bdf/tiny5.bdf"
cp "$dl/cozette/cozette.bdf" "$bdf/cozette.bdf"
cp "$src/spleen/spleen-5x8.bdf" "$bdf/spleen-5x8.bdf"
"${conv[@]}" "$src/pixel-operator/PixelOperator8.ttf" 8 "$bdf/pixel-operator-8.bdf"
"${conv[@]}" "$dl/bescii/Bescii-Mono.ttf" 8 "$bdf/bescii-mono.bdf"
"${conv[@]}" "$dl/press-start-2p/PressStart2P-Regular.ttf" 8 "$bdf/arcade.bdf" --name Arcade
p8=(python3 -I "$here/p8sheet2bdf.py" "$dl/pico8/pico-8_font_022.png")
"${p8[@]}" 1 "$bdf/pico8.bdf"
"${p8[@]}" 2 "$bdf/pico8-x2.bdf"

echo "fonts ready in $bdf"

MEMORY {
    BOOT2 : ORIGIN = 0x10000000, LENGTH = 0x100
    /* The image ends below the variants area. */
    FLASH : ORIGIN = 0x10000100, LENGTH = 2048K - 0x100 - 64K - 64K - 32K - 128K
    /* The variants area (src/storage.rs, crates/pad-store, 2026-11-11;
       configuration §7.1.2): the named macro sets, right below the
       capture log. Nothing links here, so a UF2 never writes it;
       build.rs checks it against storage::VARIANT_REGION. */
    VARIANTS : ORIGIN = 0x101B8000, LENGTH = 128K
    /* The capture log (src/capture/mod.rs, 2026-11-11): what a USB host
       did to the device side, kept for the PC. Right below the image
       region. Nothing links here, so a UF2 never writes it; build.rs
       checks it against capture::REGION. */
    CAPTURE : ORIGIN = 0x101D8000, LENGTH = 32K
    /* The image region (src/images.rs, src/image_sector.rs): one 4 KB
       sector of game screen images for each profile slot, right below
       the settings storage (configuration §7.2.1). Nothing links here,
       so a UF2 never writes it; build.rs checks it against
       image_sector::region. */
    IMAGES : ORIGIN = 0x101E0000, LENGTH = 64K
    /* The settings storage (src/storage.rs, crates/pad-store): the last
       64 KB of the 2 MB flash. It covers the GP2040-CE config at
       0x101F8000, which the first boot formats (configuration §7.3).
       Nothing links here; build.rs checks it against pad-store. */
    STORAGE : ORIGIN = 0x101F0000, LENGTH = 64K
    RAM   : ORIGIN = 0x20000000, LENGTH = 256K
    /* The crash record (src/crash.rs), at the start of SRAM4. The stack
       ends below it, and the bootrom writes only the top of SRAM5 (the
       boot2 copy and its stack) and the USB RAM, in a flash boot and in
       BOOTSEL. Tools read it at this address: do not move it. */
    CRASH : ORIGIN = 0x20040000, LENGTH = 256
    /* The restart hand-off (src/restart.rs, src/handoff.rs): the input
       mode, the slot, the unsaved sections and the game slot across the
       watchdog reset of a mode change. Kept by the reset like the crash
       record. The length is handoff::REGION_LEN. */
    HANDOFF : ORIGIN = 0x20040100, LENGTH = 3072
    SRAM4 : ORIGIN = 0x20040D00, LENGTH = 4K - 256 - 3072
    SRAM5 : ORIGIN = 0x20041000, LENGTH = 4K
}

/* The RP binary info (src/build_info.rs, design §10.11). picotool looks
   for the header in the first 256 bytes after boot2: right after the
   vector table (48 words), the header ends at 0x100001D4. The entries
   follow the code. */
SECTIONS {
    .boot_info : ALIGN(4)
    {
        KEEP(*(.boot_info));
    } > FLASH
} INSERT AFTER .vector_table;

/* Aligned as cortex-m-rt aligns its default _stext. */
_stext = ALIGN(ADDR(.boot_info) + SIZEOF(.boot_info), ALIGNOF(.text));

SECTIONS {
    .bi_entries : ALIGN(4)
    {
        __bi_entries_start = .;
        KEEP(*(.bi_entries));
        . = ALIGN(4);
        __bi_entries_end = .;
    } > FLASH
} INSERT AFTER .text;

SECTIONS {
    /* NOLOAD: not in the image, and not cleared at startup. After .got,
       so it does not move the stack end of cortex-m-rt. */
    .crash (NOLOAD) : ALIGN(4)
    {
        __crash_record = .;
        KEEP(*(.crash .crash.*));
    } > CRASH

    /* NOLOAD as well: the restart hand-off. */
    .handoff (NOLOAD) : ALIGN(4)
    {
        __handoff_record = .;
        KEEP(*(.handoff .handoff.*));
    } > HANDOFF
} INSERT AFTER .got;

ASSERT(__crash_record == 0x20040000, "the crash record moved: update docs/spike-m0.md and tools/crash.py");

/* No code or data lands in the variants area, the capture log, the
   image region or the storage: FLASH ends where the variants area
   starts, the variants area ends where the capture log starts, the
   capture log ends
   where the image region starts, the image region ends where the storage
   starts (the linker stops an image that overflows FLASH), and the
   image's last section, the .data copy, ends below them. */
ASSERT(ORIGIN(FLASH) + LENGTH(FLASH) == ORIGIN(VARIANTS), "FLASH must end where the variants area starts");
ASSERT(ORIGIN(VARIANTS) + LENGTH(VARIANTS) == ORIGIN(CAPTURE), "the variants area must end where the capture log starts");
ASSERT(ORIGIN(CAPTURE) + LENGTH(CAPTURE) == ORIGIN(IMAGES), "the capture log must end where the image region starts");
ASSERT(ORIGIN(IMAGES) + LENGTH(IMAGES) == ORIGIN(STORAGE), "the image region must end where the storage starts");
ASSERT(LOADADDR(.data) + SIZEOF(.data) <= ORIGIN(VARIANTS), "the image reaches into the variants area");

/* The end of the image: the binary info's binary end. */
__flash_binary_end = LOADADDR(.data) + SIZEOF(.data);
ASSERT(ADDR(.boot_info) + SIZEOF(.boot_info) <= ORIGIN(FLASH) + 0x100, "picotool finds the binary info header only in the first 256 bytes after boot2");

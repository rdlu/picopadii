MEMORY {
    /* The image ends below the variants area. */
    FLASH : ORIGIN = 0x10000000, LENGTH = 4096K - 64K - 64K - 32K - 128K
    /* The variants area (src/storage.rs, 2026-11-11): right below the
       capture log. Nothing links here; build.rs checks it against
       storage::VARIANT_REGION. */
    VARIANTS : ORIGIN = 0x103B8000, LENGTH = 128K
    /* The capture log (src/capture/mod.rs, 2026-11-11): right below the
       image region. Nothing links here; build.rs checks it against
       capture::REGION. */
    CAPTURE : ORIGIN = 0x103D8000, LENGTH = 32K
    /* The image region (src/images.rs): one 4 KB sector of game screen
       images for each profile slot, right below the settings storage
       (configuration §7.2.1). Nothing links here; build.rs checks it
       against image_sector::region. */
    IMAGES : ORIGIN = 0x103E0000, LENGTH = 64K
    /* The settings storage (src/storage.rs, crates/padii-store): the last
       64 KB of the 4 MB that this build assumes. Nothing links here;
       build.rs checks it against padii-store. */
    STORAGE : ORIGIN = 0x103F0000, LENGTH = 64K
    RAM   : ORIGIN = 0x20000000, LENGTH = 512K
    /* The crash record (src/crash.rs), at the start of SRAM8, as on the
       RP2040. Not checked against the RP2350 bootrom yet. */
    CRASH : ORIGIN = 0x20080000, LENGTH = 256
    /* The restart hand-off (src/restart.rs, src/handoff.rs): the input
       mode, the slot, the unsaved sections and the game slot across the
       watchdog reset of a mode change. Kept by the reset like the crash
       record. The length is handoff::REGION_LEN. */
    HANDOFF : ORIGIN = 0x20080100, LENGTH = 3072
    SRAM4 : ORIGIN = 0x20080D00, LENGTH = 4K - 256 - 3072
    SRAM5 : ORIGIN = 0x20081000, LENGTH = 4K
}

SECTIONS {
    .start_block : ALIGN(4)
    {
        __start_block_addr = .;
        KEEP(*(.start_block));
        KEEP(*(.boot_info));
    } > FLASH
} INSERT AFTER .vector_table;

_stext = ADDR(.start_block) + SIZEOF(.start_block);

/* The RP binary info (src/build_info.rs, design §10.11): the header is
   in .start_block above, after the image definition; the entries follow
   the code. */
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
    .end_block : ALIGN(4)
    {
        __end_block_addr = .;
        KEEP(*(.end_block));
    } > FLASH
} INSERT AFTER .uninit;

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

ASSERT(__crash_record == 0x20080000, "the crash record moved: update docs/spike-m0.md");

PROVIDE(start_to_end = __end_block_addr - __start_block_addr);
PROVIDE(end_to_start = __start_block_addr - __end_block_addr);

/* No code or data lands in the variants area, the capture log, the
   image region or the storage (see memory-rp2040.x). */
ASSERT(ORIGIN(FLASH) + LENGTH(FLASH) == ORIGIN(VARIANTS), "FLASH must end where the variants area starts");
ASSERT(ORIGIN(VARIANTS) + LENGTH(VARIANTS) == ORIGIN(CAPTURE), "the variants area must end where the capture log starts");
ASSERT(ORIGIN(CAPTURE) + LENGTH(CAPTURE) == ORIGIN(IMAGES), "the capture log must end where the image region starts");
ASSERT(ORIGIN(IMAGES) + LENGTH(IMAGES) == ORIGIN(STORAGE), "the image region must end where the storage starts");
ASSERT(LOADADDR(.data) + SIZEOF(.data) <= ORIGIN(VARIANTS), "the image reaches into the variants area");
ASSERT(__end_block_addr + SIZEOF(.end_block) <= ORIGIN(VARIANTS), "the image reaches into the variants area");

/* The RAM's first byte: the Stats page's RAM row (src/memory.rs). */
__ram_origin = ORIGIN(RAM);

/* The end of the image: the binary info's binary end; the Stats page's
   Firmware row too (src/memory.rs). */
__flash_binary_end = __end_block_addr + SIZEOF(.end_block);

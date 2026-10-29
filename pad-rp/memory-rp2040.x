MEMORY {
    BOOT2 : ORIGIN = 0x10000000, LENGTH = 0x100
    /* The image ends below the settings storage. */
    FLASH : ORIGIN = 0x10000100, LENGTH = 2048K - 0x100 - 64K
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
    HANDOFF : ORIGIN = 0x20040100, LENGTH = 1792
    SRAM4 : ORIGIN = 0x20040800, LENGTH = 4K - 256 - 1792
    SRAM5 : ORIGIN = 0x20041000, LENGTH = 4K
}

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

/* No code or data lands in the storage: FLASH ends where it starts (the
   linker stops an image that overflows FLASH), and the image's last
   section, the .data copy, ends below it. */
ASSERT(ORIGIN(FLASH) + LENGTH(FLASH) == ORIGIN(STORAGE), "FLASH must end where the storage starts");
ASSERT(LOADADDR(.data) + SIZEOF(.data) <= ORIGIN(STORAGE), "the image reaches into the settings storage");

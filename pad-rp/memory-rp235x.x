MEMORY {
    FLASH : ORIGIN = 0x10000000, LENGTH = 4096K
    RAM   : ORIGIN = 0x20000000, LENGTH = 512K
    /* The crash record (src/crash.rs), at the start of SRAM8, as on the
       RP2040. Not checked against the RP2350 bootrom yet. */
    CRASH : ORIGIN = 0x20080000, LENGTH = 256
    SRAM4 : ORIGIN = 0x20080100, LENGTH = 4K - 256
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
} INSERT AFTER .got;

ASSERT(__crash_record == 0x20080000, "the crash record moved: update docs/spike-m0.md");

PROVIDE(start_to_end = __end_block_addr - __start_block_addr);
PROVIDE(end_to_start = __start_block_addr - __end_block_addr);

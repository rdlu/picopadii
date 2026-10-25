MEMORY {
    BOOT2 : ORIGIN = 0x10000000, LENGTH = 0x100
    FLASH : ORIGIN = 0x10000100, LENGTH = 2048K - 0x100
    RAM   : ORIGIN = 0x20000000, LENGTH = 256K
    /* The crash record (src/crash.rs), at the start of SRAM4. The stack
       ends below it, and the bootrom writes only the top of SRAM5 (the
       boot2 copy and its stack) and the USB RAM, in a flash boot and in
       BOOTSEL. Tools read it at this address: do not move it. */
    CRASH : ORIGIN = 0x20040000, LENGTH = 256
    SRAM4 : ORIGIN = 0x20040100, LENGTH = 4K - 256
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
} INSERT AFTER .got;

ASSERT(__crash_record == 0x20040000, "the crash record moved: update docs/spike-m0.md and tools/crash.py");

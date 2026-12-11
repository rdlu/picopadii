MEMORY {
    BOOT2 : ORIGIN = 0x10000000, LENGTH = 0x100
    /* The image ends below the variants area. */
    FLASH : ORIGIN = 0x10000100, LENGTH = 2048K - 0x100 - 64K - 64K - 32K - 128K
    /* The variants area (src/storage.rs, crates/padii-store, 2026-11-11;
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
    /* The settings storage (src/storage.rs, crates/padii-store): the last
       64 KB of the 2 MB flash. It covers the GP2040-CE config at
       0x101F8000, which the first boot formats (configuration §7.3).
       Nothing links here; build.rs checks it against padii-store. */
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

/* The code in RAM (src/ram_text.rs, 2026-11-12; design §10.3.5): core
   0's input pass and USB send, the executor, the timer queue, the time
   driver's interrupt, the critical section, the memory copies, and the
   host port's 1 ms paths on core 1. The boot2 reads the flash with
   command 03h, one bit at a time: an XIP cache miss costs about 1.5 µs,
   and core 1's work evicts core 0's lines from the one 16 KB cache.

   Before .text in the script: the linker gives each input section to the
   first output section that names it, and .text takes `.text.*`. The
   load image is in the flash after the binary info header; .text starts
   after it. `main` (src/main.rs) copies it before any of it runs.
   Section names are `.text.` and the symbol; Rust symbols use the v0
   mangling (`_R...`), with the crate and the path in the name.
   tools/ram-text.py checks the result at each build. */
SECTIONS {
    .ram_text : ALIGN(4)
    {
        __sram_text = .;
        /* Core 0: the input task, the injected presses (inject builds),
           the report encode, the self-timing, the IN endpoint's write. */
        *(.text._R*TaskStorage*___input_task_task*)
        *(.text._R*TaskStorage*___inject_task_task*)
        *(.text._R*6pad_rp4mode*4Mode6encode*)
        *(.text._R*6pad_rp7measure3imp*6Timing*)
        *(.text._R*6pad_rp7capture6driver*EndpointIn*14write_transfer*)
        /* embassy-rp's IN transfer (git main, 2026-12-11): the arm of a
           packet, the data PID, and the transfer state that
           USBCTRL_IRQ moves on after each packet. Not the double-buffer
           code: no endpoint of the pad has two buffers. */
        *(.text._R*10embassy_rp3usb6device*EndpointIn14write_transfer*)
        *(.text._R*10embassy_rp3usb6device*6InXfer7service*)
        *(.text._R*10embassy_rp3usb6device*7OutXfer7service*)
        *(.text._R*10embassy_rp3usb6device*11InXferGuard*)
        *(.text._R*10embassy_rp3usb6device16arm_ep_in_buffer*)
        *(.text._R*10embassy_rp3usb6device17arm_ep_out_buffer*)
        *(.text._R*10embassy_rp3usb6device10ep_control*)
        *(.text._R*10embassy_rp3usb6device11next_in_pid*)
        *(.text._R*10embassy_rp3usb6device12mark_stalled*)
        *(.text._R*10padii_core8pipeline*)
        *(.text._R*10padii_core5merge*)
        *(.text._R*10padii_core6macros*)
        *(.text._R*10padii_core7latency*)
        /* Core 0's Switch Pro identity and the relay's handoff; core 1's
           Switch host decode. */
        *(.text._R*14padii_identity10switch_pro*)
        *(.text._R*14padii_identity3hid3hat*)
        *(.text._R*14padii_identity11switch2_pro12encode_state*)
        *(.text._R*11padii_proto11relay_delay*6Delays6record*)
        *(.text._R*6pad_rp10switch_pro*)
        *(.text._R*6pad_rp5relay*)
        /* The merge's handoff (2026-11-13): core 0's read, core 1's write. */
        *(.text._R*6pad_rp5merge*)
        *(.text._R*6pad_rp11relay_delay*)
        /* Both cores: the executor, the timers, the wakers, the critical
           section (embassy-rp: hardware spinlock 31). */
        *(.text._R*16embassy_executor3raw*8Executor4poll*)
        *(.text._R*16embassy_executor3raw*12SyncExecutor*)
        *(.text._R*16embassy_executor3raw*9wake_task*)
        *(.text._R*16embassy_executor8platform6thread*)
        *(.text.__pender)
        *(.text._R*12embassy_time7instant*)
        *(.text._R*12embassy_time5timer*)
        *(.text._R*24embassy_time_queue_utils*)
        *(.text._embassy_time_schedule_wake)
        *(.text.__embassy_time_queue_item_from_waker)
        *(.text._embassy_time_now)
        *(.text._R*10embassy_rp11time_driver*)
        *(.text._R*10embassy_rp21critical_section_impl*)
        *(.text._critical_section_1_0_*)
        /* embassy-sync 0.9: the waker of the USB interrupt
           (`AtomicWaker` until 2026-12-11), and the lock of a blocking
           mutex, which now has its own flag and is not inlined. */
        *(.text._R*12embassy_sync9waitqueue22critical_section_waker*)
        *(.text._R*12embassy_sync14blocking_mutex3raw*23CriticalSectionRawMutex*)
        *(.text._R*12embassy_sync6signal*)
        *(.text.TIMER_IRQ_0)
        *(.text.USBCTRL_IRQ)
        /* Core 1's host port: the frame interrupt and the frame start,
           the 1 ms line sample and the host task's poll. */
        *(.text.TIMER_IRQ_1)
        *(.text._R*15rp_pio_usb_host3bus*9frame_due*)
        *(.text._R*15rp_pio_usb_host3bus*11frame_guard*)
        *(.text._R*15rp_pio_usb_host8encoding*)
        *(.text._R*12embassy_sync5mutex*)
        *(.text._R*15rp_pio_usb_host3bus*17poll_device_event*)
        *(.text._R*TaskStorage*6pad_rp9host_port10___run_task*)
        *(.text._R*6pad_rp9host_port5clock14watch_executor*)
        *(.text._R*6pad_rp11host_switch*10SwitchHost5input*)
        *(.text._R*6pad_rp10core1_lock*)
        /* Not here: `BusController::wait_for_device_event`. Its pattern
           from 2026-11-12 named the crate with 15 letters
           (`embassy_usb_host` has 16) and never matched. The host-port
           rounds passed with it in the flash, and in RAM it takes 2.4 KB
           from core 0's stack (2026-12-11). */
        /* Core 1's LED frame (2026-11-12, host-port gate 2): the input
           from the snapshot and the composer, and the colour and motion
           functions it calls. Not the task's poll (the config apply, the
           waits). */
        *(.text._R*6pad_rp6lights*5State5frame*)
        *(.text._R*12padii_lights6colour*)
        *(.text._R*12padii_lights6motion*)
        *(.text._R*6pad_rp8snapshot4read*)
        /* The memory copies, the divisions (the RP2040 has no divide
           instruction), the 64-bit shifts and products. */
        *(.text._R*17compiler_builtins3mem6memcpy)
        *(.text.__aeabi_memc*)
        *(.text.__aeabi_memset*)
        *(.text.memcmp)
        *(.text.__aeabi_lmul)
        *(.text.__aeabi_llsl)
        *(.text.__aeabi_llsr)
        *(.text.__aeabi_uidiv*)
        *(.text.__aeabi_idiv*)
        *(.text.__aeabi_uldivmod)
        *(.text.__udivmoddi4)
        *(.text.__udivmodsi4)
        *(.text.__clzsi2)
        *(.text._R*17compiler_builtins3int19specialized_div_rem*)
        . = ALIGN(4);
        __eram_text = .;
    } > RAM AT> FLASH
    __siram_text = LOADADDR(.ram_text);
} INSERT BEFORE .text;

/* Aligned as cortex-m-rt aligns its default _stext; after the load image
   of the code in RAM. */
_stext = ALIGN(LOADADDR(.ram_text) + SIZEOF(.ram_text), ALIGNOF(.text));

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

/* The RAM's first byte: the Stats page's RAM row (src/memory.rs). */
__ram_origin = ORIGIN(RAM);

/* The end of the image: the binary info's binary end; the Stats page's
   Firmware row too (src/memory.rs). */
__flash_binary_end = LOADADDR(.data) + SIZEOF(.data);
ASSERT(ADDR(.boot_info) + SIZEOF(.boot_info) <= ORIGIN(FLASH) + 0x100, "picotool finds the binary info header only in the first 256 bytes after boot2");

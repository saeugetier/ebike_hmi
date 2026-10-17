/* RP2040 memory layout
 * BOOT2: 256-byte second-stage bootloader in the first page of Flash
 * FLASH: remaining 2 MB Flash  (program + read-only data)
 * RAM:   264 KB SRAM
 */
MEMORY {
    BOOT2 : ORIGIN = 0x10000000, LENGTH = 0x100
    FLASH : ORIGIN = 0x10000100, LENGTH = 2048K - 0x100
    RAM   : ORIGIN = 0x20000000, LENGTH = 264K
}

EXTERN(BOOT2_FIRMWARE)

SECTIONS {
    .boot2 ORIGIN(BOOT2) : {
        KEEP(*(.boot2));
    } > BOOT2
} INSERT BEFORE .text;

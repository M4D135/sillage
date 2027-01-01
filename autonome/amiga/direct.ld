ENTRY(entry)
SECTIONS {
 . = 0;
 .text : { KEEP(*(.entry)) *(.text.*5Mpeg2* .text.*6Header* .text.*4Bits* .text.*5Image*) }
 .rodata : { *(.rodata .rodata.*) }
 .suite : { *(.text .text.*) }
 .data : { *(.data .data.*) }
 .bss : { *(.bss .bss.* COMMON) }
 /DISCARD/ : { *(.debug* .comment .note* .eh_frame .eh_frame_hdr) }
}

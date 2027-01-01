| Disquette de test. Lecture seule par trackdisk, sans installation.
.text
.ascii "DOS\0"
.long 0,880
movem.l %d2-%d7/%a2-%a6,-(%sp)
movea.l %a1,%a5
move.l #81920,%d0
move.l #0x10002,%d1
jsr -198(%a6)
tst.l %d0
beq fail
move.l %d0,%a4
move.w #2,28(%a5)
move.l #39936,36(%a5)
move.l %a4,40(%a5)
move.l #1024,44(%a5)
move.l %a5,%a1
jsr -456(%a6)
tst.b %d0
bne release
cmpi.l #39936,32(%a5)
bne release
move.w #9,28(%a5)
clr.l 36(%a5)
move.l %a5,%a1
jsr -456(%a6)
| L'éditeur de liens fournit les adresses à reloger dans le segment de code.
move.l %a4,%a0
lea 1024(%a4),%a2
move.l %a2,%d4
move.l (%a0)+,%d2
subq.w #1,%d2
reloc:
move.l %a2,%a1
adda.l (%a0)+,%a1
add.l %d4,(%a1)
dbra %d2,reloc
| Plus d'appel au système après cette ligne. Toutes les adresses sont privées.
lea 0xdff000,%a6
move.w #0x7fff,0x9a(%a6)
move.w #0x7fff,0x96(%a6)
move.w #0x7fff,0x9c(%a6)
move.l %a4,%sp
adda.l #81920,%sp
jmp (%a2)
release:
move.l #81920,%d0
move.l %a4,%a1
jsr -210(%a6)
fail:
movem.l (%sp)+,%d2-%d7/%a2-%a6
moveq #-1,%d0
rts

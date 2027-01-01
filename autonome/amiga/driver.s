| Liaison 68000 entre le décodeur Rust et l'écran PAL.
.section .entry,"ax"
.global entry
entry:
move.l %a4,%a5
adda.l #31744,%a5
move.l %a4,%a3
adda.l #39936,%a3
move.l %a4,%a2
adda.l #27648,%a2
move.l %a4,%d6
addi.l #46080,%d6
move.l %d6,%d7
addi.l #7680,%d7
move.w #0x010,0x180(%a6)
move.l %a3,-(%sp)
jsr init_session
addq.l #4,%sp
move.w #0x0200,0x100(%a6)
clr.w 0x102(%a6)
clr.w 0x104(%a6)
clr.w 0x1fc(%a6)
move.w #0x3c81,0x8e(%a6)
move.w #0xfcc1,0x90(%a6)
move.w #0x0038,0x92(%a6)
move.w #0x00d0,0x94(%a6)
move.w #0x024,0x180(%a6)
moveq #0,%d5
again:
move.l %d6,-(%sp)
move.l %a5,-(%sp)
move.l %a3,-(%sp)
jsr avance
lea 12(%sp),%sp
tst.l %d0
bmi error
| Un clic maintenu sur le bouton gauche fige l'image.
hold:
btst #6,0xbfe001
beq hold
| Publication de l'image complète entre deux balayages.
waitline:
move.l 4(%a6),%d1
andi.l #0x1ff00,%d1
cmpi.l #0x1000,%d1
bne waitline
move.l %d6,%d2
lea 6(%a2),%a0
moveq #3,%d1
pointers:
move.w %d2,4(%a0)
swap %d2
move.w %d2,(%a0)
swap %d2
addi.l #1920,%d2
addq.l #8,%a0
dbra %d1,pointers
tst.b %d5
bne running
move.l %a2,0x80(%a6)
clr.w 0x88(%a6)
move.w #0x8380,0x96(%a6)
moveq #1,%d5
running:
exg %d6,%d7
bra again
error:
move.w #0x7fff,0x96(%a6)
move.w #0x0200,0x100(%a6)
neg.w %d0
ori.w #0xf00,%d0
move.w %d0,0x180(%a6)
stop:
bra stop
.section .note.GNU-stack,"",@progbits

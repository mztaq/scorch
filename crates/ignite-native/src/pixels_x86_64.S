/* SPDX-License-Identifier: MPL-2.0
 * AVX2. Eight pixels per block for RGBA and sixteen for RGB24.
 */
#ifdef __APPLE__
#define SYMBOL(name) _##name
#else
#define SYMBOL(name) name
#endif
#ifdef _WIN32
#define SRC %rcx
#define DST %rdx
#define COUNT %r8
#else
#define SRC %rdi
#define DST %rsi
#define COUNT %rdx
#endif
.text
.p2align 5
.Lswap_mask:
    .byte 2,1,0,3,6,5,4,7,10,9,8,11,14,13,12,15
    .byte 2,1,0,3,6,5,4,7,10,9,8,11,14,13,12,15
.globl SYMBOL(scorch_swap_rb)
SYMBOL(scorch_swap_rb):
    /* Second argument is the block count for this in-place operation. */
    test DST, DST
    jz 2f
    vmovdqu .Lswap_mask(%rip), %ymm1
1:
    vmovdqu (SRC), %ymm0
    vpshufb %ymm1, %ymm0, %ymm0
    vmovdqu %ymm0, (SRC)
    add $32, SRC
    dec DST
    jnz 1b
2:
    vzeroupper
    ret

.p2align 4
.globl SYMBOL(scorch_duplicate_rgba)
SYMBOL(scorch_duplicate_rgba):
    test COUNT, COUNT
    jz 2f
1:
    /* Permute 64-bit pairs so lane-local unpack preserves pixel order. */
    vpermq $0xd8, (SRC), %ymm0
    vpunpckldq %ymm0, %ymm0, %ymm1
    vpunpckhdq %ymm0, %ymm0, %ymm2
    vmovdqu %ymm1, (DST)
    vmovdqu %ymm2, 32(DST)
    add $32, SRC
    add $64, DST
    dec COUNT
    jnz 1b
2:
    vzeroupper
    ret
.p2align 5
.Lrgb_mask:
    .byte 0,1,2,128,3,4,5,128,6,7,8,128,9,10,11,128
    .byte 0,1,2,128,3,4,5,128,6,7,8,128,9,10,11,128
.globl SYMBOL(scorch_expand_rgb)
SYMBOL(scorch_expand_rgb):
    test COUNT, COUNT
    jz 2f
    vmovdqu .Lrgb_mask(%rip), %ymm4
    vpcmpeqd %ymm5, %ymm5, %ymm5
    vpslld $24, %ymm5, %ymm5
.p2align 4
1:
    /* Build four 12-byte lanes. Shift the final load to stay in [0,48). */
    vmovdqu (SRC), %xmm0
    vmovdqu 24(SRC), %xmm1
    vmovdqu 32(SRC), %xmm2
    vinserti128 $1, 12(SRC), %ymm0, %ymm0
    vpsrldq $4, %xmm2, %xmm2
    vinserti128 $1, %xmm2, %ymm1, %ymm1
    vpshufb %ymm4, %ymm0, %ymm0
    vpshufb %ymm4, %ymm1, %ymm1
    vpor %ymm5, %ymm0, %ymm0
    vpor %ymm5, %ymm1, %ymm1
    vmovdqu %ymm0, (DST)
    vmovdqu %ymm1, 32(DST)
    add $48, SRC
    add $64, DST
    dec COUNT
    jnz 1b
2:
    vzeroupper
    ret
#ifdef __ELF__
.section .note.GNU-stack,"",@progbits
#endif

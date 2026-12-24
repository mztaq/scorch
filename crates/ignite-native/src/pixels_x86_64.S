/* SPDX-License-Identifier: MPL-2.0
 * AVX2. Each input block contains eight pixels. No alignment required.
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
#ifdef __ELF__
.section .note.GNU-stack,"",@progbits
#endif

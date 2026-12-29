/* SPDX-License-Identifier: MPL-2.0
 * AVX2. Eight pixels per block for RGBA and sixteen for decoded images.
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
    cmp $4, DST
    jb 1f
    /* Reorder four independent blocks per branch. Never overlap the
     * tail with a completed block: a second swap would undo the first. */
.p2align 4
3:
    vmovdqu (SRC), %ymm0
    vmovdqu 32(SRC), %ymm2
    vmovdqu 64(SRC), %ymm3
    vmovdqu 96(SRC), %ymm4
    vpshufb %ymm1, %ymm0, %ymm0
    vpshufb %ymm1, %ymm2, %ymm2
    vpshufb %ymm1, %ymm3, %ymm3
    vpshufb %ymm1, %ymm4, %ymm4
    vmovdqu %ymm0, (SRC)
    vmovdqu %ymm2, 32(SRC)
    vmovdqu %ymm3, 64(SRC)
    vmovdqu %ymm4, 96(SRC)
    add $128, SRC
    sub $4, DST
    cmp $4, DST
    jae 3b
    test DST, DST
    jz 2f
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
.Lrgb_first:
    .long 0,1,2,3,3,4,5,6
.Lrgb_last:
    .long 2,3,4,5,5,6,7,7
.Lrgb_mask:
    .byte 0,1,2,128,3,4,5,128,6,7,8,128,9,10,11,128
    .byte 0,1,2,128,3,4,5,128,6,7,8,128,9,10,11,128
.Lrgb_middle:
    .byte 4,5,6,128,7,8,9,128,10,11,12,128,13,14,15,128
    .byte 0,1,2,128,3,4,5,128,6,7,8,128,9,10,11,128
/* (base, pixels): the decoder initialized the first 3*n bytes of a
 * 4*n allocation. Expand backwards. For pixel i, dst >= src, so once
 * both overlapping loads have retired neither store can damage unread
 * triples. No padding or initialized byte past 3*n is required. */
.p2align 5
.globl SYMBOL(scorch_rgb_in_place)
SYMBOL(scorch_rgb_in_place):
    lea (DST,DST,2), %r10
    add SRC, %r10
    lea (SRC,DST,4), %r11
    /* Keep small images on the bounded permutation loop. */
    lea -2048(DST), %r9
    cmp $16, DST
    jb 2f
    vmovdqu .Lrgb_first(%rip), %ymm2
    vmovdqu .Lrgb_last(%rip), %ymm3
    vmovdqu .Lrgb_mask(%rip), %ymm4
    vpcmpeqd %ymm5, %ymm5, %ymm5
    vpslld $24, %ymm5, %ymm5
.p2align 5
1:
    vpermd -48(%r10), %ymm2, %ymm0
    vpermd -32(%r10), %ymm3, %ymm1
    vpshufb %ymm4, %ymm0, %ymm0
    vpshufb %ymm4, %ymm1, %ymm1
    vpor %ymm5, %ymm0, %ymm0
    vpor %ymm5, %ymm1, %ymm1
    vmovdqu %ymm0, -64(%r11)
    vmovdqu %ymm1, -32(%r11)
    sub $48, %r10
    sub $64, %r11
    sub $16, DST
    /* Above 8 MiB stay on bounded loads to limit read traffic. */
    cmp $2095104, %r9
    ja 6f
    cmp $63488, %r9
    jbe 7f
    jmp 8f
6:
    cmp $16, DST
    jae 1b
    jmp 2f
7:
    /* Leave the ends bounded. Inside the buffer the final four bytes
     * of each load are ignored, and the two RGB triples before a block
     * provide the four readable bytes needed for lane alignment. */
    /* Only enter after the first bounded block. The next pass, if
     * present, is the last 16 or 17 pixels and must be bounded. */
    mov $-1, %r9
    vmovdqu .Lrgb_middle(%rip), %ymm2
.p2align 5
5:
    vmovdqu -52(%r10), %ymm0
    vmovdqu -28(%r10), %ymm1
    vpshufb %ymm2, %ymm0, %ymm0
    vpshufb %ymm2, %ymm1, %ymm1
    vpor %ymm5, %ymm0, %ymm0
    vpor %ymm5, %ymm1, %ymm1
    vmovdqu %ymm0, -64(%r11)
    vmovdqu %ymm1, -32(%r11)
    sub $48, %r10
    sub $64, %r11
    sub $16, DST
    cmp $18, DST
    jae 5b
    vmovdqu .Lrgb_first(%rip), %ymm2
    jmp 6b
8:
    /* For large photos, hide shuffle latency across 4 vectors.
     * The first bounded block leaves four readable bytes above the
     * source. Leave at least two pixels below each interior load.
     * Finish with bounded loads for the remaining prefix. */
    vmovdqu .Lrgb_middle(%rip), %ymm4
    mov $-1, %r9
.p2align 5
9:
    vmovdqu -28(%r10), %ymm0
    vmovdqu -52(%r10), %ymm1
    vmovdqu -76(%r10), %ymm2
    vmovdqu -100(%r10), %ymm3
    vpshufb %ymm4, %ymm0, %ymm0
    vpshufb %ymm4, %ymm1, %ymm1
    vpshufb %ymm4, %ymm2, %ymm2
    vpshufb %ymm4, %ymm3, %ymm3
    vpor %ymm5, %ymm0, %ymm0
    vpor %ymm5, %ymm1, %ymm1
    vpor %ymm5, %ymm2, %ymm2
    vpor %ymm5, %ymm3, %ymm3
    vmovdqu %ymm0, -32(%r11)
    vmovdqu %ymm1, -64(%r11)
    vmovdqu %ymm2, -96(%r11)
    vmovdqu %ymm3, -128(%r11)
    sub $96, %r10
    sub $128, %r11
    sub $32, DST
    cmp $34, DST
    jae 9b
    vmovdqu .Lrgb_first(%rip), %ymm2
    vmovdqu .Lrgb_last(%rip), %ymm3
    vmovdqu .Lrgb_mask(%rip), %ymm4
    jmp 6b
2:
    /* A partial prefix cannot overlap an already expanded block. */
    test DST, DST
    jz 4f
3:
    movzwl -3(%r10), %eax
    movzbl -1(%r10), %r9d
    shl $16, %r9d
    or %r9d, %eax
    or $0xff000000, %eax
    mov %eax, -4(%r11)
    sub $3, %r10
    sub $4, %r11
    dec DST
    jnz 3b
4:
    vzeroupper
    ret

.p2align 5
.globl SYMBOL(scorch_expand_rgb)
SYMBOL(scorch_expand_rgb):
    test COUNT, COUNT
    jz 2f
    vmovdqu .Lrgb_first(%rip), %ymm2
    vmovdqu .Lrgb_last(%rip), %ymm3
    vmovdqu .Lrgb_mask(%rip), %ymm4
    vpcmpeqd %ymm5, %ymm5, %ymm5
    vpslld $24, %ymm5, %ymm5
    /* Use the interior shuffle for 8..256 KiB of RGBA output.
     * Keep the original loop for icons and large streaming images. */
    lea -128(COUNT), %r10
    cmp $3968, %r10
    ja 1f
    /* Bound the first and last eight pixels with VPERMD. Every
     * interior 24-byte group then has four readable bytes on both
     * sides. Offset by -4 so the lane boundary splits two RGB
     * triples cleanly, avoiding all interior cross-lane shuffles. */
    vpermd (SRC), %ymm2, %ymm0
    vmovdqu .Lrgb_middle(%rip), %ymm2
    vpshufb %ymm4, %ymm0, %ymm0
    vpor %ymm5, %ymm0, %ymm0
    vmovdqu %ymm0, (DST)
    add $24, SRC
    add $32, DST
    dec COUNT
.p2align 5
3:
    vmovdqu -4(SRC), %ymm0
    vmovdqu 20(SRC), %ymm1
    vpshufb %ymm2, %ymm0, %ymm0
    vpshufb %ymm2, %ymm1, %ymm1
    vpor %ymm5, %ymm0, %ymm0
    vpor %ymm5, %ymm1, %ymm1
    vmovdqu %ymm0, (DST)
    vmovdqu %ymm1, 32(DST)
    add $48, SRC
    add $64, DST
    dec COUNT
    jnz 3b
    vpermd -8(SRC), %ymm3, %ymm1
    vpshufb %ymm4, %ymm1, %ymm1
    vpor %ymm5, %ymm1, %ymm1
    vmovdqu %ymm1, (DST)
    vzeroupper
    ret
.p2align 4
1:
    /* Two bounded loads cover [0,32) and [16,48). Align four RGB
     * groups at 0,12,24,36. The shuffle ignores each fourth dword. */
    vpermd (SRC), %ymm2, %ymm0
    vpermd 16(SRC), %ymm3, %ymm1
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

/* Convert RGBA to premultiplied BGRA in one pass. Interleave the
 * red/blue swap with zero-extension. The other word lanes hold G and A.
 * Use only YMM0..5, which are volatile on Windows as well as SysV. */
.p2align 5
.Lblue_red:
    .byte 2,128,0,128,6,128,4,128,10,128,8,128,14,128,12,128
    .byte 2,128,0,128,6,128,4,128,10,128,8,128,14,128,12,128
.Laa:
    .byte 3,128,3,128,7,128,7,128,11,128,11,128,15,128,15,128
    .byte 3,128,3,128,7,128,7,128,11,128,11,128,15,128,15,128
.Lbias:
    .short 128
.Lfactor:
    .short 257
.p2align 4
.globl SYMBOL(scorch_swap_premultiply)
SYMBOL(scorch_swap_premultiply):
    test DST, DST
    jz 3f
    vpcmpeqd %ymm1, %ymm1, %ymm1
    vpslld $24, %ymm1, %ymm1
    vpbroadcastw .Lbias(%rip), %ymm4
    vpbroadcastw .Lfactor(%rip), %ymm5
1:
    vmovdqu (SRC), %ymm0
    vptest %ymm1, %ymm0
    jc 4f
    jnz .Lswap_mixed
    /* Transparent black clears any hidden RGB. */
    vpxor %ymm0, %ymm0, %ymm0
    vmovdqu %ymm0, (SRC)
    add $32, SRC
    dec DST
    jnz 1b
    jmp 3f
.Lswap_mixed:
    vpshufb .Laa(%rip), %ymm0, %ymm2
    vpshufb .Lblue_red(%rip), %ymm0, %ymm3
    vpor %ymm1, %ymm0, %ymm0
    vpsrlw $8, %ymm0, %ymm0
    /* The alpha lane becomes round(255 * A / 255), preserving A. */
    vpmullw %ymm2, %ymm3, %ymm3
    vpmullw %ymm2, %ymm0, %ymm0
    vpaddw %ymm4, %ymm3, %ymm3
    vpaddw %ymm4, %ymm0, %ymm0
    vpmulhuw %ymm5, %ymm3, %ymm3
    vpmulhuw %ymm5, %ymm0, %ymm0
    vpsllw $8, %ymm0, %ymm0
    vpor %ymm3, %ymm0, %ymm0
2:
    vmovdqu %ymm0, (SRC)
    add $32, SRC
    dec DST
    jnz 1b
3:
    vzeroupper
    ret
4:
    vpshufb .Lswap_mask(%rip), %ymm0, %ymm0
    vmovdqu %ymm0, (SRC)
    add $32, SRC
    dec DST
    jz 3b
    cmp $4, DST
    jb 1b
    /* Probe whole groups after the first opaque block. Reuse
     * both rounding registers until the next mixed group. */
.p2align 4
.Lswap_opaque:
    vmovdqu (SRC), %ymm0
    vmovdqu 32(SRC), %ymm2
    vmovdqu 64(SRC), %ymm3
    vmovdqu 96(SRC), %ymm4
    vpand %ymm2, %ymm0, %ymm5
    vpand %ymm3, %ymm5, %ymm5
    vpand %ymm4, %ymm5, %ymm5
    vptest %ymm1, %ymm5
    jnc .Lswap_restore
    vmovdqu .Lswap_mask(%rip), %ymm5
    vpshufb %ymm5, %ymm0, %ymm0
    vpshufb %ymm5, %ymm3, %ymm3
    vpshufb %ymm5, %ymm2, %ymm2
    vpshufb %ymm5, %ymm4, %ymm4
    vmovdqu %ymm0, (SRC)
    vmovdqu %ymm2, 32(SRC)
    vmovdqu %ymm3, 64(SRC)
    vmovdqu %ymm4, 96(SRC)
    add $128, SRC
    sub $4, DST
    cmp $4, DST
    jae .Lswap_opaque
    test DST, DST
    jz 3b
.Lswap_restore:
    vpbroadcastw .Lbias(%rip), %ymm4
    vpbroadcastw .Lfactor(%rip), %ymm5
    jmp 1b

/* Canvas readback with forced opaque alpha. Choose the permutation
 * once outside the loop, so BGRA and RGBA share a single store per block. */
.p2align 4
.globl SYMBOL(scorch_force_opaque)
SYMBOL(scorch_force_opaque):
    test DST, DST
    jz 4f
    vpcmpeqd %ymm1, %ymm1, %ymm1
    vpslld $24, %ymm1, %ymm1
    test COUNT, COUNT
    jnz 2f
    cmp $4, DST
    jb 1f
    /* Keep four independent groups in flight. Disjoint stores also
     * preserve the exact range for unaligned texture subregions. */
.p2align 4
5:
    vpor (SRC), %ymm1, %ymm0
    vpor 32(SRC), %ymm1, %ymm3
    vpor 64(SRC), %ymm1, %ymm4
    vpor 96(SRC), %ymm1, %ymm5
    vmovdqu %ymm0, (SRC)
    vmovdqu %ymm3, 32(SRC)
    vmovdqu %ymm4, 64(SRC)
    vmovdqu %ymm5, 96(SRC)
    add $128, SRC
    sub $4, DST
    cmp $4, DST
    jae 5b
    test DST, DST
    jz 4f
1:
    vpor (SRC), %ymm1, %ymm0
    vmovdqu %ymm0, (SRC)
    add $32, SRC
    dec DST
    jnz 1b
    jmp 4f
2:
    vmovdqu .Lswap_mask(%rip), %ymm2
    cmp $4, DST
    jb 3f
.p2align 4
6:
    vpor (SRC), %ymm1, %ymm0
    vpor 32(SRC), %ymm1, %ymm3
    vpor 64(SRC), %ymm1, %ymm4
    vpor 96(SRC), %ymm1, %ymm5
    vpshufb %ymm2, %ymm0, %ymm0
    vpshufb %ymm2, %ymm3, %ymm3
    vpshufb %ymm2, %ymm4, %ymm4
    vpshufb %ymm2, %ymm5, %ymm5
    vmovdqu %ymm0, (SRC)
    vmovdqu %ymm3, 32(SRC)
    vmovdqu %ymm4, 64(SRC)
    vmovdqu %ymm5, 96(SRC)
    add $128, SRC
    sub $4, DST
    cmp $4, DST
    jae 6b
    test DST, DST
    jz 4f
3:
    vpor (SRC), %ymm1, %ymm0
    vpshufb %ymm2, %ymm0, %ymm0
    vmovdqu %ymm0, (SRC)
    add $32, SRC
    dec DST
    jnz 3b
4:
    vzeroupper
    ret

/* L8 and LA8. Expand four or eight source bytes per 128-bit lane.
 * The grayscale masks copy luma into all three color channels. */
.p2align 5
.Lgray:
    .byte 0,0,0,128,1,1,1,128,2,2,2,128,3,3,3,128
    .byte 4,4,4,128,5,5,5,128,6,6,6,128,7,7,7,128
.Lgray_alpha:
    .byte 0,0,0,1,2,2,2,3,4,4,4,5,6,6,6,7
    .byte 8,8,8,9,10,10,10,11,12,12,12,13,14,14,14,15
.globl SYMBOL(scorch_expand_l8)
SYMBOL(scorch_expand_l8):
    test COUNT, COUNT
    jz 2f
    vmovdqu .Lgray(%rip), %ymm4
    vpcmpeqd %ymm5, %ymm5, %ymm5
    vpslld $24, %ymm5, %ymm5
1:
    vpbroadcastq (SRC), %ymm0
    vpbroadcastq 8(SRC), %ymm1
    vpshufb %ymm4, %ymm0, %ymm0
    vpshufb %ymm4, %ymm1, %ymm1
    vpor %ymm5, %ymm0, %ymm0
    vpor %ymm5, %ymm1, %ymm1
    vmovdqu %ymm0, (DST)
    vmovdqu %ymm1, 32(DST)
    add $16, SRC
    add $64, DST
    dec COUNT
    jnz 1b
2:
    vzeroupper
    ret

.p2align 4
.globl SYMBOL(scorch_expand_la8)
SYMBOL(scorch_expand_la8):
    test COUNT, COUNT
    jz 2f
    vmovdqu .Lgray_alpha(%rip), %ymm4
1:
    vbroadcasti128 (SRC), %ymm0
    vbroadcasti128 16(SRC), %ymm1
    vpshufb %ymm4, %ymm0, %ymm0
    vpshufb %ymm4, %ymm1, %ymm1
    vmovdqu %ymm0, (DST)
    vmovdqu %ymm1, 32(DST)
    add $32, SRC
    add $64, DST
    dec COUNT
    jnz 1b
2:
    vzeroupper
    ret

/* The image crate rounds 16-bit channels with (x + 128) / 257.
 * For t = min(x + 128, 65535), the high byte of t - (t >> 8)
 * is exactly that quotient. Saturation only affects results already 255.
 * Keep the result in the high byte for the grayscale shuffles. */
.macro round16 offset, data, tmp
    vpaddusw \offset(SRC), %ymm5, \data
    vpsrlw $8, \data, \tmp
    vpsubw \tmp, \data, \data
.endm
.p2align 5
.Lgray16:
    .byte 1,1,1,128,3,3,3,128,5,5,5,128,7,7,7,128
    .byte 9,9,9,128,11,11,11,128,13,13,13,128,15,15,15,128
.Lgray_alpha16:
    .byte 1,1,1,3,5,5,5,7,9,9,9,11,13,13,13,15
    .byte 1,1,1,3,5,5,5,7,9,9,9,11,13,13,13,15
.globl SYMBOL(scorch_expand_l16)
SYMBOL(scorch_expand_l16):
    test COUNT, COUNT
    jz 2f
    vpbroadcastw .Lbias(%rip), %ymm5
    vmovdqu .Lgray16(%rip), %ymm4
    vpcmpeqd %ymm3, %ymm3, %ymm3
    vpslld $24, %ymm3, %ymm3
1:
    round16 0, %ymm0, %ymm2
    vperm2i128 $0x11, %ymm0, %ymm0, %ymm1
    vperm2i128 $0x00, %ymm0, %ymm0, %ymm0
    vpshufb %ymm4, %ymm0, %ymm0
    vpshufb %ymm4, %ymm1, %ymm1
    vpor %ymm3, %ymm0, %ymm0
    vpor %ymm3, %ymm1, %ymm1
    vmovdqu %ymm0, (DST)
    vmovdqu %ymm1, 32(DST)
    add $32, SRC
    add $64, DST
    dec COUNT
    jnz 1b
2:
    vzeroupper
    ret

.p2align 4
.globl SYMBOL(scorch_expand_la16)
SYMBOL(scorch_expand_la16):
    test COUNT, COUNT
    jz 2f
    vpbroadcastw .Lbias(%rip), %ymm5
    vmovdqu .Lgray_alpha16(%rip), %ymm4
1:
    round16 0, %ymm0, %ymm2
    round16 32, %ymm1, %ymm3
    vpshufb %ymm4, %ymm0, %ymm0
    vpshufb %ymm4, %ymm1, %ymm1
    vmovdqu %ymm0, (DST)
    vmovdqu %ymm1, 32(DST)
    add $64, SRC
    add $64, DST
    dec COUNT
    jnz 1b
2:
    vzeroupper
    ret

/* Pack 32 consecutive channels. vpackuswb operates lane-wise, so
 * exchange the two middle 64-bit groups to restore the input order. */
.macro pack32 first, second, data, tmp
    round16 \first, \data, %ymm4
    round16 \second, \tmp, %ymm4
    vpsrlw $8, \data, \data
    vpsrlw $8, \tmp, \tmp
    vpackuswb \tmp, \data, \data
    vpermq $0xd8, \data, \data
.endm
.p2align 4
.globl SYMBOL(scorch_expand_rgba16)
SYMBOL(scorch_expand_rgba16):
    test COUNT, COUNT
    jz 2f
    vpbroadcastw .Lbias(%rip), %ymm5
1:
    pack32 0, 32, %ymm0, %ymm2
    pack32 64, 96, %ymm1, %ymm3
    vmovdqu %ymm0, (DST)
    vmovdqu %ymm1, 32(DST)
    add $128, SRC
    add $64, DST
    dec COUNT
    jnz 1b
2:
    vzeroupper
    ret

.p2align 4
.globl SYMBOL(scorch_expand_rgb16)
SYMBOL(scorch_expand_rgb16):
    test COUNT, COUNT
    jz 2f
    vpbroadcastw .Lbias(%rip), %ymm5
    vpcmpeqd %ymm3, %ymm3, %ymm3
    vpslld $24, %ymm3, %ymm3
1:
    /* Narrow exactly 96 bytes to three 16-byte groups, then assemble
     * the four RGB triples per lane at offsets 0, 12, 24 and 36. */
    pack32 0, 32, %ymm0, %ymm1
    round16 64, %ymm2, %ymm4
    vpsrlw $8, %ymm2, %ymm2
    vextracti128 $1, %ymm2, %xmm4
    vpackuswb %xmm4, %xmm2, %xmm2
    vextracti128 $1, %ymm0, %xmm1
    vpalignr $12, %xmm0, %xmm1, %xmm4
    vinserti128 $1, %xmm4, %ymm0, %ymm0
    vpalignr $8, %xmm1, %xmm2, %xmm1
    vpsrldq $4, %xmm2, %xmm2
    vinserti128 $1, %xmm2, %ymm1, %ymm1
    vpshufb .Lrgb_mask(%rip), %ymm0, %ymm0
    vpshufb .Lrgb_mask(%rip), %ymm1, %ymm1
    vpor %ymm3, %ymm0, %ymm0
    vpor %ymm3, %ymm1, %ymm1
    vmovdqu %ymm0, (DST)
    vmovdqu %ymm1, 32(DST)
    add $96, SRC
    add $64, DST
    dec COUNT
    jnz 1b
2:
    vzeroupper
    ret
/* LA8 and LA16 -> premultiplied RGBA8. One multiplication per
 * pixel before replicating luma. Keep the AND of all alpha bytes
 * across blocks to report opacity without rereading the output. */
.macro store_luma_alpha shift, high, low
    vpand %ymm0, %ymm3, %ymm3
    vpsrlw \shift, %ymm0, %ymm1
    vpsllw \shift, %ymm1, %ymm2
    vpxor %ymm2, %ymm0, %ymm0
    vpmullw %ymm1, %ymm0, %ymm0
    vpaddw %ymm5, %ymm0, %ymm0
    vpsrlw \shift, %ymm0, %ymm1
    vpaddw %ymm1, %ymm0, %ymm0
    vpsrlw \shift, %ymm0, %ymm0
    vpor %ymm2, %ymm0, %ymm0
    vperm2i128 \high, %ymm0, %ymm0, %ymm1
    vperm2i128 \low, %ymm0, %ymm0, %ymm0
    vpshufb .Lgray_alpha(%rip), %ymm0, %ymm0
    vpshufb .Lgray_alpha(%rip), %ymm1, %ymm1
    vmovdqu %ymm0, (DST)
    vmovdqu %ymm1, 32(DST)
    add $64, DST
.endm

.p2align 4
.globl SYMBOL(scorch_decode_la8)
SYMBOL(scorch_decode_la8):
    vpcmpeqd %ymm3, %ymm3, %ymm3
    test COUNT, COUNT
    jz 3f
    vpbroadcastw .Lbias(%rip), %ymm5
1:
    vmovdqu (SRC), %ymm0
    store_luma_alpha $8, $0x11, $0x00
    add $32, SRC
    dec COUNT
    jnz 1b
    jmp 3f

.p2align 4
.globl SYMBOL(scorch_decode_la16)
SYMBOL(scorch_decode_la16):
    vpcmpeqd %ymm3, %ymm3, %ymm3
    test COUNT, COUNT
    jz 3f
    vpbroadcastw .Lbias(%rip), %ymm5
2:
    /* Quantize both channels before multiplication, like image::to_rgba8. */
    pack32 0, 32, %ymm0, %ymm1
    store_luma_alpha $8, $0x11, $0x00
    add $64, SRC
    dec COUNT
    jnz 2b
3:
    xor %eax, %eax
    vpcmpeqd %ymm0, %ymm0, %ymm0
    vpsllw $8, %ymm0, %ymm0
    vptest %ymm0, %ymm3
    setc %al
    vzeroupper
    ret

/* 2x nearest-neighbor RGBA. COUNT is width in pixels. Both destination
 * rows receive the same registers, with no intermediate row or reread. */
#ifdef _WIN32
#define HEIGHT %r9
#else
#define HEIGHT %rcx
#endif
.p2align 4
.globl SYMBOL(scorch_scale2_rgba)
SYMBOL(scorch_scale2_rgba):
    test HEIGHT, HEIGHT
    jz 5f
1:
    lea (DST,COUNT,8), %r10
    mov COUNT, %r11
    cmp $8, %r11
    jb 3f
2:
    vpermq $0xd8, (SRC), %ymm0
    vpunpckldq %ymm0, %ymm0, %ymm1
    vpunpckhdq %ymm0, %ymm0, %ymm2
    vmovdqu %ymm1, (DST)
    vmovdqu %ymm2, 32(DST)
    vmovdqu %ymm1, (%r10)
    vmovdqu %ymm2, 32(%r10)
    add $32, SRC
    add $64, DST
    add $64, %r10
    sub $8, %r11
    cmp $8, %r11
    jae 2b
3:
    test %r11, %r11
    jz 4f
    /* Exactly four readable bytes even for the last pixel of a page. */
    vpbroadcastd (SRC), %xmm0
    vmovq %xmm0, (DST)
    vmovq %xmm0, (%r10)
    add $4, SRC
    add $8, DST
    add $8, %r10
    dec %r11
    jnz 3b
4:
    mov %r10, DST
    dec HEIGHT
    jnz 1b
5:
    vzeroupper
    ret

/* Out-of-place RGBA for the decoder. Each iteration emits eight pixels
 * directly into their final allocation. Keep the opacity result in eax
 * across blocks, including mixed opaque and translucent runs. */
.macro emit_rgba shift, zero, step
    vptest %ymm3, %ymm0
    jc 2f
    mov \zero, %eax
    jz 4f
    /* Separate RB and GA into 16-bit channels. Alpha is scaled from
     * 255 so it survives the same rounded multiply as the color lanes. */
    vpshufb .Laa(%rip), %ymm0, %ymm2
    vpsllw \shift, %ymm0, %ymm1
    vpor %ymm3, %ymm0, %ymm0
    vpsrlw \shift, %ymm1, %ymm1
    vpsrlw \shift, %ymm0, %ymm0
    vpmullw %ymm2, %ymm1, %ymm1
    vpmullw %ymm2, %ymm0, %ymm0
    vpaddw %ymm5, %ymm1, %ymm1
    vpaddw %ymm5, %ymm0, %ymm0
    vpbroadcastw .Lfactor(%rip), %ymm4
    vpmulhuw %ymm4, %ymm1, %ymm1
    vpmulhuw %ymm4, %ymm0, %ymm0
    vpsllw \shift, %ymm0, %ymm0
    vpor %ymm1, %ymm0, %ymm0
2:
    vmovdqu %ymm0, (DST)
    add \step, DST
    dec COUNT
    jnz 1b
3:
    vzeroupper
    ret
4:
    vpxor %ymm0, %ymm0, %ymm0
    jmp 2b
.endm

/* The first animated frame already owns its buffer. Later frames use
 * this leaf to combine premultiplication with appending to the raster. */
.p2align 4
.globl SYMBOL(scorch_append_rgba8)
SYMBOL(scorch_append_rgba8):
    mov $1, %eax
    test COUNT, COUNT
    jz 3f
    vpcmpeqd %ymm3, %ymm3, %ymm3
    vpslld $24, %ymm3, %ymm3
    /* Batch 32 opaque pixels at a time while both buffers fit in
     * 32 KiB. For larger frames the streaming eight-pixel loop wins
     * on Zen 3. A mixed group also falls back before any stores.
     * Unsigned range check for 4..512 inclusive, in 32-byte blocks. */
    lea -4(COUNT), %r10
    cmp $508, %r10
    ja 6f
.p2align 4
5:
    vmovdqu (SRC), %ymm0
    vmovdqu 32(SRC), %ymm1
    vmovdqu 64(SRC), %ymm2
    vmovdqu 96(SRC), %ymm4
    vpand %ymm0, %ymm1, %ymm5
    vpand %ymm2, %ymm5, %ymm5
    vpand %ymm4, %ymm5, %ymm5
    vptest %ymm3, %ymm5
    jnc 6f
    vmovdqu %ymm0, (DST)
    vmovdqu %ymm1, 32(DST)
    vmovdqu %ymm2, 64(DST)
    vmovdqu %ymm4, 96(DST)
    add $128, SRC
    add $128, DST
    sub $4, COUNT
    cmp $4, COUNT
    jae 5b
    test COUNT, COUNT
    jz 3f
6:
    vpbroadcastw .Lbias(%rip), %ymm5
.p2align 5
1:
    vmovdqu (SRC), %ymm0
    add $32, SRC
    emit_rgba $8, $0, $32

/* Static RGBA16 must round each channel before premultiplication.
 * pack32 consumes exactly 64 bytes, restoring channel order across lanes. */
.p2align 4
.globl SYMBOL(scorch_decode_rgba16)
SYMBOL(scorch_decode_rgba16):
    mov $1, %eax
    test COUNT, COUNT
    jz 3f
    vpcmpeqd %ymm3, %ymm3, %ymm3
    vpslld $24, %ymm3, %ymm3
    vpbroadcastw .Lbias(%rip), %ymm5
1:
    pack32 0, 32, %ymm0, %ymm1
    add $64, SRC
    emit_rgba $8, $0, $32

/* Vertical flip for tightly packed RGBA readback. SRC is the top row,
 * DST holds the byte stride, COUNT is the image height. Swap disjoint
 * rows in registers. Unlike conversion, the tail cannot overlap a block
 * that has already been swapped. */
.p2align 4
.globl SYMBOL(scorch_flip_rgba8)
SYMBOL(scorch_flip_rgba8):
    cmp $2, COUNT
    jb 6f
    lea -1(COUNT), %r10
    imul DST, %r10
    add SRC, %r10
    shr $1, COUNT
1:
    xor %eax, %eax
    mov DST, %r11
    cmp $64, %r11
    jb 3f
.p2align 4
2:
    vmovdqu (SRC,%rax), %ymm0
    vmovdqu 32(SRC,%rax), %ymm1
    vmovdqu (%r10,%rax), %ymm2
    vmovdqu 32(%r10,%rax), %ymm3
    vmovdqu %ymm2, (SRC,%rax)
    vmovdqu %ymm3, 32(SRC,%rax)
    vmovdqu %ymm0, (%r10,%rax)
    vmovdqu %ymm1, 32(%r10,%rax)
    add $64, %rax
    sub $64, %r11
    cmp $64, %r11
    jae 2b
3:
    test $32, %r11
    jz 4f
    vmovdqu (SRC,%rax), %ymm0
    vmovdqu (%r10,%rax), %ymm1
    vmovdqu %ymm1, (SRC,%rax)
    vmovdqu %ymm0, (%r10,%rax)
    add $32, %rax
4:
    test $16, %r11
    jz 5f
    vmovdqu (SRC,%rax), %xmm0
    vmovdqu (%r10,%rax), %xmm1
    vmovdqu %xmm1, (SRC,%rax)
    vmovdqu %xmm0, (%r10,%rax)
    add $16, %rax
5:
    cmp DST, %rax
    je 7f
    vmovd (SRC,%rax), %xmm0
    vmovd (%r10,%rax), %xmm1
    vmovd %xmm1, (SRC,%rax)
    vmovd %xmm0, (%r10,%rax)
    add $4, %rax
    jmp 5b
7:
    add DST, SRC
    sub DST, %r10
    dec COUNT
    jnz 1b
6:
    vzeroupper
    ret
/* RGBA8 readback. COUNT carries flags here: bit 0 swaps red/blue,
 * bit 1 forces alpha after conversion. DST counts 32-byte groups.
 * Compute floor((255*c + floor(a/2)) / a). All numerators fit u16
 * and are exact as floats. A non-integral quotient is at least 1/a
 * from either integer, larger than an f32 ulp (<= 65025*2^-23/a).
 * Keep the low eight bits even for non-premultiplied input c > a. */
.p2align 5
.Lreadback_alpha:
    .long 0xff000000,0xff000000,0xff000000,0xff000000
    .long 0xff000000,0xff000000,0xff000000,0xff000000
.macro recover_channel shift
    vpsrld \shift, %ymm0, %ymm4
    vpand %ymm3, %ymm4, %ymm4
    vpmullw %ymm3, %ymm4, %ymm4
    vpaddd %ymm2, %ymm4, %ymm4
    vcvtdq2ps %ymm4, %ymm4
    vdivps %ymm1, %ymm4, %ymm4
    vcvttps2dq %ymm4, %ymm4
    vpand %ymm3, %ymm4, %ymm4
    vpslld \shift, %ymm4, %ymm4
    vpor %ymm4, %ymm5, %ymm5
.endm

.p2align 5
.globl SYMBOL(scorch_unmultiply)
SYMBOL(scorch_unmultiply):
    test DST, DST
    jz 6f
    vpcmpeqd %ymm3, %ymm3, %ymm3
    vpsrld $24, %ymm3, %ymm3
.p2align 4
1:
    vmovdqu (SRC), %ymm0
    /* Binary alpha needs no division. Sign extension replicates
     * either 00 or ff and only the alpha byte participates. */
    vpsrad $31, %ymm0, %ymm1
    vpxor %ymm0, %ymm1, %ymm1
    vptest .Lreadback_alpha(%rip), %ymm1
    jz 2f
    vpsrld $24, %ymm0, %ymm1
    vpxor %ymm2, %ymm2, %ymm2
    vpcmpeqd %ymm1, %ymm2, %ymm2
    /* Servo leaves the colors of zero-alpha pixels unchanged. */
    vpor %ymm2, %ymm1, %ymm1
    vpand %ymm3, %ymm1, %ymm1
    vpsrld $1, %ymm1, %ymm2
    vcvtdq2ps %ymm1, %ymm1
    vpand .Lreadback_alpha(%rip), %ymm0, %ymm5
    recover_channel $0
    recover_channel $8
    recover_channel $16
    vmovdqa %ymm5, %ymm0
    jmp 3f
2:
    test COUNT, COUNT
    jz 5f
3:
    test $1, COUNT
    jz 4f
    vpshufb .Lswap_mask(%rip), %ymm0, %ymm0
4:
    test $2, COUNT
    jz 7f
    vpor .Lreadback_alpha(%rip), %ymm0, %ymm0
7:
    vmovdqu %ymm0, (SRC)
5:
    add $32, SRC
    dec DST
    jnz 1b
6:
    vzeroupper
    ret

/* Pack a strided rectangle into a disjoint tight texture. Width is in
 * bytes and at least 32. The last vector ends at the row boundary.
 * The caller checks all row offsets before entering this leaf. */
#ifdef _WIN32
#define ROWS %r9
#else
#define ROWS %rcx
#endif
.p2align 5
.globl SYMBOL(scorch_pack_rows)
SYMBOL(scorch_pack_rows):
#ifdef _WIN32
    mov 40(%rsp), %r10
#else
    mov %r8, %r10
#endif
    test ROWS, ROWS
    jz 6f
    lea -32(COUNT), %r11
    cmp $64, COUNT
    ja 2f
    /* Two overlapping loads cover any width from 32 to 64. */
1:
    vmovdqu (SRC), %ymm0
    vmovdqu (SRC,%r11), %ymm1
    vmovdqu %ymm0, (DST)
    vmovdqu %ymm1, (DST,%r11)
    add %r10, SRC
    add COUNT, DST
    dec ROWS
    jnz 1b
    jmp 6f
.p2align 4
2:
    xor %eax, %eax
3:
    vmovdqu (SRC,%rax), %ymm0
    vmovdqu 32(SRC,%rax), %ymm1
    vmovdqu %ymm0, (DST,%rax)
    vmovdqu %ymm1, 32(DST,%rax)
    add $64, %rax
    lea 32(%rax), %r11
    cmp COUNT, %r11
    jae 5f
    add $32, %r11
    cmp COUNT, %r11
    jbe 3b
    vmovdqu (SRC,%rax), %ymm0
    vmovdqu %ymm0, (DST,%rax)
5:
    cmp COUNT, %rax
    je 4f
    vmovdqu -32(SRC,COUNT), %ymm0
    vmovdqu %ymm0, -32(DST,COUNT)
4:
    add %r10, SRC
    add COUNT, DST
    dec ROWS
    jnz 2b
6:
    vzeroupper
    ret
#undef ROWS

/* Copy short rows between two padded surfaces. Source and destination
 * strides are independent. The last vector ends exactly at width.
 * Branch on row width once outside the hot loop. */
#ifdef _WIN32
#define ROWS %r9
#else
#define ROWS %rcx
#endif
.p2align 5
.globl SYMBOL(scorch_copy_rect)
SYMBOL(scorch_copy_rect):
#ifdef _WIN32
    mov 40(%rsp), %r10
    mov 48(%rsp), %r11
#else
    mov %r8, %r10
    mov %r9, %r11
#endif
    test ROWS, ROWS
    jz 4f
    cmp $64, COUNT
    ja 2f
    cmp $32, COUNT
    je 3f
.p2align 4
1:
    vmovdqu (SRC), %ymm0
    vmovdqu -32(SRC,COUNT), %ymm1
    vmovdqu %ymm0, (DST)
    vmovdqu %ymm1, -32(DST,COUNT)
    add %r10, SRC
    add %r11, DST
    dec ROWS
    jnz 1b
    jmp 4f
.p2align 4
2:
    vmovdqu (SRC), %ymm0
    vmovdqu 32(SRC), %ymm1
    vmovdqu -64(SRC,COUNT), %ymm2
    vmovdqu -32(SRC,COUNT), %ymm3
    vmovdqu %ymm0, (DST)
    vmovdqu %ymm1, 32(DST)
    vmovdqu %ymm2, -64(DST,COUNT)
    vmovdqu %ymm3, -32(DST,COUNT)
    add %r10, SRC
    add %r11, DST
    dec ROWS
    jnz 2b
    jmp 4f
.p2align 4
3:
    vmovdqu (SRC), %ymm0
    vmovdqu %ymm0, (DST)
    add %r10, SRC
    add %r11, DST
    dec ROWS
    jnz 3b
4:
    vzeroupper
    ret
#undef ROWS

/* Exact 2:1 nearest reduction. COUNT and ROWS are output dimensions.
 * Skip the first row in each pair, gather odd pixels from the second.
 * The final vector ends exactly at the row boundary, even for tails. */
#ifdef _WIN32
#define ROWS %r9
#else
#define ROWS %rcx
#endif
.p2align 4
.globl SYMBOL(scorch_half_rgba)
SYMBOL(scorch_half_rgba):
    cmp $8, COUNT
    jb 4f
    test ROWS, ROWS
    jz 4f
    lea -8(COUNT), %r10
1:
    lea (SRC,COUNT,8), SRC
    xor %eax, %eax
.p2align 4
2:
    vmovdqu (SRC,%rax,8), %ymm0
    vshufps $0xdd, 32(SRC,%rax,8), %ymm0, %ymm0
    vpermq $0xd8, %ymm0, %ymm0
    vmovdqu %ymm0, (DST,%rax,4)
    cmp %r10, %rax
    je 3f
    add $8, %rax
    cmp %r10, %rax
    cmova %r10, %rax
    jmp 2b
3:
    lea (SRC,COUNT,8), SRC
    lea (DST,COUNT,4), DST
    dec ROWS
    jnz 1b
4:
    vzeroupper
    ret
#undef ROWS

/* Composite straight pixels over opaque black, optionally swapping R/B.
 * Select the word gather once. Both layouts use the same G/A lanes.
 * (c*a + 128) * 257 >> 16 is exact for all byte inputs. */
.p2align 5
.Lred_blue:
    .byte 0,128,2,128,4,128,6,128,8,128,10,128,12,128,14,128
    .byte 0,128,2,128,4,128,6,128,8,128,10,128,12,128,14,128
.globl SYMBOL(scorch_over_black)
SYMBOL(scorch_over_black):
    test DST, DST
    jz 4f
    lea .Lred_blue(%rip), %r10
    lea .Lblue_red(%rip), %r11
    test COUNT, COUNT
    cmovnz %r11, %r10
    vpcmpeqd %ymm1, %ymm1, %ymm1
    vpslld $24, %ymm1, %ymm1
    vpbroadcastw .Lbias(%rip), %ymm4
    vpbroadcastw .Lfactor(%rip), %ymm5
.p2align 4
1:
    vmovdqu (SRC), %ymm0
    vptest %ymm1, %ymm0
    jc 5f
    jz 6f
    vpshufb .Laa(%rip), %ymm0, %ymm2
    vpshufb (%r10), %ymm0, %ymm3
    vpsrlw $8, %ymm0, %ymm0
    vpmullw %ymm2, %ymm3, %ymm3
    vpmullw %ymm2, %ymm0, %ymm0
    vpaddw %ymm4, %ymm3, %ymm3
    vpaddw %ymm4, %ymm0, %ymm0
    vpmulhuw %ymm5, %ymm3, %ymm3
    vpmulhuw %ymm5, %ymm0, %ymm0
    vpsllw $8, %ymm0, %ymm0
    vpor %ymm3, %ymm0, %ymm0
    vpor %ymm1, %ymm0, %ymm0
2:
    vmovdqu %ymm0, (SRC)
3:
    add $32, SRC
    dec DST
    jnz 1b
4:
    vzeroupper
    ret
5:
    test COUNT, COUNT
    jz 3b
    vpshufb .Lswap_mask(%rip), %ymm0, %ymm0
    jmp 2b
6:
    vmovdqa %ymm1, %ymm0
    jmp 2b

/* Replace a fully covered SVG surface with its constant RGBA value.
 * DST (second ABI argument) holds the byte length. The Rust wrapper
 * supplies whole pixels and a disjoint allocation of at least 32 bytes. */
.p2align 5
.globl SYMBOL(scorch_svg_fill)
SYMBOL(scorch_svg_fill):
    cmp $32, DST
    jb 4f
#ifdef _WIN32
    vmovd %r8d, %xmm0
#else
    vmovd %edx, %xmm0
#endif
    vpbroadcastd %xmm0, %ymm0
    lea (SRC,DST), %r10
    cmp $128, DST
    jb 2f
    /* A Vec<u8> need not be pixel-aligned. Only round the bulk stores
     * up to a vector boundary when that preserves the RGBA phase. */
    test $3, SRC
    jnz 6f
    test $31, SRC
    jz 6f
    vmovdqu %ymm0, (SRC)
    add $32, SRC
    and $-32, SRC
6:
    lea -128(%r10), %r11
    cmp %r11, SRC
    ja 5f
.p2align 5
1:
    vmovdqu %ymm0, (SRC)
    vmovdqu %ymm0, 32(SRC)
    vmovdqu %ymm0, 64(SRC)
    vmovdqu %ymm0, 96(SRC)
    add $128, SRC
    cmp %r11, SRC
    jbe 1b
5:
    mov %r10, DST
    sub SRC, DST
    jz 4f
2:
    cmp $32, DST
    jbe 3f
    vmovdqu %ymm0, (SRC)
    add $32, SRC
    sub $32, DST
    jmp 2b
3:
    /* Pixel-aligned overlap repeats identical RGBA values. */
    vmovdqu %ymm0, -32(%r10)
4:
    vzeroupper
    ret

/* A false opaque flag only costs blending, but a false positive loses
 * pixels. Reject common transparent corners, then prove every alpha
 * byte equals 255. RGB does not participate in the test. */
.p2align 5
.globl SYMBOL(scorch_svg_opaque)
SYMBOL(scorch_svg_opaque):
    xor %eax, %eax
    cmp $32, DST
    jb 5f
    cmpb $-1, 3(SRC)
    jne 5f
    cmpb $-1, -1(SRC,DST)
    jne 5f
    lea (SRC,DST), %r10
    vpcmpeqd %ymm4, %ymm4, %ymm4
    vpslld $24, %ymm4, %ymm4
    cmp $128, DST
    jb 2f
.p2align 4
1:
    vmovdqu (SRC), %ymm0
    vmovdqu 64(SRC), %ymm1
    vpand 32(SRC), %ymm0, %ymm0
    vpand 96(SRC), %ymm1, %ymm1
    vpand %ymm1, %ymm0, %ymm0
    vptest %ymm4, %ymm0
    jnc 5f
    add $128, SRC
    sub $128, DST
    cmp $128, DST
    jae 1b
    test DST, DST
    jz 4f
2:
    cmp $32, DST
    jbe 3f
    vmovdqu (SRC), %ymm0
    vptest %ymm4, %ymm0
    jnc 5f
    add $32, SRC
    sub $32, DST
    jmp 2b
3:
    vmovdqu -32(%r10), %ymm0
    vptest %ymm4, %ymm0
    jnc 5f
4:
    mov $1, %eax
5:
    vzeroupper
    ret

/* Restore one filtered PNG scanline (8-bit RGBA), removing its tag.
 * (src_with_tag, dst, byte_count, previous_dst_or_null).
 * dst is strictly below src+1. Every load precedes the overlapping store.
 * The caller checks the tag and supplies a nonempty multiple of 4 bytes.
 * Only volatile registers are used on both x64 ABIs. */
#ifdef _WIN32
#define PREV %r9
#else
#define PREV %rcx
#endif
.p2align 5
.globl SYMBOL(scorch_png_row4)
SYMBOL(scorch_png_row4):
    movzbl (SRC), %eax
    inc SRC
    vpxor %ymm0, %ymm0, %ymm0
    test %eax, %eax
    jz .Lpng_copy
    cmp $1, %eax
    je .Lpng_sub
    cmp $3, %eax
    je .Lpng_avg
    cmp $2, %eax
    jne .Lpng_paeth
    test PREV, PREV
    jz .Lpng_copy
.p2align 4
.Lpng_up:
    cmp $32, COUNT
    jb .Lpng_up_tail
    vmovdqu (SRC), %ymm0
    vpaddb (PREV), %ymm0, %ymm0
    vmovdqu %ymm0, (DST)
    add $32, PREV
    add $32, SRC
    add $32, DST
    sub $32, COUNT
    jnz .Lpng_up
    jmp .Lpng_done
.Lpng_up_tail:
    vmovd (SRC), %xmm0
    vmovd (PREV), %xmm1
    vpaddb %xmm1, %xmm0, %xmm0
    vmovd %xmm0, (DST)
    add $4, PREV
    add $4, SRC
    add $4, DST
    sub $4, COUNT
    jnz .Lpng_up_tail
    jmp .Lpng_done

.p2align 4
.Lpng_copy:
    cmp $32, COUNT
    jb .Lpng_copy_tail
    vmovdqu (SRC), %ymm0
    vmovdqu %ymm0, (DST)
    add $32, SRC
    add $32, DST
    sub $32, COUNT
    jnz .Lpng_copy
    jmp .Lpng_done
.Lpng_copy_tail:
    mov (SRC), %eax
    mov %eax, (DST)
    add $4, SRC
    add $4, DST
    sub $4, COUNT
    jnz .Lpng_copy_tail
    jmp .Lpng_done

    /* Prefix sums per RGBA channel. Carry the first lane's last
     * pixel to the second, then broadcast the final pixel forward. */
.p2align 5
.Lpng_sub:
    cmp $32, COUNT
    jb .Lpng_sub_tail
    vmovdqu (SRC), %ymm1
    vpslldq $4, %ymm1, %ymm2
    vpaddb %ymm2, %ymm1, %ymm1
    vpslldq $8, %ymm1, %ymm2
    vpaddb %ymm2, %ymm1, %ymm1
    vpshufd $255, %ymm1, %ymm2
    vperm2i128 $0x08, %ymm2, %ymm2, %ymm3
    vpaddb %ymm3, %ymm1, %ymm1
    vpaddb %ymm0, %ymm1, %ymm1
    vmovdqu %ymm1, (DST)
    vpshufd $255, %ymm1, %ymm2
    vperm2i128 $0x11, %ymm2, %ymm2, %ymm0
    add $32, SRC
    add $32, DST
    sub $32, COUNT
    jnz .Lpng_sub
    jmp .Lpng_done
.Lpng_sub_tail:
    vmovd (SRC), %xmm1
    vpaddb %xmm1, %xmm0, %xmm0
    vmovd %xmm0, (DST)
    add $4, SRC
    add $4, DST
    sub $4, COUNT
    jnz .Lpng_sub_tail
    jmp .Lpng_done

.Lpng_avg:
    /* floor((a+b)/2) = 255 - ceil(((255-a)+(255-b))/2).
     * Keep the complemented left pixel between iterations. */
    vpcmpeqb %xmm3, %xmm3, %xmm3
    vmovdqa %xmm3, %xmm0
    vmovdqa %xmm3, %xmm1
.p2align 4
.Lpng_avg_pixel:
    test PREV, PREV
    jz .Lpng_avg_first
    vmovd (PREV), %xmm1
    vpxor %xmm3, %xmm1, %xmm1
    add $4, PREV
.Lpng_avg_first:
    vmovd (SRC), %xmm2
    vpavgb %xmm1, %xmm0, %xmm0
    vpsubb %xmm2, %xmm0, %xmm0
    vpxor %xmm3, %xmm0, %xmm2
    vmovd %xmm2, (DST)
    add $4, SRC
    add $4, DST
    sub $4, COUNT
    jnz .Lpng_avg_pixel
    jmp .Lpng_done

.Lpng_paeth:
    test PREV, PREV
    jz .Lpng_sub
    vpxor %xmm1, %xmm1, %xmm1
.p2align 4
.Lpng_group:
    mov $8, %r10d
    cmp $32, COUNT
    jb .Lpng_partial
    /* If left equals upper-left, Paeth selects above. With zero
     * deltas the equality holds across the entire vector. */
    vmovdqu (SRC), %ymm2
    vptest %ymm2, %ymm2
    jnz .Lpng_pixel
    vpxor %xmm1, %xmm0, %xmm3
    vptest %xmm3, %xmm3
    jnz .Lpng_pixel
    vmovdqu (PREV), %ymm2
    vmovd 28(PREV), %xmm0
    vpmovzxbw %xmm0, %xmm0
    vmovdqa %xmm0, %xmm1
    vmovdqu %ymm2, (DST)
    add $32, SRC
    add $32, PREV
    add $32, DST
    sub $32, COUNT
    jnz .Lpng_group
    jmp .Lpng_done
.Lpng_partial:
    mov COUNT, %r10
    shr $2, %r10
.p2align 4
.Lpng_pixel:
    /* Signed word lanes hold left a, upper-left c, and above b.
     * Compare t=3c-a-b against min(a,b) and max(a,b). The endpoints
     * are inclusive to preserve PNG's exact Paeth tie ordering. */
    vmovd (PREV), %xmm2
    vpmovzxbw %xmm2, %xmm2
    vpaddw %xmm1, %xmm1, %xmm3
    vpaddw %xmm1, %xmm3, %xmm3
    vpsubw %xmm2, %xmm3, %xmm3
    vpsubw %xmm0, %xmm3, %xmm3
    vpminsw %xmm2, %xmm0, %xmm4
    vpmaxsw %xmm2, %xmm0, %xmm5
    vpcmpgtw %xmm3, %xmm5, %xmm0
    vpblendvb %xmm0, %xmm1, %xmm4, %xmm0
    vpcmpgtw %xmm4, %xmm3, %xmm3
    vpblendvb %xmm3, %xmm0, %xmm5, %xmm0
    vmovdqa %xmm2, %xmm1
    vmovd (SRC), %xmm4
    vpmovzxbw %xmm4, %xmm4
    vpaddb %xmm4, %xmm0, %xmm0
    vpackuswb %xmm0, %xmm0, %xmm4
    vmovd %xmm4, (DST)
    add $4, SRC
    add $4, PREV
    add $4, DST
    sub $4, COUNT
    dec %r10d
    jnz .Lpng_pixel
    test COUNT, COUNT
    jnz .Lpng_group
.Lpng_done:
    vzeroupper
    ret
#undef PREV

/* Expand indexed PNG rows, MSB first, eight pixels per iteration.
 * (src, dst, blocks, table). The table has 256 initialized RGBA entries,
 * including padding. Return the largest index so the caller can reject
 * pixels outside the declared palette. Partial blocks stay in Rust. */
#ifdef _WIN32
#define PAL %r9
#else
#define PAL %rcx
#endif
.p2align 5
.Lpng_bits1:
    .long 7,6,5,4,3,2,1,0
.Lpng_bits2:
    .long 6,4,2,0,14,12,10,8
.Lpng_bits4:
    .long 4,0,12,8,20,16,28,24

.p2align 4
.globl SYMBOL(scorch_png_index1)
SYMBOL(scorch_png_index1):
    vpxor %ymm5, %ymm5, %ymm5
    test COUNT, COUNT
    jz .Lpng_index_max
    vmovdqu (PAL), %ymm2
    vmovdqa .Lpng_bits1(%rip), %ymm3
    vpcmpeqd %ymm4, %ymm4, %ymm4
    vpsrld $31, %ymm4, %ymm4
.p2align 4
1:
    vpbroadcastb (SRC), %ymm0
    vpsrlvd %ymm3, %ymm0, %ymm0
    vpand %ymm4, %ymm0, %ymm0
    vpmaxub %ymm0, %ymm5, %ymm5
    vpermd %ymm2, %ymm0, %ymm1
    vmovdqu %ymm1, (DST)
    add $1, SRC
    add $32, DST
    dec COUNT
    jnz 1b
    jmp .Lpng_index_max

.p2align 4
.globl SYMBOL(scorch_png_index2)
SYMBOL(scorch_png_index2):
    vpxor %ymm5, %ymm5, %ymm5
    test COUNT, COUNT
    jz .Lpng_index_max
    vmovdqu (PAL), %ymm2
    vmovdqa .Lpng_bits2(%rip), %ymm3
    vpcmpeqd %ymm4, %ymm4, %ymm4
    vpsrld $30, %ymm4, %ymm4
.p2align 4
1:
    vpbroadcastw (SRC), %ymm0
    vpsrlvd %ymm3, %ymm0, %ymm0
    vpand %ymm4, %ymm0, %ymm0
    vpmaxub %ymm0, %ymm5, %ymm5
    vpermd %ymm2, %ymm0, %ymm1
    vmovdqu %ymm1, (DST)
    add $2, SRC
    add $32, DST
    dec COUNT
    jnz 1b
    jmp .Lpng_index_max

.p2align 4
.globl SYMBOL(scorch_png_index4)
SYMBOL(scorch_png_index4):
    vpxor %ymm5, %ymm5, %ymm5
    test COUNT, COUNT
    jz .Lpng_index_max
    vmovdqa .Lpng_bits4(%rip), %ymm3
    vpcmpeqd %ymm4, %ymm4, %ymm4
    vpsrld $28, %ymm4, %ymm4
.p2align 4
1:
    vpbroadcastd (SRC), %ymm0
    vpsrlvd %ymm3, %ymm0, %ymm0
    vpand %ymm4, %ymm0, %ymm0
    vpmaxub %ymm0, %ymm5, %ymm5
    vpermd (PAL), %ymm0, %ymm1
    vpermd 32(PAL), %ymm0, %ymm2
    vpslld $28, %ymm0, %ymm0
    vblendvps %ymm0, %ymm2, %ymm1, %ymm1
    vmovdqu %ymm1, (DST)
    add $4, SRC
    add $32, DST
    dec COUNT
    jnz 1b
    jmp .Lpng_index_max

/* Many flat-color icons have 17 entries, forcing 8-bit indices.
 * Keep this case in three eight-color banks. Invalid indices are
 * detected by the returned maximum, even when the lookup wraps. */
.p2align 4
.globl SYMBOL(scorch_png_small)
SYMBOL(scorch_png_small):
    vpxor %ymm5, %ymm5, %ymm5
    test COUNT, COUNT
    jz .Lpng_index_max
    vpcmpeqd %ymm3, %ymm3, %ymm3
    vpsrld $28, %ymm3, %ymm3
.p2align 4
1:
    vpmovzxbd (SRC), %ymm0
    vpmaxub %ymm0, %ymm5, %ymm5
    vpermd (PAL), %ymm0, %ymm1
    vpermd 32(PAL), %ymm0, %ymm2
    vpslld $28, %ymm0, %ymm4
    vblendvps %ymm4, %ymm2, %ymm1, %ymm1
    vpermd 64(PAL), %ymm0, %ymm2
    vpcmpgtd %ymm3, %ymm0, %ymm0
    vblendvps %ymm0, %ymm2, %ymm1, %ymm1
    vmovdqu %ymm1, (DST)
    add $8, SRC
    add $32, DST
    dec COUNT
    jnz 1b
    jmp .Lpng_index_max

.p2align 4
.globl SYMBOL(scorch_png_index8)
SYMBOL(scorch_png_index8):
    vpxor %ymm5, %ymm5, %ymm5
    test COUNT, COUNT
    jz .Lpng_index_max
.p2align 4
1:
    vpmovzxbd (SRC), %ymm0
    vpmaxub %ymm0, %ymm5, %ymm5
    /* Independent loads avoid gather latency on 256-color tables. */
    movzbl 0(SRC), %eax
    movzbl 1(SRC), %r10d
    mov (PAL,%rax,4), %eax
    mov (PAL,%r10,4), %r10d
    mov %eax, 0(DST)
    mov %r10d, 4(DST)
    movzbl 2(SRC), %eax
    movzbl 3(SRC), %r10d
    mov (PAL,%rax,4), %eax
    mov (PAL,%r10,4), %r10d
    mov %eax, 8(DST)
    mov %r10d, 12(DST)
    movzbl 4(SRC), %eax
    movzbl 5(SRC), %r10d
    mov (PAL,%rax,4), %eax
    mov (PAL,%r10,4), %r10d
    mov %eax, 16(DST)
    mov %r10d, 20(DST)
    movzbl 6(SRC), %eax
    movzbl 7(SRC), %r10d
    mov (PAL,%rax,4), %eax
    mov (PAL,%r10,4), %r10d
    mov %eax, 24(DST)
    mov %r10d, 28(DST)
    add $8, SRC
    add $32, DST
    dec COUNT
    jnz 1b
    jmp .Lpng_index_max

.Lpng_index_max:
    vextracti128 $1, %ymm5, %xmm0
    vpmaxub %xmm0, %xmm5, %xmm5
    vpshufd $0x4e, %xmm5, %xmm0
    vpmaxub %xmm0, %xmm5, %xmm5
    vpshufd $0xb1, %xmm5, %xmm0
    vpmaxub %xmm0, %xmm5, %xmm5
    vmovd %xmm5, %eax
    vzeroupper
    ret
#undef PAL

#ifdef __ELF__
.section .note.GNU-stack,"",@progbits
#endif

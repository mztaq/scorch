/* SPDX-License-Identifier: MPL-2.0
 * Apple Silicon. Eight pixels per in-place block, sixteen per expansion.
 * Only caller-saved registers are used. No read-ahead past the last block.
 */
.text
.p2align 4
.globl _scorch_premultiply_neon
_scorch_premultiply_neon:
    mov x2, x0
    mov w0, #1
    cbz x1, 3f
    /* Opaque runs need no multiplication and no stores. AND four
     * vectors, then test only the high byte in each little-endian pixel. */
    movi v16.4s, #255, lsl #24
    cmp x1, #2
    b.lo 5f
.p2align 4
4:
    ldp q0, q1, [x2]
    ldp q2, q3, [x2, #32]
    and v0.16b, v0.16b, v1.16b
    and v2.16b, v2.16b, v3.16b
    and v0.16b, v0.16b, v2.16b
    bic v5.16b, v16.16b, v0.16b
    umaxv b5, v5.16b
    umov w3, v5.b[0]
    cbnz w3, 5f
    add x2, x2, #64
    sub x1, x1, #2
    cmp x1, #2
    b.hs 4b
    cbz x1, 3f
5:
1:
    ld4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x2]
    fmov x3, d3
    cmn x3, #1
    b.eq Lresume_opaque
    mov w0, #0
    cbz x3, 6f
    /* Two rounded shifts replace the explicit bias. For every product
     * p in 0..65025 this equals floor((p + 127) / 255). */
    umull v5.8h, v0.8b, v3.8b
    umull v6.8h, v1.8b, v3.8b
    umull v7.8h, v2.8b, v3.8b
    urshr v0.8h, v5.8h, #8
    urshr v1.8h, v6.8h, #8
    urshr v2.8h, v7.8h, #8
    raddhn v0.8b, v0.8h, v5.8h
    raddhn v1.8b, v1.8h, v6.8h
    raddhn v2.8b, v2.8h, v7.8h
    st4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x2]
2:
    add x2, x2, #32
    subs x1, x1, #1
    b.ne 1b
3:
    ret
Lresume_opaque:
    /* v16 survives the mixed path. Never reset the opacity result. */
    add x2, x2, #32
    subs x1, x1, #1
    b.eq 3b
    cmp x1, #2
    b.hs 4b
    b 1b
6:
    /* Transparent black also clears hidden RGB values. */
    stp xzr, xzr, [x2]
    stp xzr, xzr, [x2, #16]
    b 2b

.p2align 4
.globl _scorch_swap_rb
_scorch_swap_rb:
    cbz x1, 2f
    adr x2, Lswap_channels
    ldr q4, [x2]
    cmp x1, #2
    b.lo 1f
    /* Keep RGBA packed. Four independent byte permutations avoid
     * deinterleaving and rebuilding the channels on each store. */
.p2align 4
3:
    ldp q0, q1, [x0]
    ldp q2, q3, [x0, #32]
    tbl v0.16b, {v0.16b}, v4.16b
    tbl v1.16b, {v1.16b}, v4.16b
    tbl v2.16b, {v2.16b}, v4.16b
    tbl v3.16b, {v3.16b}, v4.16b
    stp q0, q1, [x0]
    stp q2, q3, [x0, #32]
    add x0, x0, #64
    sub x1, x1, #2
    cmp x1, #2
    b.hs 3b
    cbz x1, 2f
1:
    ldp q0, q1, [x0]
    tbl v0.16b, {v0.16b}, v4.16b
    tbl v1.16b, {v1.16b}, v4.16b
    stp q0, q1, [x0]
2:
    ret

.p2align 4
Lswap_channels:
    .byte 2,1,0,3,6,5,4,7,10,9,8,11,14,13,12,15
.globl _scorch_duplicate_rgba
_scorch_duplicate_rgba:
    cbz x2, 2f
1:
    ld1 {v0.4s, v1.4s}, [x0], #32
    zip1 v2.4s, v0.4s, v0.4s
    zip2 v3.4s, v0.4s, v0.4s
    zip1 v4.4s, v1.4s, v1.4s
    zip2 v5.4s, v1.4s, v1.4s
    st1 {v2.4s, v3.4s, v4.4s, v5.4s}, [x1], #64
    subs x2, x2, #1
    b.ne 1b
2:
    ret

.p2align 4
/* x0 = allocation, x1 = pixels. Only the RGB prefix is initialized.
 * Consume the high triples before writing their wider RGBA result.
 * Both loads precede either store even on the last overlapping block. */
.globl _scorch_rgb_in_place
_scorch_rgb_in_place:
    add x2, x0, x1, lsl #2
    sub x3, x2, x1
    movi v3.16b, #255
    movi v7.16b, #255
    cmp x1, #32
    b.lo 2f
.p2align 4
1:
    sub x3, x3, #96
    sub x2, x2, #128
    add x4, x3, #48
    add x5, x2, #64
    ld3 {v0.16b, v1.16b, v2.16b}, [x3]
    ld3 {v4.16b, v5.16b, v6.16b}, [x4]
    st4 {v4.16b, v5.16b, v6.16b, v7.16b}, [x5]
    st4 {v0.16b, v1.16b, v2.16b, v3.16b}, [x2]
    sub x1, x1, #32
    cmp x1, #32
    b.hs 1b
2:
    tbz x1, #4, 3f
    sub x3, x3, #48
    sub x2, x2, #64
    ld3 {v0.16b, v1.16b, v2.16b}, [x3]
    st4 {v0.16b, v1.16b, v2.16b, v3.16b}, [x2]
    sub x1, x1, #16
3:
    cbz x1, 5f
4:
    ldurh w4, [x3, #-3]
    ldurb w5, [x3, #-1]
    sub x3, x3, #3
    orr w4, w4, w5, lsl #16
    orr w4, w4, #0xff000000
    str w4, [x2, #-4]!
    subs x1, x1, #1
    b.ne 4b
5:
    ret

.p2align 4
.globl _scorch_expand_rgb
_scorch_expand_rgb:
    cbz x2, 2f
    movi v3.16b, #255
    cmp x2, #2
    b.lo 1f
    /* Two independent deinterleaves per 32 pixels. */
    movi v7.16b, #255
.p2align 4
3:
    ld3 {v0.16b, v1.16b, v2.16b}, [x0], #48
    ld3 {v4.16b, v5.16b, v6.16b}, [x0], #48
    st4 {v0.16b, v1.16b, v2.16b, v3.16b}, [x1], #64
    st4 {v4.16b, v5.16b, v6.16b, v7.16b}, [x1], #64
    sub x2, x2, #2
    cmp x2, #2
    b.hs 3b
    cbz x2, 2f
1:
    ld3 {v0.16b, v1.16b, v2.16b}, [x0], #48
    st4 {v0.16b, v1.16b, v2.16b, v3.16b}, [x1], #64
    subs x2, x2, #1
    b.ne 1b
2:
    ret

/* Swizzle while multiplying. Write B, G, R directly to consecutive
 * output registers. The all-opaque path only exchanges R and B. */
.p2align 4
.globl _scorch_swap_premultiply
_scorch_swap_premultiply:
    cbz x1, 3f
    movi v4.8h, #128
1:
    ld4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x0]
    fmov x2, d3
    cmn x2, #1
    b.eq 4f
    cbz x2, Lswap_clear
    umull v5.8h, v2.8b, v3.8b
    umull v6.8h, v1.8b, v3.8b
    umull v7.8h, v0.8b, v3.8b
    add v5.8h, v5.8h, v4.8h
    add v6.8h, v6.8h, v4.8h
    add v7.8h, v7.8h, v4.8h
    ushr v0.8h, v5.8h, #8
    ushr v1.8h, v6.8h, #8
    ushr v2.8h, v7.8h, #8
    addhn v0.8b, v0.8h, v5.8h
    addhn v1.8b, v1.8h, v6.8h
    addhn v2.8b, v2.8h, v7.8h
2:
    st4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x0], #32
    subs x1, x1, #1
    b.ne 1b
3:
    ret
4:
    mov v5.8b, v0.8b
    mov v0.8b, v2.8b
    mov v2.8b, v5.8b
    b 2b

Lswap_clear:
    stp xzr, xzr, [x0]
    stp xzr, xzr, [x0, #16]
    add x0, x0, #32
    subs x1, x1, #1
    b.ne 1b
    ret

.p2align 4
.globl _scorch_force_opaque
_scorch_force_opaque:
    cbz x1, 4f
    movi v16.4s, #255, lsl #24
    cbnz x2, 2f
    cmp x1, #4
    b.lo 1f
.p2align 4
5:
    ldp q0, q1, [x0]
    ldp q2, q3, [x0, #32]
    ldp q4, q5, [x0, #64]
    ldp q6, q7, [x0, #96]
    orr v0.16b, v0.16b, v16.16b
    orr v1.16b, v1.16b, v16.16b
    orr v2.16b, v2.16b, v16.16b
    orr v3.16b, v3.16b, v16.16b
    orr v4.16b, v4.16b, v16.16b
    orr v5.16b, v5.16b, v16.16b
    orr v6.16b, v6.16b, v16.16b
    orr v7.16b, v7.16b, v16.16b
    stp q0, q1, [x0]
    stp q2, q3, [x0, #32]
    stp q4, q5, [x0, #64]
    stp q6, q7, [x0, #96]
    add x0, x0, #128
    sub x1, x1, #4
    cmp x1, #4
    b.hs 5b
    cbz x1, 4f
1:
    ldp q0, q1, [x0]
    orr v0.16b, v0.16b, v16.16b
    orr v1.16b, v1.16b, v16.16b
    stp q0, q1, [x0], #32
    subs x1, x1, #1
    b.ne 1b
    ret
2:
    /* Reorder packed pixels with TBL instead of serializing each
     * batch through a channel split and an interleaved store. */
    adr x3, Lopaque_swap
    ldr q17, [x3]
    cmp x1, #2
    b.lo 3f
.p2align 4
6:
    ldp q0, q1, [x0]
    ldp q2, q3, [x0, #32]
    tbl v4.16b, {v0.16b}, v17.16b
    tbl v5.16b, {v1.16b}, v17.16b
    tbl v6.16b, {v2.16b}, v17.16b
    tbl v7.16b, {v3.16b}, v17.16b
    orr v4.16b, v4.16b, v16.16b
    orr v5.16b, v5.16b, v16.16b
    orr v6.16b, v6.16b, v16.16b
    orr v7.16b, v7.16b, v16.16b
    stp q4, q5, [x0]
    stp q6, q7, [x0, #32]
    add x0, x0, #64
    sub x1, x1, #2
    cmp x1, #2
    b.hs 6b
    cbz x1, 4f
3:
    ldp q0, q1, [x0]
    tbl v4.16b, {v0.16b}, v17.16b
    tbl v5.16b, {v1.16b}, v17.16b
    orr v4.16b, v4.16b, v16.16b
    orr v5.16b, v5.16b, v16.16b
    stp q4, q5, [x0]
4:
    ret
.p2align 4
Lopaque_swap:
    .byte 2,1,0,3,6,5,4,7,10,9,8,11,14,13,12,15

/* Luma alone, then luma interleaved with an alpha channel. */
.p2align 4
.globl _scorch_expand_l8
_scorch_expand_l8:
    cbz x2, 2f
    movi v3.16b, #255
1:
    ld1 {v0.16b}, [x0], #16
    mov v1.16b, v0.16b
    mov v2.16b, v0.16b
    st4 {v0.16b, v1.16b, v2.16b, v3.16b}, [x1], #64
    subs x2, x2, #1
    b.ne 1b
2:
    ret

.p2align 4
.globl _scorch_expand_la8
_scorch_expand_la8:
    cbz x2, 2f
1:
    ld2 {v2.16b, v3.16b}, [x0], #32
    mov v0.16b, v2.16b
    mov v1.16b, v2.16b
    st4 {v0.16b, v1.16b, v2.16b, v3.16b}, [x1], #64
    subs x2, x2, #1
    b.ne 1b
2:
    ret

/* Sixteen-bit inputs run two half-blocks per call unit. For each
 * channel return high8(t - (t >> 8)), t = saturating_add(x, 128).
 * This rounds exactly as (x + 128) / 257, including x == 65535. */
.p2align 4
.globl _scorch_expand_l16
_scorch_expand_l16:
    cbz x2, 2f
    lsl x2, x2, #1
    movi v4.8h, #128
    movi v3.8b, #255
1:
    ld1 {v0.8h}, [x0], #16
    uqadd v0.8h, v0.8h, v4.8h
    ushr v5.8h, v0.8h, #8
    subhn v0.8b, v0.8h, v5.8h
    mov v1.8b, v0.8b
    mov v2.8b, v0.8b
    st4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x1], #32
    subs x2, x2, #1
    b.ne 1b
2:
    ret

.p2align 4
.globl _scorch_expand_la16
_scorch_expand_la16:
    cbz x2, 2f
    lsl x2, x2, #1
    movi v4.8h, #128
1:
    ld2 {v2.8h, v3.8h}, [x0], #32
    uqadd v2.8h, v2.8h, v4.8h
    uqadd v3.8h, v3.8h, v4.8h
    ushr v5.8h, v2.8h, #8
    ushr v6.8h, v3.8h, #8
    subhn v2.8b, v2.8h, v5.8h
    subhn v3.8b, v3.8h, v6.8h
    mov v0.8b, v2.8b
    mov v1.8b, v2.8b
    st4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x1], #32
    subs x2, x2, #1
    b.ne 1b
2:
    ret

.p2align 4
.globl _scorch_expand_rgb16
_scorch_expand_rgb16:
    cbz x2, 2f
    lsl x2, x2, #1
    movi v4.8h, #128
    movi v3.8b, #255
1:
    ld3 {v0.8h, v1.8h, v2.8h}, [x0], #48
    uqadd v0.8h, v0.8h, v4.8h
    uqadd v1.8h, v1.8h, v4.8h
    uqadd v2.8h, v2.8h, v4.8h
    ushr v5.8h, v0.8h, #8
    ushr v6.8h, v1.8h, #8
    ushr v7.8h, v2.8h, #8
    subhn v0.8b, v0.8h, v5.8h
    subhn v1.8b, v1.8h, v6.8h
    subhn v2.8b, v2.8h, v7.8h
    st4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x1], #32
    subs x2, x2, #1
    b.ne 1b
2:
    ret

/* RGBA16 retains channel order. Narrow two vectors into each
 * destination register without deinterleaving or an intermediate image. */
.p2align 4
.globl _scorch_expand_rgba16
_scorch_expand_rgba16:
    cbz x2, 2f
    lsl x2, x2, #1
    movi v4.8h, #128
1:
    ld1 {v0.8h, v1.8h, v2.8h, v3.8h}, [x0], #64
    uqadd v0.8h, v0.8h, v4.8h
    uqadd v1.8h, v1.8h, v4.8h
    uqadd v2.8h, v2.8h, v4.8h
    uqadd v3.8h, v3.8h, v4.8h
    ushr v16.8h, v0.8h, #8
    ushr v17.8h, v1.8h, #8
    ushr v18.8h, v2.8h, #8
    ushr v19.8h, v3.8h, #8
    subhn v5.8b, v0.8h, v16.8h
    subhn2 v5.16b, v1.8h, v17.8h
    subhn v6.8b, v2.8h, v18.8h
    subhn2 v6.16b, v3.8h, v19.8h
    st1 {v5.16b, v6.16b}, [x1], #32
    subs x2, x2, #1
    b.ne 1b
2:
    ret

/* Fused grayscale + alpha decode. Keep alpha in v3, reduce the
 * minimum across all lanes only once. Use the same rounded multiply
 * as RGBA8 premultiplication before replicating luma to R, G, B. */
.p2align 4
.globl _scorch_decode_la8
_scorch_decode_la8:
    movi v4.8h, #128
    movi v7.16b, #255
    cbz x2, 3f
1:
    ld2 {v2.16b, v3.16b}, [x0], #32
    umin v7.16b, v7.16b, v3.16b
    umull v5.8h, v2.8b, v3.8b
    umull2 v6.8h, v2.16b, v3.16b
    add v5.8h, v5.8h, v4.8h
    add v6.8h, v6.8h, v4.8h
    ushr v0.8h, v5.8h, #8
    ushr v1.8h, v6.8h, #8
    addhn v2.8b, v5.8h, v0.8h
    addhn2 v2.16b, v6.8h, v1.8h
    mov v0.16b, v2.16b
    mov v1.16b, v2.16b
    st4 {v0.16b, v1.16b, v2.16b, v3.16b}, [x1], #64
    subs x2, x2, #1
    b.ne 1b
3:
    uminv b7, v7.16b
    umov w0, v7.b[0]
    cmp w0, #255
    cset w0, eq
    ret

.p2align 4
.globl _scorch_decode_la16
_scorch_decode_la16:
    movi v4.8h, #128
    movi v7.8b, #255
    cbz x2, 2f
    lsl x2, x2, #1
1:
    /* Narrow in the same order as the straight-alpha decoder. */
    ld2 {v2.8h, v3.8h}, [x0], #32
    uqadd v2.8h, v2.8h, v4.8h
    uqadd v3.8h, v3.8h, v4.8h
    ushr v5.8h, v2.8h, #8
    ushr v6.8h, v3.8h, #8
    subhn v2.8b, v2.8h, v5.8h
    subhn v3.8b, v3.8h, v6.8h
    umin v7.8b, v7.8b, v3.8b
    umull v5.8h, v2.8b, v3.8b
    add v5.8h, v5.8h, v4.8h
    ushr v6.8h, v5.8h, #8
    addhn v2.8b, v5.8h, v6.8h
    mov v0.8b, v2.8b
    mov v1.8b, v2.8b
    st4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x1], #32
    subs x2, x2, #1
    b.ne 1b
2:
    uminv b7, v7.8b
    umov w0, v7.b[0]
    cmp w0, #255
    cset w0, eq
    ret

/* x2 = source width in pixels, x3 = height. Store both destination
 * rows directly. Independent row pointers keep odd widths tightly packed. */
.p2align 4
.globl _scorch_scale2_rgba
_scorch_scale2_rgba:
    cbz x3, 5f
1:
    add x4, x1, x2, lsl #3
    mov x5, x2
    cmp x5, #8
    b.lo 3f
2:
    ldp q0, q1, [x0], #32
    zip1 v2.4s, v0.4s, v0.4s
    zip2 v3.4s, v0.4s, v0.4s
    zip1 v4.4s, v1.4s, v1.4s
    zip2 v5.4s, v1.4s, v1.4s
    stp q2, q3, [x1], #32
    stp q4, q5, [x1], #32
    stp q2, q3, [x4], #32
    stp q4, q5, [x4], #32
    sub x5, x5, #8
    cmp x5, #8
    b.hs 2b
3:
    cbz x5, 4f
    ld1r {v0.2s}, [x0], #4
    str d0, [x1], #8
    str d0, [x4], #8
    subs x5, x5, #1
    b.ne 3b
4:
    mov x1, x4
    subs x3, x3, #1
    b.ne 1b
5:
    ret

/* Out-of-place RGBA decoder. v0-v3 contain eight separated pixels.
 * v16 tracks the minimum alpha for the entire call. Avoid any temporary
 * row or readback from the destination. Only caller-saved registers. */
.macro emit_rgba
    umin v16.8b, v16.8b, v3.8b
    fmov x4, d3
    cmn x4, #1
    b.eq 2f
    cbz x4, 4f
    umull v5.8h, v0.8b, v3.8b
    umull v6.8h, v1.8b, v3.8b
    umull v7.8h, v2.8b, v3.8b
    add v5.8h, v5.8h, v4.8h
    add v6.8h, v6.8h, v4.8h
    add v7.8h, v7.8h, v4.8h
    ushr v0.8h, v5.8h, #8
    ushr v1.8h, v6.8h, #8
    ushr v2.8h, v7.8h, #8
    addhn v0.8b, v5.8h, v0.8h
    addhn v1.8b, v6.8h, v1.8h
    addhn v2.8b, v7.8h, v2.8h
2:
    st4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x1], #32
    subs x2, x2, #1
    b.ne 1b
3:
    uminv b16, v16.8b
    umov w0, v16.b[0]
    cmp w0, #255
    cset w0, eq
    ret
4:
    movi v0.8b, #0
    movi v1.8b, #0
    movi v2.8b, #0
    b 2b
.endm

.p2align 4
.globl _scorch_append_rgba8
_scorch_append_rgba8:
    movi v16.8b, #255
    movi v4.8h, #128
    cbz x2, 3f
    cmp x2, #4
    b.lo 1f
    /* A minimum across packed 32-bit pixels is opaque iff all
     * alpha bytes (the most significant bytes) are 255. */
.p2align 4
5:
    ldp q17, q18, [x0]
    ldp q19, q20, [x0, #32]
    ldp q21, q22, [x0, #64]
    ldp q23, q24, [x0, #96]
    umin v25.4s, v17.4s, v18.4s
    umin v26.4s, v19.4s, v20.4s
    umin v27.4s, v21.4s, v22.4s
    umin v28.4s, v23.4s, v24.4s
    umin v25.4s, v25.4s, v26.4s
    umin v27.4s, v27.4s, v28.4s
    umin v25.4s, v25.4s, v27.4s
    uminv s25, v25.4s
    umov w4, v25.b[3]
    cmp w4, #255
    b.ne 1f
    stp q17, q18, [x1]
    stp q19, q20, [x1, #32]
    stp q21, q22, [x1, #64]
    stp q23, q24, [x1, #96]
    add x0, x0, #128
    add x1, x1, #128
    sub x2, x2, #4
    cmp x2, #4
    b.hs 5b
    cbz x2, 3f
1:
    ld4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x0], #32
    emit_rgba

.p2align 4
.globl _scorch_decode_rgba16
_scorch_decode_rgba16:
    movi v16.8b, #255
    movi v4.8h, #128
    cbz x2, 3f
1:
    /* Exact (channel + 128) / 257 before applying alpha, including
     * 65407..65535 where the narrowed channel must be 255. */
    ld4 {v0.8h, v1.8h, v2.8h, v3.8h}, [x0], #64
    uqadd v0.8h, v0.8h, v4.8h
    uqadd v1.8h, v1.8h, v4.8h
    uqadd v2.8h, v2.8h, v4.8h
    uqadd v3.8h, v3.8h, v4.8h
    ushr v5.8h, v0.8h, #8
    ushr v6.8h, v1.8h, #8
    ushr v7.8h, v2.8h, #8
    ushr v17.8h, v3.8h, #8
    subhn v0.8b, v0.8h, v5.8h
    subhn v1.8b, v1.8h, v6.8h
    subhn v2.8b, v2.8h, v7.8h
    subhn v3.8b, v3.8h, v17.8h
    emit_rgba

/* In-place RGBA readback flip. Walk the two outer rows forward together.
 * Each swapped row is touched once. Leave an odd center row unchanged. */
.p2align 4
.globl _scorch_flip_rgba8
_scorch_flip_rgba8:
    cmp x2, #2
    b.lo 6f
    sub x3, x2, #1
    madd x3, x1, x3, x0
    lsr x2, x2, #1
1:
    mov x4, x1
    mov x5, x3
    cmp x4, #64
    b.lo 3f
.p2align 4
2:
    ldp q0, q1, [x0]
    ldp q2, q3, [x0, #32]
    ldp q4, q5, [x5]
    ldp q6, q7, [x5, #32]
    stp q4, q5, [x0], #32
    stp q6, q7, [x0], #32
    stp q0, q1, [x5], #32
    stp q2, q3, [x5], #32
    sub x4, x4, #64
    cmp x4, #64
    b.hs 2b
3:
    tbz x4, #5, 4f
    ldp q0, q1, [x0]
    ldp q2, q3, [x5]
    stp q2, q3, [x0], #32
    stp q0, q1, [x5], #32
4:
    tbz x4, #4, 5f
    ldr q0, [x0]
    ldr q1, [x5]
    str q1, [x0], #16
    str q0, [x5], #16
5:
    tbz x4, #3, 7f
    ldr d0, [x0]
    ldr d1, [x5]
    str d1, [x0], #8
    str d0, [x5], #8
7:
    tbz x4, #2, 8f
    ldr s0, [x0]
    ldr s1, [x5]
    str s1, [x0], #4
    str s0, [x5]
8:
    sub x3, x3, x1
    subs x2, x2, #1
    b.ne 1b
6:
    ret

/* Unmultiply eight pixels in parallel. Widen the exact u16 numerator
 * to f32 before division. Its distance to the next integer is either
 * zero or at least 1/alpha, so FCVTZU gives the same floor as Servo.
 * XTN keeps the low byte for input colors greater than alpha. */
.macro recover_channel_neon src, dst
    umull v22.8h, \src, v16.8b
    add v22.8h, v22.8h, v19.8h
    uxtl v23.4s, v22.4h
    uxtl2 v24.4s, v22.8h
    ucvtf v23.4s, v23.4s
    ucvtf v24.4s, v24.4s
    fdiv v23.4s, v23.4s, v20.4s
    fdiv v24.4s, v24.4s, v21.4s
    fcvtzu v23.4s, v23.4s
    fcvtzu v24.4s, v24.4s
    xtn v22.4h, v23.4s
    xtn2 v22.8h, v24.4s
    xtn \dst, v22.8h
.endm

.p2align 4
.globl _scorch_unmultiply
_scorch_unmultiply:
    cbz x1, 6f
    movi v16.8b, #255
1:
    ld4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x0]
    /* Map zero to 255 for the divisor only. Preserve the source alpha. */
    cmeq v17.8b, v3.8b, #0
    orr v17.8b, v17.8b, v3.8b
    fmov x3, d17
    cmn x3, #1
    b.eq 2f
    uxtl v18.8h, v17.8b
    ushr v19.8h, v18.8h, #1
    uxtl v20.4s, v18.4h
    uxtl2 v21.4s, v18.8h
    ucvtf v20.4s, v20.4s
    ucvtf v21.4s, v21.4s
    recover_channel_neon v0.8b, v0.8b
    recover_channel_neon v1.8b, v1.8b
    recover_channel_neon v2.8b, v2.8b
    b 3f
2:
    cbz x2, 5f
3:
    tbz x2, #0, 4f
    mov v4.8b, v0.8b
    mov v0.8b, v2.8b
    mov v2.8b, v4.8b
4:
    tbz x2, #1, 7f
    mov v3.8b, v16.8b
7:
    st4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x0]
5:
    add x0, x0, #32
    subs x1, x1, #1
    b.ne 1b
6:
    ret

/* Strided RGBA source, packed destination. x2 is the byte width,
 * x3 is the row count and x4 the original stride. Width >= 32. */
.p2align 4
.globl _scorch_pack_rows
_scorch_pack_rows:
    cbz x3, 6f
    sub x5, x2, #32
    cmp x2, #64
    b.hi 2f
1:
    add x6, x0, x5
    add x7, x1, x5
    ldp q0, q1, [x0]
    ldp q2, q3, [x6]
    stp q0, q1, [x1]
    stp q2, q3, [x7]
    add x0, x0, x4
    add x1, x1, x2
    subs x3, x3, #1
    b.ne 1b
    ret
.p2align 4
2:
    mov x6, x0
    mov x7, x1
    mov x9, x2
3:
    ldp q0, q1, [x6]
    ldp q2, q3, [x6, #32]
    stp q0, q1, [x7]
    stp q2, q3, [x7, #32]
    add x6, x6, #64
    add x7, x7, #64
    sub x9, x9, #64
    cmp x9, #64
    b.hs 3b
    cbz x9, 4f
    cmp x9, #32
    b.ls 5f
    ldp q0, q1, [x6]
    stp q0, q1, [x7]
5:
    /* Overlap with the current row only, never touch the next one. */
    add x6, x0, x5
    add x7, x1, x5
    ldp q2, q3, [x6]
    stp q2, q3, [x7]
4:
    add x0, x0, x4
    add x1, x1, x2
    subs x3, x3, #1
    b.ne 2b
6:
    ret

/* Independent source/destination strides in x4/x5. Copy exactly 32..128
 * bytes, without touching inter-row padding or requiring alignment. */
.p2align 4
.globl _scorch_copy_rect
_scorch_copy_rect:
    cbz x3, 4f
    subs x6, x2, #32
    b.eq 3f
    cmp x2, #64
    b.hi 2f
1:
    add x7, x0, x6
    add x9, x1, x6
    ldp q0, q1, [x0]
    ldp q2, q3, [x7]
    stp q0, q1, [x1]
    stp q2, q3, [x9]
    add x0, x0, x4
    add x1, x1, x5
    subs x3, x3, #1
    b.ne 1b
    ret
2:
    add x7, x0, x6
    add x9, x1, x6
    ldp q0, q1, [x0]
    ldp q2, q3, [x0, #32]
    ldp q4, q5, [x7, #-32]
    ldp q6, q7, [x7]
    stp q0, q1, [x1]
    stp q2, q3, [x1, #32]
    stp q4, q5, [x9, #-32]
    stp q6, q7, [x9]
    add x0, x0, x4
    add x1, x1, x5
    subs x3, x3, #1
    b.ne 2b
    ret
3:
    ldp q0, q1, [x0]
    stp q0, q1, [x1]
    add x0, x0, x4
    add x1, x1, x5
    subs x3, x3, #1
    b.ne 3b
4:
    ret

/* Output dimensions in x2/x3. Structure loads discard the even pixels.
 * Clamp the last eight outputs to the end of each odd input row. */
.p2align 4
.globl _scorch_half_rgba
_scorch_half_rgba:
    cmp x2, #8
    b.lo 4f
    cbz x3, 4f
    sub x4, x2, #8
1:
    add x0, x0, x2, lsl #3
    mov x5, #0
2:
    add x6, x0, x5, lsl #3
    add x7, x1, x5, lsl #2
    ld2 {v0.4s, v1.4s}, [x6], #32
    ld2 {v2.4s, v3.4s}, [x6]
    stp q1, q3, [x7]
    cmp x5, x4
    b.eq 3f
    add x5, x5, #8
    cmp x5, x4
    csel x5, x4, x5, hi
    b 2b
3:
    add x0, x0, x2, lsl #3
    add x1, x1, x2, lsl #2
    subs x3, x3, #1
    b.ne 1b
4:
    ret

/* Straight RGBA onto opaque black. Two rounded shifts implement exact
 * division by 255 over the complete product range 0..65025. */
.p2align 4
.globl _scorch_over_black
_scorch_over_black:
    cbz x1, 4f
    movi v7.8b, #255
1:
    ld4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x0]
    uminv b4, v3.8b
    umov w3, v4.b[0]
    cmp w3, #255
    b.eq 5f
    umull v4.8h, v0.8b, v3.8b
    umull v5.8h, v1.8b, v3.8b
    umull v6.8h, v2.8b, v3.8b
    urshr v0.8h, v4.8h, #8
    urshr v1.8h, v5.8h, #8
    urshr v2.8h, v6.8h, #8
    raddhn v0.8b, v4.8h, v0.8h
    raddhn v1.8b, v5.8h, v1.8h
    raddhn v2.8b, v6.8h, v2.8h
    mov v3.8b, v7.8b
    cbz x2, 2f
6:
    mov v4.8b, v0.8b
    mov v0.8b, v2.8b
    mov v2.8b, v4.8b
2:
    st4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x0]
3:
    add x0, x0, #32
    subs x1, x1, #1
    b.ne 1b
4:
    ret
5:
    cbz x2, 3b
    b 6b

/* x0 = output, x1 = byte length, w2 = packed RGBA. Full pixels only.
 * Store 32 pixels per iteration and overlap the final pair if needed. */
.p2align 4
.globl _scorch_svg_fill
_scorch_svg_fill:
    cmp x1, #32
    b.lo 4f
    dup v0.4s, w2
    add x3, x0, x1
    cmp x1, #128
    b.lo 2f
1:
    stp q0, q0, [x0]
    stp q0, q0, [x0, #32]
    stp q0, q0, [x0, #64]
    stp q0, q0, [x0, #96]
    add x0, x0, #128
    sub x1, x1, #128
    cmp x1, #128
    b.hs 1b
    cbz x1, 4f
2:
    cmp x1, #32
    b.ls 3f
    stp q0, q0, [x0], #32
    sub x1, x1, #32
    b 2b
3:
    stp q0, q0, [x3, #-32]
4:
    ret

/* Reject transparent corners before touching the rest of the raster.
 * Reduce complete groups while data is packed. A single missing bit
 * in any alpha lane disqualifies WebRender's opaque path. */
.p2align 4
.globl _scorch_svg_opaque
_scorch_svg_opaque:
    cmp x1, #32
    b.lo 5f
    ldrb w2, [x0, #3]
    add x3, x0, x1
    ldurb w4, [x3, #-1]
    and w2, w2, w4
    cmp w2, #255
    b.ne 5f
    movi v16.4s, #255, lsl #24
    cmp x1, #128
    b.lo 2f
1:
    ldp q0, q1, [x0]
    ldp q2, q3, [x0, #32]
    ldp q4, q5, [x0, #64]
    ldp q6, q7, [x0, #96]
    and v0.16b, v0.16b, v1.16b
    and v2.16b, v2.16b, v3.16b
    and v4.16b, v4.16b, v5.16b
    and v6.16b, v6.16b, v7.16b
    and v0.16b, v0.16b, v2.16b
    and v4.16b, v4.16b, v6.16b
    and v0.16b, v0.16b, v4.16b
    bic v0.16b, v16.16b, v0.16b
    umaxv b0, v0.16b
    umov w2, v0.b[0]
    cbnz w2, 5f
    add x0, x0, #128
    sub x1, x1, #128
    cmp x1, #128
    b.hs 1b
    cbz x1, 4f
2:
    cmp x1, #32
    b.ls 3f
    ldp q0, q1, [x0], #32
    and v0.16b, v0.16b, v1.16b
    bic v0.16b, v16.16b, v0.16b
    umaxv b0, v0.16b
    umov w2, v0.b[0]
    cbnz w2, 5f
    sub x1, x1, #32
    b 2b
3:
    ldp q0, q1, [x3, #-32]
    and v0.16b, v0.16b, v1.16b
    bic v0.16b, v16.16b, v0.16b
    umaxv b0, v0.16b
    umov w2, v0.b[0]
    cbnz w2, 5f
4:
    mov w0, #1
    ret
5:
    mov w0, #0
    ret

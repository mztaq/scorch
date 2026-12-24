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
    movi v4.8h, #128
1:
    ld4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x2]
    uminv b5, v3.8b
    umov w3, v5.b[0]
    cmp w3, #255
    b.eq 2f
    mov w0, #0
    /* For each RGB component compute (n + (n >> 8)) >> 8,
     * where n = component * alpha + 128. Preserve v3 (alpha). */
    umull v5.8h, v0.8b, v3.8b
    umull v6.8h, v1.8b, v3.8b
    umull v7.8h, v2.8b, v3.8b
    add v5.8h, v5.8h, v4.8h
    add v6.8h, v6.8h, v4.8h
    add v7.8h, v7.8h, v4.8h
    ushr v0.8h, v5.8h, #8
    ushr v1.8h, v6.8h, #8
    ushr v2.8h, v7.8h, #8
    addhn v0.8b, v0.8h, v5.8h
    addhn v1.8b, v1.8h, v6.8h
    addhn v2.8b, v2.8h, v7.8h
    st4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x2]
2:
    add x2, x2, #32
    subs x1, x1, #1
    b.ne 1b
3:
    ret

.p2align 4
.globl _scorch_swap_rb
_scorch_swap_rb:
    cbz x1, 2f
1:
    ld4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x0]
    mov v4.8b, v0.8b
    mov v0.8b, v2.8b
    mov v2.8b, v4.8b
    st4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x0], #32
    subs x1, x1, #1
    b.ne 1b
2:
    ret

.p2align 4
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
.globl _scorch_expand_rgb
_scorch_expand_rgb:
    cbz x2, 2f
    movi v3.16b, #255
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
    uminv b5, v3.8b
    umov w2, v5.b[0]
    cmp w2, #255
    b.eq 4f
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

.p2align 4
.globl _scorch_force_opaque
_scorch_force_opaque:
    cbz x1, 4f
    cbnz x2, 2f
    movi v2.4s, #255, lsl #24
1:
    ld1 {v0.16b, v1.16b}, [x0]
    orr v0.16b, v0.16b, v2.16b
    orr v1.16b, v1.16b, v2.16b
    st1 {v0.16b, v1.16b}, [x0], #32
    subs x1, x1, #1
    b.ne 1b
    ret
2:
    movi v7.8b, #255
3:
    ld4 {v0.8b, v1.8b, v2.8b, v3.8b}, [x0]
    mov v4.8b, v2.8b
    mov v5.8b, v1.8b
    mov v6.8b, v0.8b
    st4 {v4.8b, v5.8b, v6.8b, v7.8b}, [x0], #32
    subs x1, x1, #1
    b.ne 3b
4:
    ret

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

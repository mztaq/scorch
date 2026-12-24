/* SPDX-License-Identifier: MPL-2.0
 * Apple Silicon. Each iteration reads eight tightly packed RGBA pixels.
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

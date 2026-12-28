/* SPDX-License-Identifier: MPL-2.0
 * Apple Silicon NEON. Search requires len >= 16, CSS len >= 32. Match masks
 * contain one nibble per byte in increasing address order.
 */
.text
/* HTML whitespace (excluding vertical tab) and '>'. TBL selects one
 * candidate by low nibble, and CMEQ checks the entire input byte.
 * Only slot zero can match NUL, and that slot contains space. */
.p2align 4
Lhtml_stops:
    .byte 32,0,0,0,0,0,0,0,0,9,10,0,12,13,62,0
.globl _scorch_html_end
_scorch_html_end:
    adr x2, Lhtml_stops
    ldr q0, [x2]
    movi v1.16b, #15
    sub x1, x1, #32
    mov x3, #0
1:
    add x2, x0, x3
    ldp q2, q3, [x2]
    and v4.16b, v2.16b, v1.16b
    and v5.16b, v3.16b, v1.16b
    tbl v4.16b, {v0.16b}, v4.16b
    tbl v5.16b, {v0.16b}, v5.16b
    cmeq v4.16b, v2.16b, v4.16b
    cmeq v5.16b, v3.16b, v5.16b
    shrn v4.8b, v4.8h, #4
    shrn v5.8b, v5.8h, #4
    fmov x4, d4
    cbnz x4, 3f
    fmov x4, d5
    cbnz x4, 2f
    cmp x3, x1
    b.eq 4f
    add x3, x3, #32
    cmp x3, x1
    csel x3, x3, x1, lo
    b 1b
2:
    add x3, x3, #16
3:
    rbit x4, x4
    clz x4, x4
    add x0, x3, x4, lsr #2
    ret
4:
    add x0, x1, #32
    ret

.p2align 4
.globl _scorch_find_in_slice
_scorch_find_in_slice:
    mov x3, #0
    dup v0.16b, w2
    and x5, x1, #31
    lsr x1, x1, #5
    cbz x1, Lfind_short
1:
    ld1 {v1.16b, v2.16b}, [x0], #32
    cmeq v1.16b, v1.16b, v0.16b
    cmeq v2.16b, v2.16b, v0.16b
    shrn v3.8b, v1.8h, #4
    shrn v4.8b, v2.8h, #4
    fmov x4, d3
    cbnz x4, 3f
    add x3, x3, #16
    fmov x4, d4
    cbnz x4, 3f
    add x3, x3, #16
    subs x1, x1, #1
    b.eq 4f
    cmp x1, #4
    b.lo 1b
    /* Probe eight vectors together for long runs between HTML tags.
     * Keep x0 at the start until the group is known to be empty.
     * Retain the comparisons to locate a hit without loading it again. */
.p2align 4
5:
    ldp q1, q2, [x0]
    ldp q3, q4, [x0, #32]
    ldp q16, q17, [x0, #64]
    ldp q18, q19, [x0, #96]
    cmeq v1.16b, v1.16b, v0.16b
    cmeq v2.16b, v2.16b, v0.16b
    cmeq v3.16b, v3.16b, v0.16b
    cmeq v4.16b, v4.16b, v0.16b
    cmeq v16.16b, v16.16b, v0.16b
    cmeq v17.16b, v17.16b, v0.16b
    cmeq v18.16b, v18.16b, v0.16b
    cmeq v19.16b, v19.16b, v0.16b
    orr v20.16b, v1.16b, v2.16b
    orr v21.16b, v3.16b, v4.16b
    orr v22.16b, v16.16b, v17.16b
    orr v23.16b, v18.16b, v19.16b
    orr v20.16b, v20.16b, v21.16b
    orr v22.16b, v22.16b, v23.16b
    orr v20.16b, v20.16b, v22.16b
    umaxv b20, v20.16b
    umov w4, v20.b[0]
    cbnz w4, Lfind_hit
    add x0, x0, #128
    add x3, x3, #128
    sub x1, x1, #4
    cmp x1, #4
    b.hs 5b
    cbnz x1, 1b
    b 4f
3:
    rbit x4, x4
    clz x4, x4
    add x0, x3, x4, lsr #2
    ret
4:
    /* All complete blocks missed. Revisit at most 31 known misses
     * in the final pair, then stop even if there was no match. */
    cbz x5, Lfind_end
    sub x5, x5, #32
    add x0, x0, x5
    add x3, x3, x5
    mov x5, #0
    mov x1, #1
    b 1b
Lfind_short:
    /* At 16..31 bytes, probe the first and last 16 in order. */
    ldr q1, [x0]
    cmeq v1.16b, v1.16b, v0.16b
    shrn v3.8b, v1.8h, #4
    fmov x4, d3
    cbnz x4, 3b
    sub x3, x5, #16
    ldr q2, [x0, x3]
    cmeq v2.16b, v2.16b, v0.16b
    shrn v4.8b, v2.8h, #4
    fmov x4, d4
    cbnz x4, 3b
    mov x3, x5
Lfind_end:
    mov x0, x3
    ret

/* A group hit guarantees one nonzero nibble mask. Check the masks
 * in address order, sharing the scalar index calculation above. */
.macro first_match lanes
    shrn v20.8b, \lanes, #4
    fmov x4, d20
    cbnz x4, 3b
    add x3, x3, #16
.endm
Lfind_hit:
    first_match v1.8h
    first_match v2.8h
    first_match v3.8h
    first_match v4.8h
    first_match v16.8h
    first_match v17.8h
    first_match v18.8h
    shrn v20.8b, v19.8h, #4
    fmov x4, d20
    b 3b

.p2align 4
.globl _scorch_ascii_slice
_scorch_ascii_slice:
    add x5, x0, x1
    and x4, x1, #31
    lsr x1, x1, #5
    cmp x1, #4
    b.lo 6f
    /* Fold 128 bytes before moving a single high-bit test to a GPR. */
.p2align 4
5:
    ldp q0, q1, [x0]
    ldp q2, q3, [x0, #32]
    ldp q4, q5, [x0, #64]
    ldp q6, q7, [x0, #96]
    orr v0.16b, v0.16b, v1.16b
    orr v2.16b, v2.16b, v3.16b
    orr v4.16b, v4.16b, v5.16b
    orr v6.16b, v6.16b, v7.16b
    orr v0.16b, v0.16b, v2.16b
    orr v4.16b, v4.16b, v6.16b
    orr v0.16b, v0.16b, v4.16b
    umaxv b0, v0.16b
    umov w3, v0.b[0]
    tbnz w3, #7, 4f
    add x0, x0, #128
    sub x1, x1, #4
    cmp x1, #4
    b.hs 5b
6:
    cmp x1, #2
    b.lo 2f
1:
    ld1 {v0.16b, v1.16b, v2.16b, v3.16b}, [x0], #64
    orr v0.16b, v0.16b, v1.16b
    orr v2.16b, v2.16b, v3.16b
    orr v0.16b, v0.16b, v2.16b
    umaxv b4, v0.16b
    umov w3, v4.b[0]
    tbnz w3, #7, 4f
    sub x1, x1, #2
2:
    cbz x1, 3f
    ld1 {v0.16b, v1.16b}, [x0]
    orr v0.16b, v0.16b, v1.16b
    umaxv b4, v0.16b
    umov w3, v4.b[0]
    tbnz w3, #7, 4f
3:
    /* A partial last block ends at x5. Overlap is idempotent for OR. */
    cbz x4, 7f
    ldp q0, q1, [x5, #-32]
    orr v0.16b, v0.16b, v1.16b
    umaxv b4, v0.16b
    umov w3, v4.b[0]
    tbnz w3, #7, 4f
7:
    mov w0, #1
    ret
4:
    mov w0, #0
    ret

/* A row is at least 32 bytes. Search for the first differing byte,
 * then walk from the far edge back to that window. Never round the
 * input length up. Identical rows return zero. */
.p2align 4
.globl _scorch_changed_span
_scorch_changed_span:
    cmp x2, #32
    b.lo 5f
    /* A changed pixel at each extreme fixes both byte boundaries. */
    ldr w3, [x0]
    ldr w4, [x1]
    eor w3, w3, w4
    cbz w3, 8f
    sub x4, x2, #4
    ldr w5, [x0, x4]
    ldr w6, [x1, x4]
    eor w5, w5, w6
    cbz w5, 8f
    rbit w3, w3
    clz w5, w5
    clz w3, w3
    sub x5, x2, x5, lsr #3
    lsr w3, w3, #3
    orr x0, x3, x5, lsl #32
    ret
8:
    sub x2, x2, #16
    mov x3, #0
    /* Leave one vector for the exact search, including unaligned ends. */
6:
    sub x6, x2, x3
    cmp x6, #64
    b.lo 1f
    add x6, x0, x3
    add x7, x1, x3
    ldp q0, q1, [x6]
    ldp q2, q3, [x6, #32]
    ldp q4, q5, [x7]
    ldp q6, q7, [x7, #32]
    eor v0.16b, v0.16b, v4.16b
    eor v1.16b, v1.16b, v5.16b
    eor v2.16b, v2.16b, v6.16b
    eor v3.16b, v3.16b, v7.16b
    orr v0.16b, v0.16b, v1.16b
    orr v2.16b, v2.16b, v3.16b
    orr v0.16b, v0.16b, v2.16b
    umaxv b0, v0.16b
    umov w6, v0.b[0]
    cbnz w6, 1f
    add x3, x3, #64
    b 6b
1:
    ldr q0, [x0, x3]
    ldr q1, [x1, x3]
    cmeq v2.16b, v0.16b, v1.16b
    mvn v2.16b, v2.16b
    shrn v3.8b, v2.8h, #4
    fmov x4, d3
    cbnz x4, 2f
    cmp x3, x2
    b.eq 5f
    add x3, x3, #16
    cmp x3, x2
    csel x3, x3, x2, lo
    b 1b
2:
    rbit x5, x4
    clz x5, x5
    add x5, x3, x5, lsr #2
    cmp x3, x2
    b.eq 4f
7:
    sub x6, x2, x3
    cmp x6, #64
    b.lo 3f
    add x6, x0, x2
    add x7, x1, x2
    ldp q0, q1, [x6, #-48]
    ldp q2, q3, [x6, #-16]
    ldp q4, q5, [x7, #-48]
    ldp q6, q7, [x7, #-16]
    eor v0.16b, v0.16b, v4.16b
    eor v1.16b, v1.16b, v5.16b
    eor v2.16b, v2.16b, v6.16b
    eor v3.16b, v3.16b, v7.16b
    orr v0.16b, v0.16b, v1.16b
    orr v2.16b, v2.16b, v3.16b
    orr v0.16b, v0.16b, v2.16b
    umaxv b0, v0.16b
    umov w6, v0.b[0]
    cbnz w6, 3f
    sub x2, x2, #64
    b 7b
3:
    ldr q0, [x0, x2]
    ldr q1, [x1, x2]
    cmeq v2.16b, v0.16b, v1.16b
    mvn v2.16b, v2.16b
    shrn v3.8b, v2.8h, #4
    fmov x4, d3
    cbnz x4, 4f
    subs x2, x2, #16
    csel x2, x2, x3, hs
    cmp x2, x3
    csel x2, x2, x3, hs
    b 3b
4:
    clz x4, x4
    add x2, x2, #16
    sub x2, x2, x4, lsr #2
    orr x0, x5, x2, lsl #32
    ret
5:
    mov x0, #0
    ret

/* Compare four vectors from offset x6 in each row. Preserve both
 * edges, the stride, and x12 (remaining bytes on the current side). */
.macro strip_probe
    add x10, x0, x6
    add x11, x1, x6
    ldp q0, q1, [x10]
    ldp q2, q3, [x10, #32]
    ldp q4, q5, [x11]
    ldp q6, q7, [x11, #32]
    eor v0.16b, v0.16b, v4.16b
    eor v1.16b, v1.16b, v5.16b
    eor v2.16b, v2.16b, v6.16b
    eor v3.16b, v3.16b, v7.16b
    orr v0.16b, v0.16b, v1.16b
    orr v2.16b, v2.16b, v3.16b
    orr v0.16b, v0.16b, v2.16b
    umaxv b0, v0.16b
    umov w10, v0.b[0]
.endm

/* Find the outermost mismatching bytes across a strip of rows.
 * Keep x4 = left and x5 = exclusive right throughout. Changes inside
 * that range are already covered by the WebRender upload. */
.p2align 4
.globl _scorch_strip_edges
_scorch_strip_edges:
    cmp x2, #32
    b.lo 9f
    cbz x3, 9f
    cmp x2, #128
    b.hi Lstrip_general
    cmp x3, #64
    b.ls Lstrip_compact
Lstrip_general:
    mov x4, x2
    mov x5, #0
    sub x9, x2, #16
.p2align 4
1:
    cbz x4, 4f
    mov x6, #0
2:
    ldr q0, [x0, x6]
    ldr q1, [x1, x6]
    cmeq v2.16b, v0.16b, v1.16b
    mvn v2.16b, v2.16b
    shrn v2.8b, v2.8h, #4
    fmov x7, d2
    cbnz x7, 3f
    add x6, x6, #16
    cmp x6, x2
    b.hs 7f
    cmp x6, x4
    b.hs 4f
    sub x12, x4, x6
    cmp x12, #64
    b.hs Lstrip_forward
Lstrip_tail:
    /* Clamp to a complete vector at the right edge. */
    cmp x6, x9
    csel x6, x6, x9, lo
    b 2b
3:
    rbit x7, x7
    clz x7, x7
    add x7, x6, x7, lsr #2
    cmp x7, x4
    csel x4, x7, x4, lo
4:
    cmp x5, x2
    b.eq 7f
    mov x6, x9
5:
    ldr q0, [x0, x6]
    ldr q1, [x1, x6]
    cmeq v2.16b, v0.16b, v1.16b
    mvn v2.16b, v2.16b
    shrn v2.8b, v2.8h, #4
    fmov x7, d2
    cbnz x7, 6f
    cmp x6, x5
    b.ls 7f
    sub x12, x6, x5
    cmp x12, #64
    b.hs Lstrip_backward
Lstrip_last:
    subs x6, x6, #16
    csel x6, x6, xzr, hs
    b 5b
6:
    clz x7, x7
    add x6, x6, #16
    sub x7, x6, x7, lsr #2
    cmp x7, x5
    csel x5, x7, x5, hi
7:
    cbnz x4, 8f
    cmp x5, x2
    b.eq 10f
8:
    add x0, x0, x2
    add x1, x1, x2
    subs x3, x3, #1
    b.ne 1b
    cbnz x5, 10f
9:
    mov x0, #0
    ret
10:
    orr x0, x4, x5, lsl #32
    ret

/* OR the differences by column. Two 32- or 64-byte windows cover
 * each row without reading any padding. The shared bytes contribute
 * to both masks, so odd widths need no scalar remainder. */
.p2align 4
Lstrip_compact:
    ldrb w4, [x0]
    ldrb w5, [x1]
    cmp w4, w5
    b.eq Lstrip_reduce
    sub x6, x2, #1
    ldrb w4, [x0, x6]
    ldrb w5, [x1, x6]
    cmp w4, w5
    b.eq Lstrip_reduce
    lsl x0, x2, #32
    ret
Lstrip_reduce:
    movi v0.16b, #0
    movi v1.16b, #0
    movi v2.16b, #0
    movi v3.16b, #0
    movi v4.16b, #0
    movi v5.16b, #0
    movi v6.16b, #0
    movi v7.16b, #0
    cmp x2, #64
    b.hi Lstrip_wide
    sub x6, x2, #32
.p2align 4
Lstrip_two:
    add x4, x0, x6
    add x5, x1, x6
    ldp q16, q17, [x0]
    ldp q18, q19, [x1]
    ldp q20, q21, [x4]
    ldp q22, q23, [x5]
    eor v16.16b, v16.16b, v18.16b
    eor v17.16b, v17.16b, v19.16b
    eor v20.16b, v20.16b, v22.16b
    eor v21.16b, v21.16b, v23.16b
    orr v0.16b, v0.16b, v16.16b
    orr v1.16b, v1.16b, v17.16b
    orr v4.16b, v4.16b, v20.16b
    orr v5.16b, v5.16b, v21.16b
    add x0, x0, x2
    add x1, x1, x2
    subs x3, x3, #1
    b.ne Lstrip_two
    b Lstrip_masks
Lstrip_wide:
    sub x6, x2, #64
.p2align 4
Lstrip_four:
    add x4, x0, x6
    add x5, x1, x6
    ldp q16, q17, [x0]
    ldp q18, q19, [x1]
    ldp q20, q21, [x0, #32]
    ldp q22, q23, [x1, #32]
    eor v16.16b, v16.16b, v18.16b
    eor v17.16b, v17.16b, v19.16b
    eor v20.16b, v20.16b, v22.16b
    eor v21.16b, v21.16b, v23.16b
    orr v0.16b, v0.16b, v16.16b
    orr v1.16b, v1.16b, v17.16b
    orr v2.16b, v2.16b, v20.16b
    orr v3.16b, v3.16b, v21.16b
    ldp q16, q17, [x4]
    ldp q18, q19, [x5]
    ldp q20, q21, [x4, #32]
    ldp q22, q23, [x5, #32]
    eor v16.16b, v16.16b, v18.16b
    eor v17.16b, v17.16b, v19.16b
    eor v20.16b, v20.16b, v22.16b
    eor v21.16b, v21.16b, v23.16b
    orr v4.16b, v4.16b, v16.16b
    orr v5.16b, v5.16b, v17.16b
    orr v6.16b, v6.16b, v20.16b
    orr v7.16b, v7.16b, v21.16b
    add x0, x0, x2
    add x1, x1, x2
    subs x3, x3, #1
    b.ne Lstrip_four
Lstrip_masks:
    /* Give each nonzero byte one bit in its group of eight. Pairwise
     * sums then concatenate the bits without carrying between groups. */
    adr x4, Lstrip_bits
    ldr q16, [x4]
    cmtst v0.16b, v0.16b, v0.16b
    cmtst v1.16b, v1.16b, v1.16b
    cmtst v2.16b, v2.16b, v2.16b
    cmtst v3.16b, v3.16b, v3.16b
    cmtst v4.16b, v4.16b, v4.16b
    cmtst v5.16b, v5.16b, v5.16b
    cmtst v6.16b, v6.16b, v6.16b
    cmtst v7.16b, v7.16b, v7.16b
    and v0.16b, v0.16b, v16.16b
    and v1.16b, v1.16b, v16.16b
    and v2.16b, v2.16b, v16.16b
    and v3.16b, v3.16b, v16.16b
    and v4.16b, v4.16b, v16.16b
    and v5.16b, v5.16b, v16.16b
    and v6.16b, v6.16b, v16.16b
    and v7.16b, v7.16b, v16.16b
    addp v0.16b, v0.16b, v1.16b
    addp v2.16b, v2.16b, v3.16b
    addp v4.16b, v4.16b, v5.16b
    addp v6.16b, v6.16b, v7.16b
    addp v0.16b, v0.16b, v2.16b
    addp v4.16b, v4.16b, v6.16b
    addp v0.16b, v0.16b, v4.16b
    fmov x4, d0
    umov x5, v0.d[1]
    orr x7, x4, x5
    cbz x7, Lstrip_empty
    cmp x4, #0
    csel x7, x5, x4, eq
    csel x8, x6, xzr, eq
    rbit x7, x7
    clz x7, x7
    add x7, x7, x8
    cmp x5, #0
    csel x5, x4, x5, eq
    csel x6, xzr, x6, eq
    clz x5, x5
    add x6, x6, #64
    sub x6, x6, x5
    orr x0, x7, x6, lsl #32
    ret
Lstrip_empty:
    mov x0, #0
    ret
.p2align 4
Lstrip_bits:
    .byte 1,2,4,8,16,32,64,128,1,2,4,8,16,32,64,128

/* The first 16 bytes on each side use the exact probe above. Only
 * compare full groups outside the current horizontal bounds. */
Lstrip_forward:
    strip_probe
    cbnz w10, 2b
    add x6, x6, #64
    cmp x6, x2
    b.hs 7b
    subs x12, x12, #64
    b.eq 4b
    cmp x12, #64
    b.hs Lstrip_forward
    b Lstrip_tail

Lstrip_backward:
    sub x6, x6, #64
    strip_probe
    cbnz w10, Lstrip_hit
    subs x12, x12, #64
    b.eq 7b
    cmp x12, #64
    b.hs Lstrip_backward
    b Lstrip_last
Lstrip_hit:
    add x6, x6, #48
    b 5b

/* Servo packed glyphs -> WebRender index/X/Y. The high word of x3
 * already contains Y in pixels. Do the scan in app units to avoid
 * accumulating rounding error. Only volatile SIMD registers are used. */
.p2align 4
.globl _scorch_glyph_run
_scorch_glyph_run:
    lsr x4, x3, #32
    dup v2.4s, w4
    mov w5, #60
    scvtf s6, w5
    dup v6.4s, v6.s[0]
    movi v7.4s, #0
    movi v16.4s, #0
    cmp x2, #4
    b.lo Lg_reduce
.p2align 4
Lg_loop:
    ldr q0, [x0], #16
    /* All simple entries have the top bit set, including separators. */
    uminv s17, v0.4s
    fmov w5, s17
    tbz w5, #31, Lg_detail
    shl v3.4s, v0.4s, #2
    ushr v3.4s, v3.4s, #18
    umax v7.4s, v7.4s, v3.4s
    shl v0.4s, v0.4s, #16
    ushr v0.4s, v0.4s, #16
    ext v4.16b, v16.16b, v3.16b, #12
    add v4.4s, v4.4s, v3.4s
    ext v5.16b, v16.16b, v4.16b, #8
    add v4.4s, v4.4s, v5.4s
    dup v5.4s, w3
    add v4.4s, v4.4s, v5.4s
    umov w3, v4.s[3]
    sub v1.4s, v4.4s, v3.4s
    scvtf v1.4s, v1.4s
    fdiv v1.4s, v1.4s, v6.4s
    st3 {v0.4s, v1.4s, v2.4s}, [x1], #48
    sub x2, x2, #4
    cmp x2, #4
    b.hs Lg_loop
Lg_reduce:
    umaxv s7, v7.4s
    fmov w6, s7
    cbz x2, Lg_done
Lg_tail:
    ldr w5, [x0], #4
    tbz w5, #31, Lg_detail
    uxth w7, w5
    str w7, [x1]
    scvtf s1, w3
    fdiv s1, s1, s6
    str s1, [x1, #4]
    str w4, [x1, #8]
    ubfx w5, w5, #16, #14
    add w3, w3, w5
    cmp w6, w5
    csel w6, w6, w5, hs
    add x1, x1, #12
    subs x2, x2, #1
    b.ne Lg_tail
Lg_done:
    mov w0, w3
    orr x0, x0, x6, lsl #32
    ret
Lg_detail:
    mov x0, #-1
    ret

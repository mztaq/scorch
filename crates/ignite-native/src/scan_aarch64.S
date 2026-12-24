/* SPDX-License-Identifier: MPL-2.0
 * Apple Silicon NEON. Each search block is 32 bytes. Match masks
 * contain one nibble per byte in increasing address order.
 */
.text
.p2align 4
.globl _scorch_find_byte
_scorch_find_byte:
    mov x3, #0
    cbz x1, 4f
    dup v0.16b, w2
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
    b.ne 1b
    b 4f
3:
    rbit x4, x4
    clz x4, x4
    add x3, x3, x4, lsr #2
4:
    mov x0, x3
    ret

.p2align 4
.globl _scorch_ascii
_scorch_ascii:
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
    cmp x1, #2
    b.hs 1b
2:
    cbz x1, 3f
    ld1 {v0.16b, v1.16b}, [x0]
    orr v0.16b, v0.16b, v1.16b
    umaxv b4, v0.16b
    umov w3, v4.b[0]
    tbnz w3, #7, 4f
3:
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
    sub x2, x2, #16
    mov x3, #0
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

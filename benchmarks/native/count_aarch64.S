/* SPDX-License-Identifier: MPL-2.0 */
/* Apple arm64 / AArch64 AAPCS64, handwritten Advanced SIMD.
 * Stackless leaves: x0-x5 and v0-v4 are caller-saved.
 * No alignment assumptions; full vector loads are length-guarded.
 */
#ifdef __APPLE__
#define SYMBOL(name) _##name
#else
#define SYMBOL(name) name
#endif
.text
/* x2 points to 256 zeroed, disjoint 64-bit counters. */
.p2align 4
.globl SYMBOL(scorch_histogram)
SYMBOL(scorch_histogram):
    cbz x1, LhistDone
LhistByte:
    ldrb w3, [x0], #1
    ldr x4, [x2, x3, lsl #3]
    add x4, x4, #1
    str x4, [x2, x3, lsl #3]
    subs x1, x1, #1
    b.ne LhistByte
LhistDone:
    ret

.p2align 4
.globl SYMBOL(scorch_count_neon)
SYMBOL(scorch_count_neon):
    and w2, w2, #0xff
    dup v4.16b, w2
    mov x3, #0
    cmp x1, #64
    b.lo Lcount16
Lcount64:
    ldp q0, q1, [x0]
    ldp q2, q3, [x0, #32]
    cmeq v0.16b, v0.16b, v4.16b
    cmeq v1.16b, v1.16b, v4.16b
    cmeq v2.16b, v2.16b, v4.16b
    cmeq v3.16b, v3.16b, v4.16b
    add v0.16b, v0.16b, v1.16b
    add v2.16b, v2.16b, v3.16b
    add v0.16b, v0.16b, v2.16b
    neg v0.16b, v0.16b
    uaddlv h0, v0.16b
    umov w4, v0.h[0]
    add x3, x3, x4
    add x0, x0, #64
    sub x1, x1, #64
    cmp x1, #64
    b.hs Lcount64
Lcount16:
    cmp x1, #16
    b.lo Lcount_tail
    ldr q0, [x0], #16
    cmeq v0.16b, v0.16b, v4.16b
    ushr v0.16b, v0.16b, #7
    uaddlv h0, v0.16b
    umov w4, v0.h[0]
    add x3, x3, x4
    sub x1, x1, #16
    b Lcount16
Lcount_tail:
    cbz x1, Lcount_done
Lcount_byte:
    ldrb w4, [x0], #1
    cmp w4, w2
    cinc x3, x3, eq
    subs x1, x1, #1
    b.ne Lcount_byte
Lcount_done:
    mov x0, x3
    ret

/* Shared readable length in x2. Not constant-time. */
.p2align 4
.globl SYMBOL(scorch_prefix_neon)
.globl SYMBOL(scorch_common_prefix)
SYMBOL(scorch_common_prefix):
SYMBOL(scorch_prefix_neon):
    mov x3, #0
Lprefix_vector:
    cmp x2, #16
    b.lo Lprefix_tail
    ldr q0, [x0]
    ldr q1, [x1]
    cmeq v0.16b, v0.16b, v1.16b
    uminv b0, v0.16b
    umov w4, v0.b[0]
    cmp w4, #255
    b.ne Lprefix_tail
    add x0, x0, #16
    add x1, x1, #16
    add x3, x3, #16
    sub x2, x2, #16
    b Lprefix_vector
Lprefix_tail:
    cbz x2, Lprefix_done
Lprefix_byte:
    ldrb w4, [x0], #1
    ldrb w5, [x1], #1
    cmp w4, w5
    b.ne Lprefix_done
    add x3, x3, #1
    subs x2, x2, #1
    b.ne Lprefix_byte
Lprefix_done:
    mov x0, x3
    ret

/* Valid UTF-8 only: bytes minus continuations plus four-byte leads. */
.p2align 4
.globl SYMBOL(scorch_utf16_neon)
SYMBOL(scorch_utf16_neon):
    mov x3, x1
    movi v1.16b, #0xc0
    movi v2.16b, #0xf0
Lutf16_vector:
    cmp x1, #16
    b.lo Lutf16_tail
    ldr q0, [x0], #16
    cmgt v3.16b, v1.16b, v0.16b
    ushr v3.16b, v3.16b, #7
    uaddlv h3, v3.16b
    umov w4, v3.h[0]
    sub x3, x3, x4
    and v3.16b, v0.16b, v2.16b
    cmeq v3.16b, v3.16b, v2.16b
    ushr v3.16b, v3.16b, #7
    uaddlv h3, v3.16b
    umov w4, v3.h[0]
    add x3, x3, x4
    sub x1, x1, #16
    b Lutf16_vector
Lutf16_tail:
    cbz x1, Lutf16_done
Lutf16_byte:
    ldrb w4, [x0], #1
    cmp w4, #0x80
    b.lo Lutf16_next
    cmp w4, #0xc0
    b.lo Lutf16_cont
    cmp w4, #0xf0
    b.lo Lutf16_next
    add x3, x3, #1
    b Lutf16_next
Lutf16_cont:
    sub x3, x3, #1
Lutf16_next:
    subs x1, x1, #1
    b.ne Lutf16_byte
Lutf16_done:
    mov x0, x3
    ret
#ifdef __ELF__
.section .note.GNU-stack,"",%progbits
#endif

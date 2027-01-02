/* SPDX-License-Identifier: MPL-2.0
 * Same two-word, single-owner contract as storage_x86_64.S.
 */
#ifdef __APPLE__
#define NAME(x) _##x
#else
#define NAME(x) x
#endif
.text
.p2align 4
.globl NAME(scorch_storage)
NAME(scorch_storage):
    stp x29, x30, [sp, #-32]!
    mov x29, sp
    stp x19, x20, [sp, #16]
    mov x19, x0
    mov x20, x1
    tbnz x1, #63, 4f
    cbz x1, 2f
    ldr x2, [x19, #8]
    cmp x1, x2
    b.ls 3f
    mov x0, #1
    bl NAME(calloc)
    cbz x0, 4f
    b 1f
2:
    mov x0, #0
1:
    ldr x2, [x19]
    stp x0, x20, [x19]
    cbz x2, 3f
    mov x0, x2
    bl NAME(free)
3:
    mov w0, #1
    b 5f
4:
    mov w0, #0
5:
    ldp x19, x20, [sp, #16]
    ldp x29, x30, [sp], #32
    ret
#ifdef __ELF__
.section .note.GNU-stack,"",%progbits
#endif

/* SPDX-License-Identifier: MPL-2.0
 * Exclusive scratch owner {pointer, capacity_bytes}. Growth discards old
 * contents only after a successful calloc. A zero size releases the owner.
 * No vector extensions or cross-runtime transfers of allocations.
 */
#if defined(__APPLE__)
#define NAME(x) _##x
#else
#define NAME(x) x
#endif
#ifdef _WIN32
#define OWNER %rcx
#define SIZE %rdx
#else
#define OWNER %rdi
#define SIZE %rsi
#endif
.text
.p2align 4
.globl NAME(scorch_storage)
#ifdef _WIN32
.seh_proc scorch_storage
#endif
NAME(scorch_storage):
    pushq %rbx
#ifdef _WIN32
    .seh_pushreg %rbx
    subq $48, %rsp
    .seh_stackalloc 48
    .seh_endprologue
#define SLOT 32
#else
    subq $16, %rsp
#define SLOT 0
#endif
    movq OWNER, %rbx
    testq SIZE, SIZE
    js 4f
    jz 2f
    cmpq 8(%rbx), SIZE
    jbe 3f
    movq SIZE, SLOT(%rsp)
    movq $1, OWNER
    call NAME(calloc)
    testq %rax, %rax
    jz 4f
    movq SLOT(%rsp), SIZE
    jmp 1f
2:
    xorl %eax, %eax
1:
    movq (%rbx), OWNER
    movq %rax, (%rbx)
    movq SIZE, 8(%rbx)
    testq OWNER, OWNER
    jz 3f
    call NAME(free)
3:
    movl $1, %eax
    jmp 5f
4:
    xorl %eax, %eax
5:
#ifdef _WIN32
    addq $48, %rsp
#else
    addq $16, %rsp
#endif
    popq %rbx
    ret
#ifdef _WIN32
.seh_endproc
#endif
#ifdef __ELF__
.section .note.GNU-stack,"",@progbits
#endif

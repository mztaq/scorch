/* SPDX-License-Identifier: MPL-2.0
 * Bounded AVX2 scans. Only volatile registers on both x64 ABIs.
 * Byte searches consume 32-byte blocks. Row bounds use a byte count.
 */
#ifdef __APPLE__
#define SYMBOL(name) _##name
#else
#define SYMBOL(name) name
#endif
#ifdef _WIN32
#define PTR %rcx
#define SECOND %rdx
#define THIRD %r8
#define BYTE_ARG %r8d
#else
#define PTR %rdi
#define SECOND %rsi
#define THIRD %rdx
#define BYTE_ARG %edx
#endif
.text
.p2align 4
.globl SYMBOL(scorch_find_byte)
SYMBOL(scorch_find_byte):
    xor %eax, %eax
    test SECOND, SECOND
    jz 3f
    vmovd BYTE_ARG, %xmm0
    vpbroadcastb %xmm0, %ymm0
1:
    vpcmpeqb (PTR,%rax), %ymm0, %ymm1
    vpmovmskb %ymm1, %r9d
    test %r9d, %r9d
    jnz 2f
    add $32, %rax
    dec SECOND
    jnz 1b
    jmp 3f
2:
    bsf %r9d, %r9d
    add %r9, %rax
3:
    vzeroupper
    ret

/* Reject a non-ASCII group before borrowing CSS as UTF-8. Summarize
 * four blocks per iteration with one high-bit mask and no stores. */
.p2align 4
.globl SYMBOL(scorch_ascii)
SYMBOL(scorch_ascii):
    xor %eax, %eax
    cmp $4, SECOND
    jb 2f
1:
    vmovdqu (PTR), %ymm0
    vmovdqu 64(PTR), %ymm1
    vpor 32(PTR), %ymm0, %ymm0
    vpor 96(PTR), %ymm1, %ymm1
    vpor %ymm1, %ymm0, %ymm0
    vpmovmskb %ymm0, %r9d
    test %r9d, %r9d
    jnz 5f
    add $128, PTR
    sub $4, SECOND
    cmp $4, SECOND
    jae 1b
2:
    test SECOND, SECOND
    jz 4f
3:
    vmovdqu (PTR), %ymm0
    vpmovmskb %ymm0, %r9d
    test %r9d, %r9d
    jnz 5f
    add $32, PTR
    dec SECOND
    jnz 3b
4:
    mov $1, %eax
5:
    vzeroupper
    ret

/* Return (exclusive_end << 32) | start, zero for an identical row.
 * Locate the left edge once, then walk backwards from the exact row
 * end. Clamp both partial windows inside the input. The middle of a
 * changed row never needs to be scanned. */
.p2align 4
.globl SYMBOL(scorch_changed_span)
SYMBOL(scorch_changed_span):
    xor %eax, %eax
    cmp $32, THIRD
    jb 5f
    sub $32, THIRD
    xor %r9d, %r9d
1:
    vmovdqu (PTR,%r9), %ymm0
    vpcmpeqb (SECOND,%r9), %ymm0, %ymm1
    vpmovmskb %ymm1, %r10d
    not %r10d
    test %r10d, %r10d
    jnz 2f
    cmp THIRD, %r9
    je 5f
    add $32, %r9
    cmp THIRD, %r9
    cmova THIRD, %r9
    jmp 1b
2:
    bsf %r10d, %eax
    add %r9, %rax
    cmp THIRD, %r9
    je 4f
3:
    vmovdqu (PTR,THIRD), %ymm0
    vpcmpeqb (SECOND,THIRD), %ymm0, %ymm1
    vpmovmskb %ymm1, %r10d
    not %r10d
    test %r10d, %r10d
    jnz 4f
    sub $32, THIRD
    cmovb %r9, THIRD
    cmp %r9, THIRD
    cmovb %r9, THIRD
    jmp 3b
4:
    bsr %r10d, %r10d
    lea 1(THIRD,%r10), %r10
    shl $32, %r10
    or %r10, %rax
5:
    vzeroupper
    ret
#ifdef __ELF__
.section .note.GNU-stack,"",@progbits
#endif

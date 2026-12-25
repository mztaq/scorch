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
    jz 3f
    /* Keep the first block cheap for nearby HTML tags. Only look
     * ahead through complete cache lines within the supplied slice. */
    cmp $4, SECOND
    jb 1b
.p2align 4
4:
    vpcmpeqb (PTR,%rax), %ymm0, %ymm1
    vpcmpeqb 32(PTR,%rax), %ymm0, %ymm2
    vpcmpeqb 64(PTR,%rax), %ymm0, %ymm3
    vpcmpeqb 96(PTR,%rax), %ymm0, %ymm4
    vpor %ymm1, %ymm2, %ymm5
    vpor %ymm3, %ymm4, %ymm4
    vpor %ymm4, %ymm5, %ymm5
    vpmovmskb %ymm5, %r9d
    test %r9d, %r9d
    jnz 5f
    add $128, %rax
    sub $4, SECOND
    cmp $4, SECOND
    jae 4b
    test SECOND, SECOND
    jnz 1b
    jmp 3f
5:
    /* Disambiguate in address order, even when a later block has a
     * match in an earlier lane. Reuse the final pair's OR mask only
     * after excluding the third block. */
    vpmovmskb %ymm1, %r9d
    test %r9d, %r9d
    jnz 2f
    add $32, %rax
    vpmovmskb %ymm2, %r9d
    test %r9d, %r9d
    jnz 2f
    add $32, %rax
    vpmovmskb %ymm3, %r9d
    test %r9d, %r9d
    jnz 2f
    add $32, %rax
    vpmovmskb %ymm4, %r9d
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
    cmp $8, SECOND
    jb 7f
    /* Reduce 256 CSS bytes with four independent chains. */
.p2align 4
6:
    vmovdqu (PTR), %ymm0
    vmovdqu 64(PTR), %ymm1
    vmovdqu 128(PTR), %ymm2
    vmovdqu 192(PTR), %ymm3
    vpor 32(PTR), %ymm0, %ymm0
    vpor 96(PTR), %ymm1, %ymm1
    vpor 160(PTR), %ymm2, %ymm2
    vpor 224(PTR), %ymm3, %ymm3
    vpor %ymm1, %ymm0, %ymm0
    vpor %ymm3, %ymm2, %ymm2
    vpor %ymm2, %ymm0, %ymm0
    vpmovmskb %ymm0, %r9d
    test %r9d, %r9d
    jnz 5f
    add $256, PTR
    sub $8, SECOND
    cmp $8, SECOND
    jae 6b
7:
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
    /* Skip complete unchanged runs at either end of a frame. Leave
     * at least one vector for exact edge localization and odd tails. */
6:
    mov THIRD, %r11
    sub %r9, %r11
    cmp $128, %r11
    jb 1f
    vmovdqu (PTR,%r9), %ymm0
    vmovdqu 32(PTR,%r9), %ymm1
    vmovdqu 64(PTR,%r9), %ymm2
    vmovdqu 96(PTR,%r9), %ymm3
    vpxor (SECOND,%r9), %ymm0, %ymm0
    vpxor 32(SECOND,%r9), %ymm1, %ymm1
    vpxor 64(SECOND,%r9), %ymm2, %ymm2
    vpxor 96(SECOND,%r9), %ymm3, %ymm3
    vpor %ymm1, %ymm0, %ymm0
    vpor %ymm3, %ymm2, %ymm2
    vpor %ymm2, %ymm0, %ymm0
    vptest %ymm0, %ymm0
    jnz 1f
    add $128, %r9
    jmp 6b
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
7:
    mov THIRD, %r11
    sub %r9, %r11
    cmp $128, %r11
    jb 3f
    vmovdqu (PTR,THIRD), %ymm0
    vmovdqu -32(PTR,THIRD), %ymm1
    vmovdqu -64(PTR,THIRD), %ymm2
    vmovdqu -96(PTR,THIRD), %ymm3
    vpxor (SECOND,THIRD), %ymm0, %ymm0
    vpxor -32(SECOND,THIRD), %ymm1, %ymm1
    vpxor -64(SECOND,THIRD), %ymm2, %ymm2
    vpxor -96(SECOND,THIRD), %ymm3, %ymm3
    vpor %ymm1, %ymm0, %ymm0
    vpor %ymm3, %ymm2, %ymm2
    vpor %ymm2, %ymm0, %ymm0
    vptest %ymm0, %ymm0
    jnz 3f
    sub $128, THIRD
    jmp 7b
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

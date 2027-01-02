/* SPDX-License-Identifier: MPL-2.0 */
/* x86-64 ELF, Mach-O and Windows COFF. Win64 uses only volatile
 * registers (including XMM0-5), so every entry is a stackless leaf.
 * SSE2 is baseline on x86-64. All vector loads are bounded.
 */
#ifdef __APPLE__
#define SYMBOL(name) _##name
#else
#define SYMBOL(name) name
#endif

#ifdef _WIN32
#define ARG0 %r10
#define ARG1 %r11
#define ARGS2 mov %rcx, %r10; mov %rdx, %r11
#define ARGS3 ARGS2; mov %r8, %rdx
#else
#define ARG0 %rdi
#define ARG1 %rsi
#define ARGS2
#define ARGS3
#endif
.text
/* bins is a separate, zeroed array of 256 machine words. */
.p2align 4
.globl SYMBOL(scorch_histogram)
SYMBOL(scorch_histogram):
    ARGS3
    cmp $4, ARG1
    jb .Lhist_tail
.Lhist_four:
    movzbl (ARG0), %eax
    movzbl 1(ARG0), %ecx
    incq (%rdx,%rax,8)
    incq (%rdx,%rcx,8)
    movzbl 2(ARG0), %eax
    movzbl 3(ARG0), %ecx
    incq (%rdx,%rax,8)
    incq (%rdx,%rcx,8)
    add $4, ARG0
    sub $4, ARG1
    cmp $4, ARG1
    jae .Lhist_four
.Lhist_tail:
    test ARG1, ARG1
    jz .Lhist_done
.Lhist_byte:
    movzbl (ARG0), %eax
    incq (%rdx,%rax,8)
    inc ARG0
    dec ARG1
    jnz .Lhist_byte
.Lhist_done:
    ret

/* Baseline SSE2. Decode only a nonzero mismatch mask. */
.p2align 4
.globl SYMBOL(scorch_common_prefix)
SYMBOL(scorch_common_prefix):
    ARGS3
    xor %eax, %eax
.Lshared_vector:
    cmp $16, %rdx
    jb .Lshared_tail
    movdqu (ARG0,%rax), %xmm0
    movdqu (ARG1,%rax), %xmm1
    pcmpeqb %xmm1, %xmm0
    pmovmskb %xmm0, %ecx
    xor $65535, %ecx
    jnz .Lshared_diff
    add $16, %rax
    sub $16, %rdx
    jmp .Lshared_vector
.Lshared_diff:
    bsf %ecx, %ecx
    add %rcx, %rax
    ret
.Lshared_tail:
    test %rdx, %rdx
    jz .Lshared_done
.Lshared_byte:
    movb (ARG0,%rax), %cl
    cmpb (ARG1,%rax), %cl
    jne .Lshared_done
    inc %rax
    dec %rdx
    jnz .Lshared_byte
.Lshared_done:
    ret

.p2align 4
.globl SYMBOL(scorch_count_sse2)
#ifdef __ELF__
.type SYMBOL(scorch_count_sse2),@function
#endif
SYMBOL(scorch_count_sse2):
    ARGS3
    movzbl %dl, %eax
    movd %eax, %xmm0
    punpcklbw %xmm0, %xmm0
    punpcklwd %xmm0, %xmm0
    pshufd $0, %xmm0, %xmm0
    mov $0x01010101, %eax
    movd %eax, %xmm1
    pshufd $0, %xmm1, %xmm1
    pxor %xmm2, %xmm2
    pxor %xmm3, %xmm3
.Lvector:
    cmp $16, ARG1
    jb .Lreduce
    movdqu (ARG0), %xmm4
    pcmpeqb %xmm0, %xmm4
    pand %xmm1, %xmm4
    psadbw %xmm2, %xmm4
    paddq %xmm4, %xmm3
    add $16, ARG0
    sub $16, ARG1
    jmp .Lvector
.Lreduce:
    movdqa %xmm3, %xmm4
    psrldq $8, %xmm4
    paddq %xmm4, %xmm3
    movq %xmm3, %rax
.Ltail:
    test ARG1, ARG1
    jz .Ldone
    cmpb %dl, (ARG0)
    sete %cl
    movzbl %cl, %ecx
    add %rcx, %rax
    inc ARG0
    dec ARG1
    jmp .Ltail
.Ldone:
    ret
#ifdef __ELF__
.size SYMBOL(scorch_count_sse2), .-SYMBOL(scorch_count_sse2)
#endif
/* AVX2 is called only after runtime CPU and OS feature detection.
 * Three arguments are normalized at entry.
 * Four-vector 128-byte bulk loop, followed by bounded 64/32-byte blocks.
 */
.p2align 4
.globl SYMBOL(scorch_count_avx2)
#ifdef __ELF__
.type SYMBOL(scorch_count_avx2),@function
#endif
SYMBOL(scorch_count_avx2):
    ARGS3
    vmovd %edx, %xmm0
    vpbroadcastb %xmm0, %ymm0
    vpxor %ymm2, %ymm2, %ymm2
    vpxor %ymm3, %ymm3, %ymm3
    cmp $128, ARG1
    jb .Lavx_count64
.Lavx_count128:
    vpcmpeqb (ARG0), %ymm0, %ymm4
    vpcmpeqb 32(ARG0), %ymm0, %ymm5
    vpcmpeqb 64(ARG0), %ymm0, %ymm1
    /* Match bytes are -1. Combine four masks in byte lanes, negate,
     * then sum groups of eight. Each lane is bounded to 0..4. */
    vpaddb %ymm4, %ymm5, %ymm4
    vpcmpeqb 96(ARG0), %ymm0, %ymm5
    vpaddb %ymm1, %ymm5, %ymm1
    vpaddb %ymm4, %ymm1, %ymm4
    vpsubb %ymm4, %ymm2, %ymm4
    vpsadbw %ymm2, %ymm4, %ymm4
    vpaddq %ymm4, %ymm3, %ymm3
    add $128, ARG0
    sub $128, ARG1
    cmp $128, ARG1
    jae .Lavx_count128
.Lavx_count64:
    cmp $64, ARG1
    jb .Lavx_count32
    vpcmpeqb (ARG0), %ymm0, %ymm4
    vpcmpeqb 32(ARG0), %ymm0, %ymm5
    vpaddb %ymm4, %ymm5, %ymm4
    vpsubb %ymm4, %ymm2, %ymm4
    vpsadbw %ymm2, %ymm4, %ymm4
    vpaddq %ymm4, %ymm3, %ymm3
    add $64, ARG0
    sub $64, ARG1
    /* At most one 64-byte block remains after the 128-byte loop. */
.Lavx_count32:
    cmp $32, ARG1
    jb .Lavx_reduce
    vpcmpeqb (ARG0), %ymm0, %ymm4
    vpsubb %ymm4, %ymm2, %ymm4
    vpsadbw %ymm2, %ymm4, %ymm4
    vpaddq %ymm4, %ymm3, %ymm3
    add $32, ARG0
    sub $32, ARG1
.Lavx_reduce:
    vextracti128 $1, %ymm3, %xmm4
    vpaddq %xmm4, %xmm3, %xmm3
    vpsrldq $8, %xmm3, %xmm4
    vpaddq %xmm4, %xmm3, %xmm3
    vmovq %xmm3, %rax
    vzeroupper
.Lavx_tail:
    test ARG1, ARG1
    jz .Lavx_done
    cmpb %dl, (ARG0)
    sete %cl
    movzbl %cl, %ecx
    add %rcx, %rax
    inc ARG0
    dec ARG1
    jmp .Lavx_tail
.Lavx_done:
    ret
#ifdef __ELF__
.size SYMBOL(scorch_count_avx2), .-SYMBOL(scorch_count_avx2)
#endif

/* Common prefix: a, b, shared readable length.
 * Every vector load is bounded. Compare two vectors per matching iteration.
 * Not a constant-time comparison; never use for secrets.
 */
.p2align 4
.globl SYMBOL(scorch_prefix_avx2)
#ifdef __ELF__
.type SYMBOL(scorch_prefix_avx2),@function
#endif
SYMBOL(scorch_prefix_avx2):
    ARGS3
    xor %eax, %eax
    cmp $64, %rdx
    jb .Lprefix_vector32
.Lprefix_vector64:
    vmovdqu (ARG0), %ymm0
    vmovdqu 32(ARG0), %ymm1
    vpcmpeqb (ARG1), %ymm0, %ymm0
    vpcmpeqb 32(ARG1), %ymm1, %ymm1
    vpand %ymm0, %ymm1, %ymm2
    vpmovmskb %ymm2, %ecx
    cmp $-1, %ecx
    jne .Lprefix_pair_mismatch
    add $64, %rax
    add $64, ARG0
    add $64, ARG1
    sub $64, %rdx
    cmp $64, %rdx
    jae .Lprefix_vector64
.Lprefix_vector32:
    cmp $32, %rdx
    jb .Lprefix_scalar
    vmovdqu (ARG0), %ymm0
    vpcmpeqb (ARG1), %ymm0, %ymm0
    vpmovmskb %ymm0, %ecx
    xor $-1, %ecx
    jnz .Lprefix_mismatch
    add $32, %rax
    add $32, ARG0
    add $32, ARG1
    sub $32, %rdx
    jmp .Lprefix_scalar
.Lprefix_pair_mismatch:
    vpmovmskb %ymm0, %ecx
    xor $-1, %ecx
    jnz .Lprefix_mismatch
    add $32, %rax
    vpmovmskb %ymm1, %ecx
    xor $-1, %ecx
    /* The combined mask proved there is a mismatch in this vector. */
.Lprefix_mismatch:
    bsf %ecx, %ecx
    add %rcx, %rax
    jmp .Lprefix_done
.Lprefix_scalar:
    test %rdx, %rdx
    jz .Lprefix_done
.Lprefix_scalar_loop:
    movzbl (ARG0), %ecx
    cmpb %cl, (ARG1)
    jne .Lprefix_done
    inc %rax
    inc ARG0
    inc ARG1
    dec %rdx
    jnz .Lprefix_scalar_loop
.Lprefix_done:
    vzeroupper
    ret
#ifdef __ELF__
.size SYMBOL(scorch_prefix_avx2), .-SYMBOL(scorch_prefix_avx2)
#endif

/* Experimental AVX-512BW + AVX-512F + POPCNT kernels.
 * Called only after runtime CPU/OS detection. No unconditional AVX-512.
 * Full vectors are bounded by the readable slice lengths.
 */
.p2align 4
.globl SYMBOL(scorch_count_avx512)
#ifdef __ELF__
.type SYMBOL(scorch_count_avx512),@function
#endif
SYMBOL(scorch_count_avx512):
    ARGS3
    vpbroadcastb %edx, %zmm0
    xor %eax, %eax
    xor %r8d, %r8d
    cmp $128, ARG1
    jb .L512_count64
.L512_count128:
    vpcmpeqb (ARG0), %zmm0, %k1
    vpcmpeqb 64(ARG0), %zmm0, %k2
    kmovq %k1, %rcx
    kmovq %k2, %r9
    popcnt %rcx, %rcx
    popcnt %r9, %r9
    add %rcx, %rax
    add %r9, %r8
    add $128, ARG0
    sub $128, ARG1
    cmp $128, ARG1
    jae .L512_count128
.L512_count64:
    add %r8, %rax
    cmp $64, ARG1
    jb .L512_count_tail
    vpcmpeqb (ARG0), %zmm0, %k1
    kmovq %k1, %rcx
    popcnt %rcx, %rcx
    add %rcx, %rax
    add $64, ARG0
    sub $64, ARG1
.L512_count_tail:
    vzeroupper
    test ARG1, ARG1
    jz .L512_count_done
.L512_count_scalar:
    cmpb %dl, (ARG0)
    sete %cl
    movzbl %cl, %ecx
    add %rcx, %rax
    inc ARG0
    dec ARG1
    jnz .L512_count_scalar
.L512_count_done:
    ret
#ifdef __ELF__
.size SYMBOL(scorch_count_avx512), .-SYMBOL(scorch_count_avx512)
#endif

/* First differing byte of two bounded slices. Not constant-time. */
.p2align 4
.globl SYMBOL(scorch_prefix_avx512)
#ifdef __ELF__
.type SYMBOL(scorch_prefix_avx512),@function
#endif
SYMBOL(scorch_prefix_avx512):
    ARGS3
    xor %eax, %eax
    cmp $64, %rdx
    jb .L512_prefix_tail
.L512_prefix_loop:
    vmovdqu64 (ARG0), %zmm0
    vpcmpub $4, (ARG1), %zmm0, %k1
    kmovq %k1, %rcx
    test %rcx, %rcx
    jnz .L512_prefix_mismatch
    add $64, %rax
    add $64, ARG0
    add $64, ARG1
    sub $64, %rdx
    cmp $64, %rdx
    jae .L512_prefix_loop
.L512_prefix_tail:
    test %rdx, %rdx
    jz .L512_prefix_done
.L512_prefix_scalar:
    movzbl (ARG0), %ecx
    cmpb %cl, (ARG1)
    jne .L512_prefix_done
    inc %rax
    inc ARG0
    inc ARG1
    dec %rdx
    jnz .L512_prefix_scalar
    jmp .L512_prefix_done
.L512_prefix_mismatch:
    bsf %rcx, %rcx
    add %rcx, %rax
.L512_prefix_done:
    vzeroupper
    ret
#ifdef __ELF__
.size SYMBOL(scorch_prefix_avx512), .-SYMBOL(scorch_prefix_avx512)
#endif

/* UTF-16 length of validated UTF-8. Each input byte contributes one
 * unit, except continuations (zero) and four-byte leads (two). Using
 * the high nibble makes the sum independent of vector boundaries. */
.p2align 5
.Lutf16_low:
    .fill 32,1,15
.Lutf16_suffix:
    .fill 32,1,0
    .fill 32,1,255
.Lutf16_units:
    .byte 1,1,1,1,1,1,1,1,0,0,0,0,1,1,1,2
    .byte 1,1,1,1,1,1,1,1,0,0,0,0,1,1,1,2
.p2align 4
.globl SYMBOL(scorch_utf16_avx2)
#ifdef __ELF__
.type SYMBOL(scorch_utf16_avx2),@function
#endif
SYMBOL(scorch_utf16_avx2):
    ARGS2
    mov ARG1, %rax
    /* Leave inputs up to two blocks on the original mask path. */
    cmp $64, ARG1
    ja .Lu16_long
    mov $0xc0, %ecx
    vmovd %ecx, %xmm1
    vpbroadcastb %xmm1, %ymm1
    mov $0xf0, %ecx
    vmovd %ecx, %xmm2
    vpbroadcastb %xmm2, %ymm2
    cmp $32, ARG1
    jb .Lu16avx2_tail
    /* ASCII prefix: the initial byte count already includes these units.
     * Enter the original branchless Unicode loop on the first high bit,
     * without reloading the vector or adding a branch per mixed vector. */
.Lu16avx2_ascii:
    vmovdqu (ARG0), %ymm0
    vpmovmskb %ymm0, %ecx
    test %ecx, %ecx
    jnz .Lu16avx2_nonascii
    add $32, ARG0
    sub $32, ARG1
    cmp $32, ARG1
    jae .Lu16avx2_ascii
    jmp .Lu16avx2_tail
.Lu16avx2_loop:
    vmovdqu (ARG0), %ymm0
.Lu16avx2_nonascii:
    vpcmpgtb %ymm0, %ymm1, %ymm3
    vpmovmskb %ymm3, %ecx
    popcnt %ecx, %ecx
    sub %rcx, %rax
    vpand %ymm2, %ymm0, %ymm3
    vpcmpeqb %ymm2, %ymm3, %ymm3
    vpmovmskb %ymm3, %ecx
    popcnt %ecx, %ecx
    add %rcx, %rax
    add $32, ARG0
    sub $32, ARG1
    cmp $32, ARG1
    jae .Lu16avx2_loop
.Lu16avx2_tail:
    vzeroupper
    test ARG1, ARG1
    jz .Lu16avx2_done
.Lu16avx2_scalar:
    movzbl (ARG0), %ecx
    cmp $0x80, %ecx
    jb .Lu16avx2_next
    cmp $0xc0, %ecx
    jb .Lu16avx2_continuation
    cmp $0xf0, %ecx
    jb .Lu16avx2_next
    inc %rax
    jmp .Lu16avx2_next
.Lu16avx2_continuation:
    dec %rax
.Lu16avx2_next:
    inc ARG0
    dec ARG1
    jnz .Lu16avx2_scalar
.Lu16avx2_done:
    ret

.p2align 4
.Lu16_long:
    cmp $128, ARG1
    jb .Lu16_short
    /* One mask per 128 ASCII bytes. A failed probe leaves the
     * pointer at the first uncounted group. */
.p2align 4
.Lu16_ascii:
    vmovdqu (ARG0), %ymm0
    vmovdqu 64(ARG0), %ymm1
    vpor 32(ARG0), %ymm0, %ymm0
    vpor 96(ARG0), %ymm1, %ymm1
    vpor %ymm1, %ymm0, %ymm0
    vpmovmskb %ymm0, %ecx
    test %ecx, %ecx
    jnz .Lu16_mixed
    add $128, ARG0
    sub $128, ARG1
    cmp $128, ARG1
    jae .Lu16_ascii
    test ARG1, ARG1
    jz .Lu16_return
    /* The final probe overlaps the known ASCII prefix and ends
     * exactly at the string boundary, even for a one-byte tail. */
    lea -128(ARG0,ARG1), ARG0
    mov $128, ARG1
    jmp .Lu16_ascii
.Lu16_short:
    /* For 65..127 bytes the first and last vectors cover the
     * outer 64 bytes. The ASCII probe includes any overlap. */
    vmovdqu (ARG0), %ymm0
    vpor -32(ARG0,ARG1), %ymm0, %ymm2
    vmovdqu 32(ARG0), %ymm1
    vpor -64(ARG0,ARG1), %ymm1, %ymm1
    vpor %ymm1, %ymm2, %ymm2
    vpmovmskb %ymm2, %ecx
    test %ecx, %ecx
    jnz .Lu16_mixed
.Lu16_return:
    vzeroupper
    ret

.Lu16_mixed:
    /* Retain the ASCII bytes preceding this group. Mask the next byte
     * after each word shift, then sum pairs before widening to u64. */
    sub ARG1, %rax
    vmovdqu .Lutf16_units(%rip), %ymm5
    vmovdqu .Lutf16_low(%rip), %ymm4
    vpxor %ymm2, %ymm2, %ymm2
    vpxor %ymm3, %ymm3, %ymm3
.p2align 4
.Lu16_pair:
    vmovdqu (ARG0), %ymm0
    vmovdqu 32(ARG0), %ymm1
    vpsrlw $4, %ymm0, %ymm0
    vpsrlw $4, %ymm1, %ymm1
    vpand %ymm4, %ymm0, %ymm0
    vpand %ymm4, %ymm1, %ymm1
    vpshufb %ymm0, %ymm5, %ymm0
    vpshufb %ymm1, %ymm5, %ymm1
    vpaddb %ymm1, %ymm0, %ymm0
    vpsadbw %ymm3, %ymm0, %ymm0
    vpaddq %ymm0, %ymm2, %ymm2
    add $64, ARG0
    sub $64, ARG1
    cmp $64, ARG1
    jae .Lu16_pair
    test $32, ARG1
    jz .Lu16_suffix
    vmovdqu (ARG0), %ymm0
    vpsrlw $4, %ymm0, %ymm0
    vpand %ymm4, %ymm0, %ymm0
    vpshufb %ymm0, %ymm5, %ymm0
    vpsadbw %ymm3, %ymm0, %ymm0
    vpaddq %ymm0, %ymm2, %ymm2
    add $32, ARG0
    sub $32, ARG1
.Lu16_suffix:
    test ARG1, ARG1
    jz .Lu16_sum
    /* Reuse the last complete vector. Select its final ARG1 bytes
     * only. For 1..31 the read of the 64-byte mask stays in bounds. */
    vmovdqu -32(ARG0,ARG1), %ymm0
    lea .Lutf16_suffix(%rip), %rcx
    vpsrlw $4, %ymm0, %ymm0
    vpand %ymm4, %ymm0, %ymm0
    vpshufb %ymm0, %ymm5, %ymm0
    vpand (%rcx,ARG1), %ymm0, %ymm0
    vpsadbw %ymm3, %ymm0, %ymm0
    vpaddq %ymm0, %ymm2, %ymm2
.Lu16_sum:
    vextracti128 $1, %ymm2, %xmm0
    vpaddq %xmm2, %xmm0, %xmm0
    vpsrldq $8, %xmm0, %xmm1
    vpaddq %xmm1, %xmm0, %xmm0
    vmovq %xmm0, %rcx
    add %rcx, %rax
    vzeroupper
    ret
#ifdef __ELF__
.size SYMBOL(scorch_utf16_avx2), .-SYMBOL(scorch_utf16_avx2)
#endif

/* Valid UTF-8 only: UTF-16 length = byte length - continuation bytes
 * + four-byte leading bytes. Signed byte < -64 identifies continuation.
 * Every load is bounded; AVX-512 and POPCNT checked by caller.
 */
.p2align 4
.globl SYMBOL(scorch_utf16_avx512)
#ifdef __ELF__
.type SYMBOL(scorch_utf16_avx512),@function
#endif
SYMBOL(scorch_utf16_avx512):
    ARGS2
    mov ARG1, %rax
    mov $0xc0, %ecx
    vpbroadcastb %ecx, %zmm1
    mov $0xf0, %ecx
    vpbroadcastb %ecx, %zmm2
    cmp $64, ARG1
    jb .Lu16avx512_tail
.Lu16avx512_loop:
    vmovdqu64 (ARG0), %zmm0
    vpcmpb $1, %zmm1, %zmm0, %k1
    kmovq %k1, %rcx
    popcnt %rcx, %rcx
    sub %rcx, %rax
    vpandd %zmm2, %zmm0, %zmm3
    vpcmpeqb %zmm2, %zmm3, %k1
    kmovq %k1, %rcx
    popcnt %rcx, %rcx
    add %rcx, %rax
    add $64, ARG0
    sub $64, ARG1
    cmp $64, ARG1
    jae .Lu16avx512_loop
.Lu16avx512_tail:
    vzeroupper
    test ARG1, ARG1
    jz .Lu16avx512_done
.Lu16avx512_scalar:
    movzbl (ARG0), %ecx
    cmp $0x80, %ecx
    jb .Lu16avx512_next
    cmp $0xc0, %ecx
    jb .Lu16avx512_continuation
    cmp $0xf0, %ecx
    jb .Lu16avx512_next
    inc %rax
    jmp .Lu16avx512_next
.Lu16avx512_continuation:
    dec %rax
.Lu16avx512_next:
    inc ARG0
    dec ARG1
    jnz .Lu16avx512_scalar
.Lu16avx512_done:
    ret
#ifdef __ELF__
.size SYMBOL(scorch_utf16_avx512), .-SYMBOL(scorch_utf16_avx512)
#endif

#ifdef __ELF__
.section .note.GNU-stack,"",@progbits
#endif

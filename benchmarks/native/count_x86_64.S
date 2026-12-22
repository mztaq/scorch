/* SPDX-License-Identifier: MPL-2.0 */
/* Linux x86-64 System V ABI: rdi = data, rsi = length, dl = needle.
 * SSE2 is baseline on x86-64. No AVX, POPCNT or alignment requirement.
 * Every 16-byte load is guarded by the remaining length; scalar tail.
 */
.text
.p2align 4
.globl scorch_count_sse2
.type scorch_count_sse2,@function
scorch_count_sse2:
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
    cmp $16, %rsi
    jb .Lreduce
    movdqu (%rdi), %xmm4
    pcmpeqb %xmm0, %xmm4
    pand %xmm1, %xmm4
    psadbw %xmm2, %xmm4
    paddq %xmm4, %xmm3
    add $16, %rdi
    sub $16, %rsi
    jmp .Lvector
.Lreduce:
    movdqa %xmm3, %xmm4
    psrldq $8, %xmm4
    paddq %xmm4, %xmm3
    movq %xmm3, %rax
.Ltail:
    test %rsi, %rsi
    jz .Ldone
    cmpb %dl, (%rdi)
    sete %cl
    movzbl %cl, %ecx
    add %rcx, %rax
    inc %rdi
    dec %rsi
    jmp .Ltail
.Ldone:
    ret
.size scorch_count_sse2, .-scorch_count_sse2
/* AVX2 is called only after runtime CPU and OS feature detection.
 * System V x86-64: data in rdi, length in rsi, byte in dl.
 * Two independent accumulators for 64-byte blocks; bounded 32-byte loop.
 */
.p2align 4
.globl scorch_count_avx2
.type scorch_count_avx2,@function
scorch_count_avx2:
    vmovd %edx, %xmm0
    vpbroadcastb %xmm0, %ymm0
    mov $0x01010101, %eax
    vmovd %eax, %xmm1
    vpbroadcastd %xmm1, %ymm1
    vpxor %ymm2, %ymm2, %ymm2
    vpxor %ymm3, %ymm3, %ymm3
    vpxor %ymm5, %ymm5, %ymm5
.Lavx_count64:
    cmp $64, %rsi
    jb .Lavx_count32
    vpcmpeqb (%rdi), %ymm0, %ymm4
    vpcmpeqb 32(%rdi), %ymm0, %ymm6
    vpand %ymm1, %ymm4, %ymm4
    vpand %ymm1, %ymm6, %ymm6
    vpsadbw %ymm2, %ymm4, %ymm4
    vpsadbw %ymm2, %ymm6, %ymm6
    vpaddq %ymm4, %ymm3, %ymm3
    vpaddq %ymm6, %ymm5, %ymm5
    add $64, %rdi
    sub $64, %rsi
    jmp .Lavx_count64
.Lavx_count32:
    cmp $32, %rsi
    jb .Lavx_reduce
    vpcmpeqb (%rdi), %ymm0, %ymm4
    vpand %ymm1, %ymm4, %ymm4
    vpsadbw %ymm2, %ymm4, %ymm4
    vpaddq %ymm4, %ymm3, %ymm3
    add $32, %rdi
    sub $32, %rsi
.Lavx_reduce:
    vpaddq %ymm5, %ymm3, %ymm3
    vextracti128 $1, %ymm3, %xmm4
    vpaddq %xmm4, %xmm3, %xmm3
    vpsrldq $8, %xmm3, %xmm4
    vpaddq %xmm4, %xmm3, %xmm3
    vmovq %xmm3, %rax
    vzeroupper
.Lavx_tail:
    test %rsi, %rsi
    jz .Lavx_done
    cmpb %dl, (%rdi)
    sete %cl
    movzbl %cl, %ecx
    add %rcx, %rax
    inc %rdi
    dec %rsi
    jmp .Lavx_tail
.Lavx_done:
    ret
.size scorch_count_avx2, .-scorch_count_avx2

/* Common prefix: rdi = a, rsi = b, rdx = shared readable length.
 * No vector load unless at least 32 bytes remain in both slices.
 * Not a constant-time comparison; never use for secrets.
 */
.p2align 4
.globl scorch_prefix_avx2
.type scorch_prefix_avx2,@function
scorch_prefix_avx2:
    xor %eax, %eax
.Lprefix_vector:
    cmp $32, %rdx
    jb .Lprefix_scalar
    vmovdqu (%rdi), %ymm0
    vpcmpeqb (%rsi), %ymm0, %ymm0
    vpmovmskb %ymm0, %ecx
    not %ecx
    jnz .Lprefix_mismatch
    add $32, %rax
    add $32, %rdi
    add $32, %rsi
    sub $32, %rdx
    jmp .Lprefix_vector
.Lprefix_mismatch:
    bsf %ecx, %ecx
    add %rcx, %rax
    vzeroupper
    ret
.Lprefix_scalar:
    vzeroupper
    test %rdx, %rdx
    jz .Lprefix_done
    movzbl (%rdi), %ecx
    cmpb %cl, (%rsi)
    jne .Lprefix_done
    inc %rax
    inc %rdi
    inc %rsi
    dec %rdx
    jmp .Lprefix_scalar
.Lprefix_done:
    ret
.size scorch_prefix_avx2, .-scorch_prefix_avx2

.section .note.GNU-stack,"",@progbits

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
.section .note.GNU-stack,"",@progbits

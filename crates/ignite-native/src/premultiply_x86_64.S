/* SPDX-License-Identifier: MPL-2.0
 * int scorch_premultiply_avx2(uint8_t *rgba, size_t blocks)
 * Each block contains exactly eight RGBA8 pixels. Return 1 iff all opaque.
 * Leaf function using only volatile registers on SysV and Windows x64.
 */
#ifdef __APPLE__
#define ENTRY _scorch_premultiply_avx2
#else
#define ENTRY scorch_premultiply_avx2
#endif
#ifdef _WIN32
#define PTR %rcx
#define COUNT %rdx
#else
#define PTR %rdi
#define COUNT %rsi
#endif

.text
.p2align 5
.Lalpha:
    .byte 3,128,3,128,7,128,7,128,11,128,11,128,15,128,15,128
    .byte 3,128,3,128,7,128,7,128,11,128,11,128,15,128,15,128
.Lround:
    .short 128
.Lscale:
    .short 257
.p2align 4
.globl ENTRY
#ifdef __ELF__
.type ENTRY,@function
#endif
ENTRY:
    mov $1, %eax
    test COUNT, COUNT
    jz .Ldone
    vpcmpeqd %ymm1, %ymm1, %ymm1
    vpslld $24, %ymm1, %ymm1
    /* Opaque PNGs often still decode as RGBA. Skip complete runs of
     * 32 opaque pixels before setting up the multiply constants. */
    cmp $4, COUNT
    jb .Lmixed
.p2align 4
.Lopaque:
    vmovdqu (PTR), %ymm0
    vmovdqu 64(PTR), %ymm2
    vpand 32(PTR), %ymm0, %ymm0
    vpand 96(PTR), %ymm2, %ymm2
    vpand %ymm2, %ymm0, %ymm0
    vptest %ymm1, %ymm0
    jnc .Lmixed
    add $128, PTR
    sub $4, COUNT
    cmp $4, COUNT
    jae .Lopaque
    test COUNT, COUNT
    jz .Ldone
.Lmixed:
    vpbroadcastw .Lround(%rip), %ymm4
    vpbroadcastw .Lscale(%rip), %ymm5
.p2align 4
.Lpixels:
    vmovdqu (PTR), %ymm0
    /* CF is set when every alpha bit is already set. Avoid the store. */
    vptest %ymm1, %ymm0
    jc .Lresume
    mov $0, %eax
    /* MOV preserves ZF, which detects transparent blocks with hidden RGB. */
    jz .Ltransparent

    /* Duplicate A into both word lanes. Replace A with 255 before
     * multiplication so the fourth channel becomes the original A. */
    vpshufb .Lalpha(%rip), %ymm0, %ymm2
    vpor %ymm1, %ymm0, %ymm0
    vpsllw $8, %ymm0, %ymm3
    vpsrlw $8, %ymm0, %ymm0
    vpsrlw $8, %ymm3, %ymm3

    /* GA and RB separately. For c = channel*A + 128 (max 65153),
     * high16(c*257) = (c + (c >> 8)) >> 8, matching Servo exactly. */
    vpmullw %ymm2, %ymm0, %ymm0
    vpmullw %ymm2, %ymm3, %ymm3
    vpaddw %ymm4, %ymm0, %ymm0
    vpaddw %ymm4, %ymm3, %ymm3
    vpmulhuw %ymm5, %ymm0, %ymm0
    vpmulhuw %ymm5, %ymm3, %ymm3
    vpsllw $8, %ymm0, %ymm0
    vpor %ymm3, %ymm0, %ymm0
    vmovdqu %ymm0, (PTR)
.Lnext:
    add $32, PTR
    dec COUNT
    jnz .Lpixels
    jmp .Ldone
.Lresume:
    /* A single translucent icon or border must not force every
     * following opaque row through the eight-pixel loop. Leave the
     * accumulated opacity result in eax unchanged on re-entry. */
    add $32, PTR
    dec COUNT
    jz .Ldone
    cmp $4, COUNT
    jae .Lopaque
    jmp .Lpixels
.Ltransparent:
    vpxor %ymm0, %ymm0, %ymm0
    vmovdqu %ymm0, (PTR)
    jmp .Lnext
.Ldone:
    vzeroupper
    ret
#ifdef __ELF__
.size ENTRY, .-ENTRY
.section .note.GNU-stack,"",@progbits
#endif

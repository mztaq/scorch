/* SPDX-License-Identifier: MPL-2.0
 * Bounded AVX2 scans. Only volatile registers on both x64 ABIs.
 * All lengths in bytes. Search requires len >= 16, CSS len >= 32.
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
/* HTML token ends: tab, LF, FF, CR, space and '>'. Each has a distinct
 * low nibble. Unused slots hold zero, whose own slot contains space.
 * PSHUFB zeroes non-ASCII indices, so those bytes never compare equal. */
.p2align 5
.Lhtml_stops:
    .byte 32,0,0,0,0,0,0,0,0,9,10,0,12,13,62,0
    .byte 32,0,0,0,0,0,0,0,0,9,10,0,12,13,62,0

.p2align 4
.globl SYMBOL(scorch_html_end)
SYMBOL(scorch_html_end):
    /* At least 32 bytes. Most HTML tag names end in the first vector. */
    vmovdqu .Lhtml_stops(%rip), %ymm0
    xor %eax, %eax
    sub $32, SECOND
1:
    vmovdqu (PTR,%rax), %ymm1
    vpshufb %ymm1, %ymm0, %ymm2
    vpcmpeqb %ymm1, %ymm2, %ymm2
    vpmovmskb %ymm2, %r9d
    test %r9d, %r9d
    jnz 3f
    cmp SECOND, %rax
    je 2f
    /* No prior byte matched. Clamp the last load to the slice end. */
    add $32, %rax
    cmp SECOND, %rax
    cmova SECOND, %rax
    jmp 1b
2:
    add $32, %rax
    vzeroupper
    ret
3:
    bsf %r9d, %r9d
    add %r9, %rax
    vzeroupper
    ret

.p2align 4
.globl SYMBOL(scorch_find_in_slice)
SYMBOL(scorch_find_in_slice):
    xor %eax, %eax
    vmovd BYTE_ARG, %xmm0
    vpbroadcastb %xmm0, %ymm0
    mov SECOND, %r11
    shr $5, SECOND
    jz 6f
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
.p2align 5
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
    vzeroupper
    ret
3:
    /* An overlap is safe after a miss. No byte before the suffix
     * matched, so the lowest set bit still gives the first hit. */
    cmp %r11, %rax
    je 8f
    lea -32(%r11), %rax
    vpcmpeqb (PTR,%rax), %ymm0, %ymm1
    vpmovmskb %ymm1, %r9d
    test %r9d, %r9d
    jnz 2b
7:
    mov %r11, %rax
8:
    vzeroupper
    ret
6:
    /* 16..31 bytes. Keep both unaligned loads inside the slice. */
    vpcmpeqb (PTR), %xmm0, %xmm1
    vpmovmskb %xmm1, %r9d
    test %r9d, %r9d
    jnz 2b
    lea -16(%r11), %rax
    vpcmpeqb (PTR,%rax), %xmm0, %xmm1
    vpmovmskb %xmm1, %r9d
    test %r9d, %r9d
    jnz 2b
    jmp 7b

/* Reject a non-ASCII group before borrowing CSS as UTF-8. Summarize
 * four blocks per iteration with one high-bit mask and no stores. */
.p2align 4
.globl SYMBOL(scorch_ascii_slice)
SYMBOL(scorch_ascii_slice):
    xor %eax, %eax
    mov SECOND, %r11
    and $31, %r11
    shr $5, SECOND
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
    /* PTR points just past the last full vector. End the final
     * load exactly at the CSS boundary, including for a 1-byte tail. */
    test %r11, %r11
    jz 8f
    vmovdqu -32(PTR,%r11), %ymm0
    vpmovmskb %ymm0, %r9d
    test %r9d, %r9d
    jnz 5f
8:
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
    /* Motion spanning both corner pixels needs no vector probes.
     * Preserve the exact byte offsets, including unchanged alpha. */
    mov (PTR), %r10d
    xor (SECOND), %r10d
    jz 8f
    mov -4(PTR,THIRD), %r11d
    xor -4(SECOND,THIRD), %r11d
    jz 8f
    bsf %r10d, %eax
    bsr %r11d, %r11d
    shr $3, %eax
    shr $3, %r11d
    lea -3(THIRD,%r11), %r11
    shl $32, %r11
    or %r11, %rax
    ret
8:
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
/* Skip equal 128-byte groups without extracting four separate masks.
 * A differing group goes to the exact byte search at the same offset.
 * YMM4 and YMM5 retain the row bound and remaining row count. */
.macro strip_probe
    vmovdqu (PTR,%rax), %ymm0
    vmovdqu 32(PTR,%rax), %ymm1
    vmovdqu 64(PTR,%rax), %ymm2
    vmovdqu 96(PTR,%rax), %ymm3
    vpxor (SECOND,%rax), %ymm0, %ymm0
    vpxor 32(SECOND,%rax), %ymm1, %ymm1
    vpxor 64(SECOND,%rax), %ymm2, %ymm2
    vpxor 96(SECOND,%rax), %ymm3, %ymm3
    vpor %ymm1, %ymm0, %ymm0
    vpor %ymm3, %ymm2, %ymm2
    vpor %ymm2, %ymm0, %ymm0
    vptest %ymm0, %ymm0
.endm

/* Horizontal bounds for a strip of RGBA rows. Stride >= 32 bytes.
 * Outside the current [left,right) each row can extend either edge.
 * The interior cannot change the upload rectangle, so never walk it.
 * Return exclusive right in the high half and left in the low half,
 * in bytes. No writes, no stack frame, only Win64/SysV scratch registers. */
.p2align 4
.globl SYMBOL(scorch_strip_edges)
SYMBOL(scorch_strip_edges):
    xor %eax, %eax
    cmp $32, THIRD
    jb .Lstrip_done
#ifdef _WIN32
    vmovq %r9, %xmm5
#else
    vmovq %rcx, %xmm5
#endif
    vptest %xmm5, %xmm5
    jz .Lstrip_done
    cmp $128, THIRD
    ja .Lstrip_general
    vmovq %xmm5, %r9
    cmp $64, %r9
    jbe .Lstrip_compact
.Lstrip_general:
    mov THIRD, %r10
    xor %r11d, %r11d
    lea -32(THIRD), %r9
    vmovq %r9, %xmm4
.p2align 4
.Lstrip_row:
    xor %eax, %eax
    test %r10, %r10
    jz .Lstrip_from_end
.Lstrip_left:
    vmovdqu (PTR,%rax), %ymm0
    vpcmpeqb (SECOND,%rax), %ymm0, %ymm0
    vpmovmskb %ymm0, %r9d
    not %r9d
    test %r9d, %r9d
    jnz .Lstrip_extend_left
    add $32, %rax
    cmp %r10, %rax
    jae .Lstrip_left_done
    mov %r10, %r9
    sub %rax, %r9
    cmp $128, %r9
    jae .Lstrip_left_group
.Lstrip_tail:
    /* A short final window overlaps the last equal bytes. */
    vmovq %xmm4, %r9
    cmp %r9, %rax
    cmova %r9, %rax
    jmp .Lstrip_left
.Lstrip_left_done:
    cmp THIRD, %rax
    jae .Lstrip_next
    jmp .Lstrip_from_end
.Lstrip_extend_left:
    bsf %r9d, %r9d
    add %rax, %r9
    cmp %r10, %r9
    cmovb %r9, %r10
.Lstrip_from_end:
    mov THIRD, %rax
    cmp %r11, %rax
    je .Lstrip_next
.Lstrip_right:
    sub $32, %rax
    jae .Lstrip_probe
    xor %eax, %eax
.Lstrip_probe:
    vmovdqu (PTR,%rax), %ymm0
    vpcmpeqb (SECOND,%rax), %ymm0, %ymm0
    vpmovmskb %ymm0, %r9d
    not %r9d
    test %r9d, %r9d
    jnz .Lstrip_extend_right
    cmp %r11, %rax
    jbe .Lstrip_next
    mov %rax, %r9
    sub %r11, %r9
    cmp $128, %r9
    jae .Lstrip_right_group
    jmp .Lstrip_right
.Lstrip_extend_right:
    bsr %r9d, %r9d
    lea 1(%rax,%r9), %rax
    cmp %r11, %rax
    cmova %rax, %r11
.Lstrip_next:
    /* Stop immediately once both outermost bytes are dirty. */
    test %r10, %r10
    jnz .Lstrip_more
    cmp THIRD, %r11
    je .Lstrip_pack
.Lstrip_more:
    add THIRD, PTR
    add THIRD, SECOND
    vmovq %xmm5, %r9
    dec %r9
    vmovq %r9, %xmm5
    jnz .Lstrip_row
.Lstrip_pack:
    xor %eax, %eax
    test %r11, %r11
    jz .Lstrip_done
    mov %r11, %rax
    shl $32, %rax
    or %r10, %rax
.Lstrip_done:
    vzeroupper
    ret

/* For narrow animations, reduce columns across the entire strip. Two
 * bounded windows overlap on odd strides. OR is idempotent, so the
 * overlap cannot change either edge. No per-row mask extraction. */
.p2align 4
.Lstrip_compact:
    /* A fully dirty first row already proves both bounds. */
    movzbl (PTR), %r10d
    cmpb (SECOND), %r10b
    je .Lstrip_reduce
    movzbl -1(PTR,THIRD), %r10d
    cmpb -1(SECOND,THIRD), %r10b
    je .Lstrip_reduce
    mov THIRD, %rax
    shl $32, %rax
    jmp .Lstrip_done
.Lstrip_reduce:
    vpxor %ymm0, %ymm0, %ymm0
    vpxor %ymm1, %ymm1, %ymm1
    cmp $64, THIRD
    ja .Lstrip_four
.p2align 4
.Lstrip_two_loop:
    vmovdqu (PTR), %ymm4
    vmovdqu -32(PTR,THIRD), %ymm5
    vpxor (SECOND), %ymm4, %ymm4
    vpxor -32(SECOND,THIRD), %ymm5, %ymm5
    vpor %ymm4, %ymm0, %ymm0
    vpor %ymm5, %ymm1, %ymm1
    add THIRD, PTR
    add THIRD, SECOND
    dec %r9
    jnz .Lstrip_two_loop
    vpxor %ymm4, %ymm4, %ymm4
    vpcmpeqb %ymm4, %ymm0, %ymm0
    vpcmpeqb %ymm4, %ymm1, %ymm1
    vpmovmskb %ymm0, %r10d
    vpmovmskb %ymm1, %r11d
    not %r10d
    not %r11d
    lea -32(THIRD), %r9
    jmp .Lstrip_masks
.Lstrip_four:
    vpxor %ymm2, %ymm2, %ymm2
    vpxor %ymm3, %ymm3, %ymm3
.p2align 4
.Lstrip_four_loop:
    vmovdqu (PTR), %ymm4
    vmovdqu 32(PTR), %ymm5
    vpxor (SECOND), %ymm4, %ymm4
    vpxor 32(SECOND), %ymm5, %ymm5
    vpor %ymm4, %ymm0, %ymm0
    vpor %ymm5, %ymm1, %ymm1
    vmovdqu -64(PTR,THIRD), %ymm4
    vmovdqu -32(PTR,THIRD), %ymm5
    vpxor -64(SECOND,THIRD), %ymm4, %ymm4
    vpxor -32(SECOND,THIRD), %ymm5, %ymm5
    vpor %ymm4, %ymm2, %ymm2
    vpor %ymm5, %ymm3, %ymm3
    add THIRD, PTR
    add THIRD, SECOND
    dec %r9
    jnz .Lstrip_four_loop
    vpxor %ymm4, %ymm4, %ymm4
    vpcmpeqb %ymm4, %ymm0, %ymm0
    vpcmpeqb %ymm4, %ymm1, %ymm1
    vpcmpeqb %ymm4, %ymm2, %ymm2
    vpcmpeqb %ymm4, %ymm3, %ymm3
    vpmovmskb %ymm0, %r10d
    vpmovmskb %ymm1, %r9d
    shl $32, %r9
    or %r9, %r10
    vpmovmskb %ymm2, %r11d
    vpmovmskb %ymm3, %r9d
    shl $32, %r9
    or %r9, %r11
    not %r10
    not %r11
    lea -64(THIRD), %r9
.Lstrip_masks:
    /* r10 and r11 contain one bit per differing byte. The high
     * window begins at r9. Only scan nonzero masks. */
    test %r10, %r10
    jnz .Lstrip_low
    test %r11, %r11
    jz .Lstrip_done
    bsf %r11, %rax
    add %r9, %rax
    jmp .Lstrip_high
.Lstrip_low:
    bsf %r10, %rax
    test %r11, %r11
    jnz .Lstrip_high
    mov %r10, %r11
    xor %r9d, %r9d
.Lstrip_high:
    bsr %r11, %r11
    lea 1(%r9,%r11), %r11
    shl $32, %r11
    or %r11, %rax
    jmp .Lstrip_done

/* Probe the outermost vector first for rows with changes on both
 * edges. Reach these loops only after seeing 32 unchanged bytes.
 * r9 counts the bytes still outside the known rectangle. */
.Lstrip_left_group:
    strip_probe
    jnz .Lstrip_left
    add $128, %rax
    sub $128, %r9
    jz .Lstrip_left_done
    cmp $128, %r9
    jae .Lstrip_left_group
    jmp .Lstrip_tail

.Lstrip_right_group:
    sub $128, %rax
    strip_probe
    jnz .Lstrip_right_hit
    sub $128, %r9
    jz .Lstrip_next
    cmp $128, %r9
    jae .Lstrip_right_group
    jmp .Lstrip_right
.Lstrip_right_hit:
    add $128, %rax
    jmp .Lstrip_right

/* Convert a run of Servo simple glyphs into WebRender's interleaved
 * {index, x, y}. Fourth argument: signed origin X in app units below
 * the bits of Y in CSS pixels. Return max advance : final X or -1.
 * Only xmm/ymm0-5 and volatile integer registers, including on Win64.
 * Prefix sums stay integral until the exact division by 60. */
.p2align 2
.Lglyph_scale:
    .float 60.0
.p2align 4
.globl SYMBOL(scorch_glyph_run)
SYMBOL(scorch_glyph_run):
#ifndef _WIN32
    mov %rcx, %r9
#endif
    mov %r9, %rax
    shr $32, %rax
    vmovd %eax, %xmm5
    vpbroadcastd %xmm5, %ymm5
    vpxor %ymm4, %ymm4, %ymm4
    cmp $8, THIRD
    jb .Lg_reduce
.p2align 4
.Lg_loop:
    vmovdqu (PTR), %ymm0
    vmovmskps %ymm0, %eax
    cmp $255, %eax
    jne .Lg_detail
    vpslld $2, %ymm0, %ymm1
    vpsrld $18, %ymm1, %ymm1
    vpmaxud %ymm1, %ymm4, %ymm4
    vpslld $16, %ymm0, %ymm0
    vpsrld $16, %ymm0, %ymm0

    /* Inclusive sums on two four-glyph halves, then carry across lanes. */
    vpslldq $4, %ymm1, %ymm2
    vpaddd %ymm2, %ymm1, %ymm3
    vpslldq $8, %ymm3, %ymm2
    vpaddd %ymm2, %ymm3, %ymm3
    vperm2i128 $0x08, %ymm3, %ymm3, %ymm2
    vpshufd $255, %ymm2, %ymm2
    vpaddd %ymm2, %ymm3, %ymm3
    vmovd %r9d, %xmm2
    vpbroadcastd %xmm2, %ymm2
    vpaddd %ymm2, %ymm3, %ymm3
    vextracti128 $1, %ymm3, %xmm2
    vpextrd $3, %xmm2, %r9d
    vpsubd %ymm1, %ymm3, %ymm3
    vcvtdq2ps %ymm3, %ymm3
    vbroadcastss .Lglyph_scale(%rip), %ymm2
    vdivps %ymm2, %ymm3, %ymm3

    /* Zip X with the indices. Insert Y in slots 2, 1, then 0 and 3. */
    vpunpckldq %ymm3, %ymm0, %ymm1
    vpunpckhdq %ymm3, %ymm0, %ymm0
    vpshufd $0x84, %ymm1, %ymm2
    vblendps $0x44, %ymm5, %ymm2, %ymm2
    vshufps $0x43, %ymm0, %ymm1, %ymm3
    vblendps $0x22, %ymm5, %ymm3, %ymm3
    vpshufd $0x38, %ymm0, %ymm0
    vblendps $0x99, %ymm5, %ymm0, %ymm0
    vmovdqu %xmm2, (SECOND)
    vmovdqu %xmm3, 16(SECOND)
    vmovdqu %xmm0, 32(SECOND)
    vextracti128 $1, %ymm2, 48(SECOND)
    vextracti128 $1, %ymm3, 64(SECOND)
    vextracti128 $1, %ymm0, 80(SECOND)
    add $32, PTR
    add $96, SECOND
    sub $8, THIRD
    cmp $8, THIRD
    jae .Lg_loop
.Lg_reduce:
    vextracti128 $1, %ymm4, %xmm0
    vpmaxud %xmm0, %xmm4, %xmm4
    vpsrldq $8, %xmm4, %xmm0
    vpmaxud %xmm0, %xmm4, %xmm4
    vpsrldq $4, %xmm4, %xmm0
    vpmaxud %xmm0, %xmm4, %xmm4
    vmovd %xmm4, %r10d
    test THIRD, THIRD
    jz .Lg_done
.Lg_tail:
    mov (PTR), %eax
    test %eax, %eax
    jns .Lg_detail
    movzwl %ax, %r11d
    mov %r11d, (SECOND)
    vcvtsi2ssl %r9d, %xmm0, %xmm0
    vdivss .Lglyph_scale(%rip), %xmm0, %xmm0
    vmovss %xmm0, 4(SECOND)
    vmovd %xmm5, 8(SECOND)
    shr $16, %eax
    and $16383, %eax
    add %eax, %r9d
    cmp %eax, %r10d
    cmovb %eax, %r10d
    add $4, PTR
    add $12, SECOND
    dec THIRD
    jnz .Lg_tail
.Lg_done:
    mov %r9d, %eax
    shl $32, %r10
    or %r10, %rax
    vzeroupper
    ret
.Lg_detail:
    mov $-1, %rax
    vzeroupper
    ret
#ifdef __ELF__
.section .note.GNU-stack,"",@progbits
#endif

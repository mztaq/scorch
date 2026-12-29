// SPDX-License-Identifier: MPL-2.0
// Aligned absolute per-range progress survives socket rotation. Count traffic
// separately so recovered bytes never inflate the measured transfer rate.
.bss
.balign 64
received: .zero 64
traffic: .zero 8
sample_at: .zero 8
display_size: .zero 8
.data
stats_format: .asciz "STATS %llu %llu %llu %lld\n"
.text

// rdi = context, rsi = number of bytes accepted by fwrite.
report_bytes:
    enter_fn
    mov rax,[rdi+POS]
    sub rax,[rdi+START]
    mov rcx,[rdi+SLOT]
    lea rdx,[rip+received]
    mov [rdx+rcx*8],rax
    lock add [rip+traffic],rsi
    call now_ms
    mov r12,[rip+sample_at]
    mov r13,rax
    sub r13,r12
    cmp r13,500
    jb .Lstats_done
    // Only one worker publishes each sample. The mutex also orders stdout.
    gate_op pthread_mutex_lock
    cmp [rip+sample_at],r12
    jne .Lstats_unlock
    add r12,r13
    mov [rip+sample_at],r12
    xor eax,eax
    xchg [rip+traffic],rax
    imul rax,rax,1000
    xor edx,edx
    div r13
    mov rcx,rax
    xor esi,esi
    lea rbx,[rip+received]
    mov edx,8
.Lsum_progress:
    add rsi,[rbx+rdx*8-8]
    dec edx
    jnz .Lsum_progress
    mov r8,-1
    mov rax,[rip+display_size]
    test rax,rax
    jz .Lstats_print
    test rcx,rcx
    jz .Lstats_print
    sub rax,rsi
    jbe .Lstats_print
    dec rax
    xor edx,edx
    div rcx
    lea r8,[rax+1]
.Lstats_print:
    mov rdx,[rip+display_size]
    lea rdi,[rip+stats_format]
    xor eax,eax
    ext printf
    xor edi,edi
    ext fflush
.Lstats_unlock:
    gate_op pthread_mutex_unlock
.Lstats_done:
    exit_fn

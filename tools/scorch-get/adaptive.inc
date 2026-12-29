// SPDX-License-Identifier: MPL-2.0
// One journal slot per fixed byte range. The number of sockets is a separate
// budget. Park waiting threads on a condition variable, never on an open socket.
.equ PERMIT,256
.equ YIELDING,264
.equ SAMPLE_MS,1000
.bss
.balign 16
// Storage for the native pthread objects on x86-64 Linux, Darwin and winpthreads.
gate: .zero 128
changed: .zero 128
active_count: .zero 8
unfinished: .zero 8
ceiling: .zero 8
budget: .zero 8
window_bytes: .zero 8
window_start: .zero 8
baseline: .zero 8
trial_from: .zero 8
confirm_drop: .zero 8
cooldown: .zero 8
blocked_until: .zero 8
last_error_time: .zero 8
failed: .zero 8
.data
limit_fmt: .asciz "LIMIT %u\n"
.text

now_ms:
    enter_fn 16
#ifdef _WIN32
    ext GetTickCount64
#else
#ifdef __APPLE__
    mov edi,6                       // CLOCK_MONOTONIC
#else
    mov edi,1
#endif
    mov rsi,rsp
    ext clock_gettime
    mov rax,[rsp+8]
    xor edx,edx
    mov ecx,1000000
    div rcx
    imul rdx,[rsp],1000
    add rax,rdx
#endif
    exit_fn 16

.macro gate_op operation
    lea rdi,[rip+gate]
    ext \operation
.endm
.macro wake_waiters
    lea rdi,[rip+changed]
    ext pthread_cond_broadcast
.endm

init_pool:
    enter_fn
    mov rax,[rip+workers]
    mov [rip+unfinished],rax
    mov [rip+ceiling],rax
    mov ecx,4
    cmp rax,rcx
    cmova rax,rcx
    mov [rip+budget],rax
    xor esi,esi
    gate_op pthread_mutex_init
    test eax,eax
    jnz .Linit_end
    lea rdi,[rip+changed]
    xor esi,esi
    ext pthread_cond_init
.Linit_end:
    exit_fn

// Called under the gate. Reset the sample whenever the budget changes.
set_limit:
    enter_fn
    cmp rdi,[rip+budget]
    je .Llimit_end
    mov [rip+budget],rdi
    mov QWORD PTR [rip+window_start],0
    mov rsi,rdi
    lea rdi,[rip+limit_fmt]
    xor eax,eax
    ext printf
    xor edi,edi
    ext fflush
    wake_waiters
.Llimit_end:
    exit_fn

// rdi = range context. After a server backoff, all new sockets wait until
// the same deadline. No connection is held while waiting.
admit:
    enter_fn
    mov rbx,rdi
.Ladmit_lock:
    gate_op pthread_mutex_lock
.Ladmit_check:
    cmp QWORD PTR [rip+failed],0
    jne .Ldenied
    mov rax,[rip+budget]
    cmp [rip+active_count],rax
    jb .Lcheck_deadline
    lea rdi,[rip+changed]
    lea rsi,[rip+gate]
    ext pthread_cond_wait
    test eax,eax
    jz .Ladmit_check
.Ldenied:
    gate_op pthread_mutex_unlock
    mov eax,1
    jmp .Ladmit_end
.Lcheck_deadline:
    call now_ms
    mov r12,[rip+blocked_until]
    sub r12,rax
    jbe .Lpermit
    gate_op pthread_mutex_unlock
#ifdef _WIN32
    mov edi,r12d
    ext Sleep
#else
    lea rax,[r12+999]
    xor edx,edx
    mov ecx,1000
    div rcx
    mov edi,eax
    ext sleep
#endif
    jmp .Ladmit_lock
.Lpermit:
    inc QWORD PTR [rip+active_count]
    mov QWORD PTR [rbx+PERMIT],1
    mov QWORD PTR [rbx+YIELDING],0
    gate_op pthread_mutex_unlock
    xor eax,eax
.Ladmit_end:
    exit_fn

// rdi = context, esi = 1 for a terminal result, 0 between attempts.
release_slot:
    enter_fn
    mov rbx,rdi
    mov r12d,esi
    gate_op pthread_mutex_lock
    cmp QWORD PTR [rbx+PERMIT],0
    je .Lreleased
    dec QWORD PTR [rip+active_count]
    mov QWORD PTR [rbx+PERMIT],0
.Lreleased:
    test r12d,r12d
    jz .Lsignal
    dec QWORD PTR [rip+unfinished]
    cmp QWORD PTR [rbx+RESULT],0
    je .Lsignal
    mov QWORD PTR [rip+failed],1
.Lsignal:
    wake_waiters
    gate_op pthread_mutex_unlock
    exit_fn

// An HTTP 429/503 lowers the ceiling for this transfer. One burst counts
// once, even when every in-flight socket gets the same response. rdi = delay
// in seconds (zero for a transport failure without a server deadline).
back_off:
    enter_fn
    mov rbx,rdi
    gate_op pthread_mutex_lock
    call now_ms
    imul rcx,rbx,1000
    add rcx,rax
    cmp rcx,[rip+blocked_until]
    jbe .Lcheck_burst
    mov [rip+blocked_until],rcx
.Lcheck_burst:
    mov rdx,rax
    sub rdx,[rip+last_error_time]
    cmp rdx,1000
    jae .Lreduce
    cmp QWORD PTR [rip+last_error_time],0
    je .Lreduce
    // Preserve a server ceiling even when a transport error arrived first.
    test rbx,rbx
    jz .Lbackoff_done
    mov rcx,[rip+budget]
    mov [rip+ceiling],rcx
    jmp .Lbackoff_done
.Lreduce:
    mov [rip+last_error_time],rax
    mov QWORD PTR [rip+window_start],0
    mov QWORD PTR [rip+trial_from],0
    mov QWORD PTR [rip+baseline],0
    mov QWORD PTR [rip+cooldown],3
    mov rdi,[rip+budget]
    shr rdi,1
    jnz .Lbackoff_limit
    inc rdi
.Lbackoff_limit:
    test rbx,rbx
    jz .Lapply_backoff
    mov [rip+ceiling],rdi
.Lapply_backoff:
    call set_limit
.Lbackoff_done:
    gate_op pthread_mutex_unlock
    exit_fn

// One-second windows measure aggregate bytes written per second. Compare
// a trial against the preceding rate. A wider pool must gain at least 10%.
// A narrower one is kept if it retains at least 90% of the previous rate.
sample_rate:
    enter_fn
    mov rbx,rdi                      // monotonic milliseconds
    mov rcx,rbx
    sub rcx,[rip+window_start]
    cmp QWORD PTR [rip+window_start],0
    je .Lsample_reset
    cmp rcx,SAMPLE_MS
    jb .Lsample_end
    xor eax,eax
    xchg [rip+window_bytes],rax
    imul rax,rax,1000
    xor edx,edx
    div rcx
    mov r12,rax
    mov r13,[rip+budget]
    mov r14,[rip+baseline]
    mov rdi,[rip+trial_from]
    test rdi,rdi
    jz .Lconsider_trial
    imul rax,r12,10
    imul rdx,r14,11
    cmp r13,rdi
    ja .Lcompare_rate
    imul rdx,r14,9
    // Retiring sockets checkpoint and close during the first window.
    // Confirm a loss in a second window against the same pre-trial rate.
    cmp rax,rdx
    jae .Lcompare_rate
    cmp QWORD PTR [rip+confirm_drop],0
    jne .Lcompare_rate
    mov QWORD PTR [rip+confirm_drop],1
    jmp .Lsample_finish
.Lcompare_rate:
    mov QWORD PTR [rip+trial_from],0
    mov QWORD PTR [rip+cooldown],4
    cmp rax,rdx
    jae .Lstore_rate
    // Failed trial. Go back to the previous budget and avoid oscillation.
    call set_limit
    jmp .Lsample_finish
.Lconsider_trial:
    cmp QWORD PTR [rip+cooldown],0
    je .Lcheck_speed
    dec QWORD PTR [rip+cooldown]
    jmp .Lstore_rate
.Lcheck_speed:
    cmp [rip+active_count],r13
    jne .Lstore_rate
    cmp r12,2097152                  // below 2 MiB/s: try fewer sockets
    jb .Ltry_less
    imul rax,r12,5
    imul rdx,r14,4
    cmp rax,rdx                      // or when throughput fell by 20%
    jb .Ltry_less
    lea rdi,[r13+r13]
    cmp rdi,[rip+ceiling]
    ja .Lstore_rate
    cmp rdi,[rip+unfinished]
    ja .Lstore_rate
    jmp .Ltry_limit
.Ltry_less:
    mov rdi,r13
    shr rdi,1
    jz .Lstore_rate
.Ltry_limit:
    mov QWORD PTR [rip+confirm_drop],0
    mov [rip+trial_from],r13
    call set_limit
.Lstore_rate:
    mov [rip+baseline],r12
    jmp .Lsample_finish
.Lsample_reset:
    xor eax,eax
    xchg [rip+window_bytes],rax
.Lsample_finish:
    mov [rip+window_start],rbx
.Lsample_end:
    exit_fn

// rdi = context, rsi = bytes just written. Only a retiring worker returns 1.
// It syncs its cursor and closes its socket before queuing the remaining suffix.
observe:
    enter_fn
    mov rbx,rdi
    // Keep the common write path free of mutexes. Only the timekeeper
    // and workers giving back permits need to enter the gate.
    lock add [rip+window_bytes],rsi
    call now_ms
    mov rdx,[rip+window_start]
    test rdx,rdx
    jz .Lobserve_locked
    sub rax,rdx
    cmp rax,SAMPLE_MS
    jae .Lobserve_locked
    mov rax,[rip+budget]
    cmp [rip+active_count],rax
    ja .Lobserve_locked
    xor eax,eax
    jmp .Lobserve_end
.Lobserve_locked:
    gate_op pthread_mutex_lock
    call now_ms
    mov rdi,rax
    call sample_rate
    xor r12d,r12d
    mov rax,[rip+budget]
    cmp [rip+active_count],rax
    jbe .Lkeep
    dec QWORD PTR [rip+active_count]
    mov QWORD PTR [rbx+PERMIT],0
    mov QWORD PTR [rbx+YIELDING],1
    inc r12d
.Lkeep:
    gate_op pthread_mutex_unlock
    mov eax,r12d
.Lobserve_end:
    exit_fn

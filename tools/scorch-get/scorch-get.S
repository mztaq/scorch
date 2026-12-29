// SPDX-License-Identifier: MPL-2.0
// x86-64 downloader. Build this preprocessed assembly with a GNU-compatible driver.
.intel_syntax noprefix
#include "abi.inc"

// A fixed-size identity record, then up to eight independent durable cursor pairs.
// Per-thread stdio handles prevent shared file positions.
.equ ID_SIZE,17424
.equ FINAL_URL,8192
.equ ETAG,16384
.equ TOTAL,17408
.equ MAGIC,17416
.equ START,0
.equ STOP,8
.equ POS,16
.equ SAVED,24
.equ DATA_FP,32
.equ MAP_FP,40
.equ HANDLE,48
.equ VERIFIED,56
.equ SLOT,64
.equ THREAD,72
.equ RESULT,80
.equ RANGE_TEXT,88
.equ EXPECT,144
.equ STRIDE,272

.bss
.balign 16
identity: .zero ID_SIZE
old: .zero ID_SIZE
contexts: .zero STRIDE*8
mapname: .zero 4096
partname: .zero 4096
condition: .zero 1056
target: .zero 8
lockfp: .zero 8
workers: .zero 8
resume: .zero 8
resumable: .zero 8

.data
usage: .asciz "Usage: scorch-get URL OUTPUT | scorch-get --resume OUTPUT"
resume_arg: .asciz "--resume"
stdin_arg: .asciz "--stdin"
updatefile: .asciz "r+b"
path_map: .asciz "%s.scorch"
path_part: .asciz "%s.part"
http: .asciz "http://"
https: .asciz "https://"
protocols: .asciz "http,https"
secure: .asciz "https"
agent: .asciz "Scorch/1"
probe_range: .asciz "0-0"
range_header: .asciz "Content-Range"
etag_header: .asciz "ETag"
encoding_header: .asciz "Content-Encoding"
identity_coding: .asciz "identity"
prefix: .asciz "bytes 0-0/"
range_fmt: .asciz "%llu-%llu"
expect_fmt: .asciz "bytes %llu-%llu/%llu"
condition_fmt: .asciz "If-Match: %s"
start_fmt: .asciz "START %u %llu\n"
progress_fmt: .asciz "PART %u %llu\n"
retry_msg: .asciz "RETRY"
done_msg: .asciz "DONE"
changed_msg: .asciz "Remote file changed or resume no longer supported. Kept previous partial file."
stopped_msg: .asciz "Transfer interrupted. Retry with --resume and the same output path."
error_msg: .asciz "Check URL, output path, permissions and existing files."
single_msg: .asciz "Single stream. Interrupted transfers on this server restart at byte zero."
.text
#include "connect.inc"
#include "files.inc"
#include "adaptive.inc"
#include "progress.inc"
#include "jobs.inc"

// FILE* -> 0 only when all buffered data reached the storage device.
durable:
    enter_fn
    mov rbx,rdi
    ext fflush
    test eax,eax
    jnz .Lsync_end
    mov rdi,rbx
    ext file_no
    mov edi,eax
    ext sync_fd
.Lsync_end:
    exit_fn

// rdi=handle, rsi=header name. Reject duplicate fields.
header:
    enter_fn 16
    xor edx,edx
    mov ecx,1
    mov r8d,-1
    mov r9,rsp
    ext curl_easy_header
    test eax,eax
    jnz .Lno_header
    mov rax,[rsp]
    cmp QWORD PTR [rax+16],1
    jne .Lno_header
    mov rax,[rax+8]
    jmp .Lheader_end
.Lno_header:
    xor eax,eax
.Lheader_end:
    exit_fn 16

// Get the actual response status. curl's long is 32 bits on Windows.
status:
    enter_fn 16
    mov QWORD PTR [rsp],0
    mov esi,0x200002
    mov rdx,rsp
    xor eax,eax
    ext curl_easy_getinfo
    mov eax,[rsp]
    exit_fn 16

.macro option id, arg
    mov rdi,rbx
    mov esi,\id
    mov rdx,\arg
    xor eax,eax
    ext curl_easy_setopt
    test eax,eax
    jnz 99f
.endm
.macro opt_ptr id, sym
    lea r10,[rip+\sym]
    option \id,r10
.endm
// rdi=URL. libcurl >= 7.85, require strict HTTP(S) and default TLS verification.
new_handle:
    enter_fn
    mov r12,rdi
    ext curl_easy_init
    test rax,rax
    jz .Lhandle_end
    mov rbx,rax
    option 10002,r12
#ifdef _WIN32
    option 216,16                    // CURLSSLOPT_NATIVE_CA
#endif
    opt_ptr 10318,protocols
    option 278,1 // Disallow usernames in URLs, including checkpoint input
    opt_ptr 10319,secure
    opt_ptr 10018,agent
    option 99,1
    option 78,15
    option 19,1
    option 20,30
    option 68,6
    option 84,2
    opt_ptr 20163,open_socket
    opt_ptr 20148,socket_ready
    mov rax,rbx
    jmp .Lhandle_end
99:
    mov rdi,rbx
    ext curl_easy_cleanup
    xor eax,eax
.Lhandle_end:
    exit_fn

probe_sink:
    callback
    mov rax,rsi
    imul rax,rdx
    cmp rax,1
    jbe .Lprobe_end
    xor eax,eax
.Lprobe_end:
    callback_ret

// Save the effective URL, length and strong ETag before issuing any range GET.
probe:
    enter_fn 32
    lea rdi,[rip+identity]
    call new_handle
    test rax,rax
    jz .Lprobe_error
    mov rbx,rax
    lea rdi,[rip+identity]
    lea rsi,[rip+http]
    mov edx,7
    ext strncmp
    test eax,eax
    jnz 1f
    opt_ptr 10319,protocols
1:
    option 52,1
    opt_ptr 10007,probe_range
    opt_ptr 20011,probe_sink
    mov rdi,rbx
    ext curl_easy_perform
    mov r12d,eax
    mov rdi,rbx
    call status
    cmp eax,200
    je .Lplain
    cmp eax,416
    je .Lplain
    cmp eax,206
    jne .Lprobe_failed
    test r12d,r12d
    jnz .Lprobe_failed
    mov rdi,rbx
    lea rsi,[rip+range_header]
    call header
    test rax,rax
    jz .Lplain
    mov r13,rax
    mov rdi,rax
    lea rsi,[rip+prefix]
    mov edx,10
    ext strncmp
    test eax,eax
    jne .Lplain
    lea rdi,[r13+10]
    mov rsi,rsp
    mov edx,10
    ext strtoull
    mov rdx,[rsp]
    cmp BYTE PTR [rdx],0
    jne .Lplain
    test rax,rax
    jle .Lplain
    mov [rip+identity+TOTAL],rax
    mov rdi,rbx
    lea rsi,[rip+etag_header]
    call header
    test rax,rax
    jz .Lplain
    mov r13,rax
    mov rdi,rax
    ext strlen
    cmp rax,2
    jb .Lplain
    cmp rax,1023
    ja .Lplain
    cmp BYTE PTR [r13],34
    jne .Lplain
    cmp BYTE PTR [r13+rax-1],34
    jne .Lplain
    // Reject controls, embedded quotes and whitespace in opaque tags.
    mov rcx,1
.Ltag_char:
    lea rdx,[rcx+1]
    cmp rdx,rax
    jae .Ltag_ok
    movzx esi,BYTE PTR [r13+rcx]
    cmp esi,33
    jb .Lplain
    cmp esi,34
    je .Lplain
    cmp esi,127
    je .Lplain
    inc rcx
    jmp .Ltag_char
.Ltag_ok:
    lea rdi,[rip+identity+ETAG]
    mov rsi,r13
    ext strcpy
    mov QWORD PTR [rip+resumable],1
    jmp .Lprobe_url
.Lplain:
    mov QWORD PTR [rip+identity+TOTAL],0
    mov QWORD PTR [rip+resumable],0
.Lprobe_url:
    mov rdi,rbx
    mov esi,0x100001
    mov rdx,rsp
    xor eax,eax
    ext curl_easy_getinfo
    test eax,eax
    jnz .Lprobe_failed
    mov rdi,[rsp]
    ext strlen
    cmp rax,8192
    jae .Lprobe_failed
    lea rdi,[rip+identity+FINAL_URL]
    mov rsi,[rsp]
    ext strcpy
    xor r12d,r12d
    jmp .Lprobe_cleanup
99:
.Lprobe_failed:
    mov r12d,1
.Lprobe_cleanup:
    mov rdi,rbx
    ext curl_easy_cleanup
    mov eax,r12d
    jmp .Lprobe_return
.Lprobe_error:
    mov eax,1
.Lprobe_return:
    exit_fn 32

// Do not write a byte until this response matches the requested representation.
validate:
    enter_fn
    mov r12,rdi
    mov rbx,[r12+HANDLE]
    mov rdi,rbx
    call status
    cmp QWORD PTR [rip+resumable],0
    je .Lwant_plain
    cmp eax,206
    jne .Linvalid
    mov rdi,rbx
    lea rsi,[rip+range_header]
    call header
    test rax,rax
    jz .Linvalid
    mov rdi,rax
    lea rsi,[r12+EXPECT]
    ext strcmp
    test eax,eax
    jne .Linvalid
    mov rdi,rbx
    lea rsi,[rip+etag_header]
    call header
    test rax,rax
    jz .Linvalid
    mov rdi,rax
    lea rsi,[rip+identity+ETAG]
    ext strcmp
    test eax,eax
    jne .Linvalid
    jmp .Lcoding
.Lwant_plain:
    cmp eax,200
    jne .Linvalid
    // Single streams still expose progress when Content-Length is available.
    mov QWORD PTR [rip+display_size],0
    mov rdi,rbx
    mov esi,0x60000f
    lea rdx,[rip+display_size]
    xor eax,eax
    ext curl_easy_getinfo
    cmp QWORD PTR [rip+display_size],0
    jge .Lcoding
    mov QWORD PTR [rip+display_size],0
.Lcoding:
    mov rdi,rbx
    lea rsi,[rip+encoding_header]
    call header
    test rax,rax
    jz .Lvalid
    mov rdi,rax
    lea rsi,[rip+identity_coding]
    ext strcmp
    test eax,eax
    jne .Linvalid
.Lvalid:
    mov QWORD PTR [r12+VERIFIED],1
    xor eax,eax
    jmp .Lvalidate_end
.Linvalid:
    mov eax,1
.Lvalidate_end:
    exit_fn

// Order matters: sync payload before recording its cursor. A torn cursor
// pair only invalidates its own lane. The journal never trusts file size alone.
checkpoint:
    enter_fn 16
    mov rbx,rdi
    mov rdi,[rbx+DATA_FP]
    call durable
    test eax,eax
    jnz .Lcheckpoint_fail
    mov r12,[rbx+POS]
    mov [rsp],r12
    mov rax,r12
    not rax
    mov [rsp+8],rax
    mov rdi,[rbx+MAP_FP]
    mov rsi,[rbx+SLOT]
    shl rsi,4
    add rsi,ID_SIZE
    xor edx,edx
    ext seek64
    test eax,eax
    jnz .Lcheckpoint_fail
    mov rdi,rsp
    mov esi,16
    mov edx,1
    mov rcx,[rbx+MAP_FP]
    ext fwrite
    cmp eax,1
    jne .Lcheckpoint_fail
    mov rdi,[rbx+MAP_FP]
    call durable
    test eax,eax
    jne .Lcheckpoint_fail
    mov [rbx+SAVED],r12
    mov rdx,r12
    sub rdx,[rbx+START]
    lea rdi,[rip+progress_fmt]
    mov esi,[rbx+SLOT]
    xor eax,eax
    ext printf
    xor edi,edi
    ext fflush
    xor eax,eax
    jmp .Lcheckpoint_end
.Lcheckpoint_fail:
    mov eax,1
.Lcheckpoint_end:
    exit_fn 16

receive:
    callback
    enter_fn
    mov rbx,rcx
    mov r12,rdi
    mov r13,rsi
    imul r13,rdx
    cmp QWORD PTR [rbx+VERIFIED],0
    jne .Lwrite
    mov rdi,rbx
    call validate
    test eax,eax
    jnz .Lwrite_error
.Lwrite:
    mov rax,[rbx+STOP]
    sub rax,[rbx+POS]
    cmp r13,rax
    ja .Lwrite_error
    mov rdi,r12
    mov esi,1
    mov rdx,r13
    mov rcx,[rbx+DATA_FP]
    ext fwrite
    cmp rax,r13
    jne .Lwrite_error
    add [rbx+POS],rax
    mov rdi,rbx
    mov rsi,rax
    call report_bytes
    mov rax,[rbx+POS]
    // Only mark the final byte complete after curl confirms the entire response.
    cmp rax,[rbx+STOP]
    je .Lwritten
    cmp QWORD PTR [rip+workers],1
    je .Lperiodic
    mov rdi,rbx
    mov rsi,r13
    call observe
    test eax,eax
    jz .Lperiodic
    // Return a short write to curl only after syncing the retiring range.
    mov rdi,rbx
    call checkpoint
    test eax,eax
    jz .Lwrite_error
    mov QWORD PTR [rbx+YIELDING],0  // disk failure, never a scheduling retry
    jmp .Lwrite_error
.Lperiodic:
    mov rax,[rbx+POS]
    sub rax,[rbx+SAVED]
    cmp rax,1048576
    jb .Lwritten
    mov rdi,rbx
    call checkpoint
    test eax,eax
    jnz .Lwrite_error
.Lwritten:
    mov rax,r13
    jmp .Lwrite_end
.Lwrite_error:
    xor eax,eax
.Lwrite_end:
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    callback_ret

// Each lane owns two FILE streams. A failed request is retried from the
// last synced cursor, never from the end of a sparse file.
worker:
    callback
    enter_fn 32
    mov r12,rdi
    mov r14d,0
    mov QWORD PTR [r12+RESULT],1
    lea rdi,[rip+mapname]
    xor esi,esi
    call open_sidecar
    test rax,rax
    jz .Lworker_done
    mov [r12+MAP_FP],rax
    lea rdi,[rip+partname]
    xor esi,esi
    call open_sidecar
    test rax,rax
    jz .Lclose_map
    mov [r12+DATA_FP],rax
    mov rax,[r12+START]
    mov [r12+SAVED],rax
    cmp QWORD PTR [rip+resumable],0
    je .Lattempt
    mov rdi,[r12+MAP_FP]
    mov rsi,[r12+SLOT]
    shl rsi,4
    add rsi,ID_SIZE
    xor edx,edx
    ext seek64
    test eax,eax
    jne .Lclose_data
    mov rdi,rsp
    mov esi,16
    mov edx,1
    mov rcx,[r12+MAP_FP]
    ext fread
    cmp eax,1
    jne .Lattempt
    mov rax,[rsp+8]
    not rax
    cmp rax,[rsp]
    jne .Lattempt
    cmp rax,[r12+START]
    jb .Lattempt
    cmp rax,[r12+STOP]
    ja .Lattempt
    cmp rax,[rip+part_size]
    ja .Lattempt
    mov [r12+SAVED],rax
    mov rdx,rax
    sub rdx,[r12+START]
    lea rdi,[rip+progress_fmt]
    mov esi,[r12+SLOT]
    xor eax,eax
    ext printf
.Lattempt:
    mov rsi,[r12+SAVED]
    cmp QWORD PTR [rip+resumable],0
    jne .Lseek
    // Single stream servers cannot promise byte identity across requests.
    mov rdi,[r12+DATA_FP]
    call truncate_file
    test eax,eax
    jnz .Lclose_data
    xor esi,esi
    mov [r12+SAVED],rsi
.Lseek:
    mov [r12+POS],rsi
    mov rax,rsi
    sub rax,[r12+START]
    mov rdx,[r12+SLOT]
    lea rcx,[rip+received]
    mov [rcx+rdx*8],rax
    cmp rsi,[r12+STOP]
    je .Lworker_ok
    mov rdi,[r12+DATA_FP]
    xor edx,edx
    ext seek64
    test eax,eax
    jnz .Lclose_data
    mov rdi,r12
    call admit
    test eax,eax
    jnz .Lclose_data
    mov QWORD PTR [r12+VERIFIED],0
    xor r15d,r15d
    lea rdi,[rip+identity+FINAL_URL]
    call new_handle
    test rax,rax
    jz .Lclose_data
    mov rbx,rax
    mov [r12+HANDLE],rax
    option 45,1                     // CURLOPT_FAILONERROR
    opt_ptr 20011,receive
    option 10001,r12
    cmp QWORD PTR [rip+resumable],0
    je .Lperform
    lea rdi,[r12+RANGE_TEXT]
    mov esi,56
    lea rdx,[rip+range_fmt]
    mov rcx,[r12+POS]
    mov r8,[r12+STOP]
    dec r8
    xor eax,eax
    ext snprintf
    lea rdi,[r12+EXPECT]
    mov esi,112
    lea rdx,[rip+expect_fmt]
    mov rcx,[r12+POS]
    mov r8,[r12+STOP]
    dec r8
    mov r9,[rip+identity+TOTAL]
    xor eax,eax
    ext snprintf
    lea r10,[r12+RANGE_TEXT]
    option 10007,r10
    xor edi,edi
    lea rsi,[rip+condition]
    ext curl_slist_append
    test rax,rax
    jz 99f
    mov r15,rax
    option 10023,r15
.Lperform:
    mov rdi,rbx
    ext curl_easy_perform
    mov r13d,eax
    test eax,eax
    jnz .Lrequest_failed
    mov rdi,r12
    call validate
    test eax,eax
    jne 99f
    cmp QWORD PTR [rip+resumable],0
    je .Lsave_final
    mov rax,[r12+POS]
    cmp rax,[r12+STOP]
    jne 99f
.Lsave_final:
    mov rdi,r12
    call checkpoint
    test eax,eax
    jnz 99f
    mov QWORD PTR [r12+RESULT],0
    jmp .Ldispose
.Lrequest_failed:
    cmp QWORD PTR [r12+YIELDING],0
    je .Lcheck_http_error
    mov r13d,2                       // voluntary yield, no retry penalty
    jmp .Ldispose
.Lcheck_http_error:
    cmp r13d,22                      // CURLE_HTTP_RETURNED_ERROR
    jne .Ltransport
    mov rdi,rbx
    call status
    cmp eax,429
    je .Llimited
    cmp eax,503
    jne 99f
.Llimited:
    mov QWORD PTR [rsp],0
    mov rdi,rbx
    mov esi,0x600039                 // CURLINFO_RETRY_AFTER
    mov rdx,rsp
    xor eax,eax
    ext curl_easy_getinfo
    mov rdi,[rsp]
    cmp rdi,60                       // park long waits for manual resume
    ja .Llong_delay
    test rdi,rdi
    jnz .Lrate_limited
    mov edi,2
    mov ecx,r14d
    shl edi,cl
.Lrate_limited:
    call back_off
    cmp r14d,4
    jae 99f
    inc r14d
    mov r13d,2                       // admit enforces the shared deadline
    jmp .Ldispose
.Llong_delay:
    gate_op pthread_mutex_lock
    mov QWORD PTR [rip+failed],1
    wake_waiters
    gate_op pthread_mutex_unlock
    jmp 99f
.Ltransport:
    // Retry transport failures, never an invalid response or disk error.
    cmp r13d,6
    je .Lagain
    cmp r13d,7
    je .Lagain
    cmp r13d,18
    je .Lagain
    cmp r13d,28
    je .Lagain
    cmp r13d,52
    je .Lagain
    cmp r13d,55
    je .Lagain
    cmp r13d,56
    jne 99f
.Lagain:
    xor edi,edi
    call back_off
    cmp r14d,4
    jae 99f
    inc r14d
    mov r13d,1
    jmp .Ldispose
99:
    xor r13d,r13d
.Ldispose:
    mov rdi,rbx
    ext curl_easy_cleanup
    mov rdi,r15
    ext curl_slist_free_all
    test r13d,r13d
    jz .Lclose_data
    mov rdi,r12
    xor esi,esi
    call release_slot
    cmp r13d,2
    je .Lattempt
    lea rdi,[rip+retry_msg]
    ext puts
    xor edi,edi
    ext fflush
    mov ecx,r14d
    mov edi,1
    shl edi,cl
#ifdef _WIN32
    imul edi,1000
    ext Sleep
#else
    ext sleep
#endif
    jmp .Lattempt
.Lworker_ok:
    mov QWORD PTR [r12+RESULT],0
.Lclose_data:
    mov rdi,[r12+DATA_FP]
    ext fclose
.Lclose_map:
    mov rdi,[r12+MAP_FP]
    ext fclose
.Lworker_done:
    mov rdi,r12
    mov esi,1
    call release_slot
    xor eax,eax
    add rsp,32
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    callback_ret

truncate_file:
    enter_fn
    mov rbx,rdi
    ext fflush
    test eax,eax
    jne .Ltruncated
    mov rdi,rbx
    ext file_no
    mov edi,eax
    xor esi,esi
#ifdef _WIN32
    ext _chsize_s
#else
    ext ftruncate
#endif
.Ltruncated:
    exit_fn

.bss
part_size: .zero 8
.data
#ifdef _WIN32
#define tell64 _ftelli64
#else
#define tell64 ftello
#endif
.text
save_identity:
    enter_fn
    mov rdi,[rip+lockfp]
    xor esi,esi
    xor edx,edx
    ext seek64
    test eax,eax
    jnz .Lsaved
    lea rdi,[rip+identity]
    mov esi,ID_SIZE
    mov edx,1
    mov rcx,[rip+lockfp]
    ext fwrite
    cmp eax,1
    jne .Lsave_error
    mov rdi,[rip+lockfp]
    call durable
    jmp .Lsaved
.Lsave_error:
    mov eax,1
.Lsaved:
    exit_fn

#ifdef __APPLE__
.globl _main
_main:
#else
.globl main
main:
#endif
    callback
    enter_fn 32
    cmp edi,3
    jne .Lusage
    mov r12,[rsi+8]
    mov r13,[rsi+16]
    mov [rip+target],r13
#ifndef _WIN32
    mov edi,63
    ext umask
#endif
    lea rdi,[rip+job_env]
    ext getenv
    mov [rip+job_path],rax
    mov rdi,r13
    xor esi,esi
    ext access_file
    test eax,eax
    jz .Lerror
    lea rdi,[rip+mapname]
    mov esi,4096
    lea rdx,[rip+path_map]
    mov rcx,r13
    xor eax,eax
    ext snprintf
    cmp eax,4096
    jae .Lerror
    lea rdi,[rip+partname]
    mov esi,4096
    lea rdx,[rip+path_part]
    mov rcx,r13
    xor eax,eax
    ext snprintf
    cmp eax,4096
    jae .Lerror
    mov rdi,r12
    lea rsi,[rip+resume_arg]
    ext strcmp
    test eax,eax
    jz .Lresume_job
    mov rdi,r12
    lea rsi,[rip+recover_arg]
    ext strcmp
    test eax,eax
    jnz .Lcheck_cancel
    mov QWORD PTR [rip+job_action],1
    jmp .Lresume_job
.Lcheck_cancel:
    mov rdi,r12
    lea rsi,[rip+cancel_arg]
    ext strcmp
    test eax,eax
    jnz .Lnew
    mov QWORD PTR [rip+job_action],2
.Lresume_job:
    mov QWORD PTR [rip+resume],1
    xor esi,esi
    jmp .Lopen_state
.Lnew:
    mov rdi,r12
    lea rsi,[rip+stdin_arg]
    ext strcmp
    test eax,eax
    jnz .Largument
    // Browser handoff uses stdin, keeping signed links out of process lists.
    lea r12,[rip+identity]
    xor r14d,r14d
.Lread_url:
    ext getchar
    cmp eax,-1
    je .Lcheck_url
    cmp eax,10
    je .Lcheck_url
    cmp eax,32
    jb .Lerror
    cmp r14,8191
    jae .Lerror
    mov [r12+r14],al
    inc r14
    jmp .Lread_url
.Largument:
    mov rdi,r12
    ext strlen
    cmp rax,8192
    jae .Lerror
    lea rdi,[rip+identity]
    mov rsi,r12
    ext strcpy
.Lcheck_url:
    lea rdi,[rip+identity]
    lea rsi,[rip+https]
    mov edx,8
    ext strncmp
    test eax,eax
    jz .Lnew_valid
    lea rdi,[rip+identity]
    lea rsi,[rip+http]
    mov edx,7
    ext strncmp
    test eax,eax
    jnz .Lusage
.Lnew_valid:
    mov esi,1
.Lopen_state:
    lea rdi,[rip+mapname]
    call open_sidecar
    test rax,rax
    jz .Lerror
    mov [rip+lockfp],rax
    mov rdi,rax
    ext file_no
    mov edi,eax
#ifdef _WIN32
    mov r14d,eax
    mov esi,32768
    xor edx,edx
    ext _lseeki64
    mov edi,r14d
    mov esi,2
    mov edx,1
    ext _locking
#else
    mov esi,6 // LOCK_EX | LOCK_NB
    ext flock
#endif
    test eax,eax
    jnz .Lerror
    mov rdi,[rip+lockfp]
    ext rewind
    cmp QWORD PTR [rip+resume],0
    je .Lcreate_part
    lea rdi,[rip+old]
    mov esi,ID_SIZE
    mov edx,1
    mov rcx,[rip+lockfp]
    ext fread
    cmp eax,1
    jne .Lerror
    cmp QWORD PTR [rip+old+MAGIC],0x53434731
    je 1f
    cmp QWORD PTR [rip+old+MAGIC],0x53434732
    jne .Lerror
1:
    cmp BYTE PTR [rip+old+8191],0
    jne .Lerror
    lea rdi,[rip+identity]
    lea rsi,[rip+old]
    mov edx,8192
    ext memcpy
    lea rdi,[rip+partname]
    xor esi,esi
    call open_sidecar
    test rax,rax
    jz .Lerror
    mov r14,rax
    mov rdi,rax
    xor esi,esi
    mov edx,2
    ext seek64
    test eax,eax
    jnz .Lerror
    mov rdi,r14
    ext tell64
    test rax,rax
    js .Lerror
    mov [rip+part_size],rax
    mov rdi,r14
    ext fclose
    jmp .Linit
.Lcreate_part:
    lea rdi,[rip+partname]
    mov esi,1
    call open_sidecar
    test rax,rax
    jnz .Lpart_ready
    mov rdi,[rip+lockfp]
    ext fclose
    lea rdi,[rip+mapname]
    ext rm_file
    jmp .Lerror
.Lpart_ready:
    mov rdi,rax
    ext fclose
    mov QWORD PTR [rip+identity+MAGIC],0x53434731
    call save_identity
    test eax,eax
    jnz .Lerror
.Linit:
    call bind_job
    test eax,eax
    jnz .Lerror
    cmp QWORD PTR [rip+job_action],2
    jne .Lnetwork
    // Only remove the verified pair. Never remove or replace the final path.
    lea rdi,[rip+partname]
    ext rm_file
    test eax,eax
    jnz .Lerror
    jmp .Lremove_state
.Lnetwork:
    mov QWORD PTR [rip+identity+MAGIC],0x53434731
    mov edi,3
    ext curl_global_init
    test eax,eax
    jne .Lerror
    call probe
    test eax,eax
    jnz .Lstopped
    cmp BYTE PTR [rip+old+FINAL_URL],0
    je .Lrecord
    cmp BYTE PTR [rip+old+ETAG],0
    je .Lrecord
    // Preserve the original range geometry when resuming an older download.
    mov rax,[rip+old+MAGIC]
    mov [rip+identity+MAGIC],rax
    lea rdi,[rip+identity]
    lea rsi,[rip+old]
    mov edx,ID_SIZE
    ext memcmp
    test eax,eax
    jnz .Lchanged
    mov rax,[rip+part_size]
    cmp rax,[rip+identity+TOTAL]
    ja .Lchanged
    jmp .Ldivide
.Lrecord:
    cmp QWORD PTR [rip+identity+TOTAL],16777216
    jb 2f
    mov QWORD PTR [rip+identity+MAGIC],0x53434732
2:
    // A plain stream might now support ranges with a shorter representation.
    cmp QWORD PTR [rip+part_size],0
    je 1f
    lea rdi,[rip+partname]
    xor esi,esi
    call open_sidecar
    test rax,rax
    jz .Lerror
    mov r14,rax
    mov rdi,rax
    call truncate_file
    test eax,eax
    jnz .Lerror
    mov rdi,r14
    ext fclose
    mov QWORD PTR [rip+part_size],0
1:
    // Never carry cursor pairs from a previous non-resumable attempt.
    mov rdi,[rip+lockfp]
    call truncate_file
    test eax,eax
    jnz .Lerror
    call save_identity
    test eax,eax
    jnz .Lerror
.Ldivide:
    mov QWORD PTR [rip+workers],1
    cmp QWORD PTR [rip+resumable],0
    jne .Lrange_mode
    lea rdi,[rip+single_msg]
    ext puts
    mov r14,0x7fffffffffffffff
    jmp .Llaunch
.Lrange_mode:
    lea rdi,[rip+condition]
    mov esi,1056
    lea rdx,[rip+condition_fmt]
    lea rcx,[rip+identity+ETAG]
    xor eax,eax
    ext snprintf
    mov r14,[rip+identity+TOTAL]
    cmp r14,1048576
    jb .Llaunch
    cmp QWORD PTR [rip+identity+MAGIC],0x53434732
    jne .Lfour_ranges
    mov QWORD PTR [rip+workers],8
    shr r14,3
    jmp .Llaunch
.Lfour_ranges:
    mov QWORD PTR [rip+workers],4
    shr r14,2
.Llaunch:
    mov rax,[rip+identity+TOTAL]
    mov [rip+display_size],rax
    call now_ms
    mov [rip+sample_at],rax
    call init_pool
    test eax,eax
    jnz .Lstopped
    lea rdi,[rip+start_fmt]
    mov rsi,[rip+budget]
    mov rdx,[rip+identity+TOTAL]
    xor eax,eax
    ext printf
    xor edi,edi
    ext fflush
    xor r12d,r12d
    lea rbx,[rip+contexts]
.Lspawn:
    mov [rbx+SLOT],r12
    mov rax,r12
    imul rax,r14
    mov [rbx+START],rax
    add rax,r14
    inc r12
    cmp r12,[rip+workers]
    jne .Lbounds
    cmp QWORD PTR [rip+resumable],0
    je .Lbounds
    mov rax,[rip+identity+TOTAL]
.Lbounds:
    mov [rbx+STOP],rax
    lea rdi,[rbx+THREAD]
    xor esi,esi
    lea rdx,[rip+worker]
    mov rcx,rbx
    ext pthread_create
    test eax,eax
    jnz .Lstopped
    add rbx,STRIDE
    cmp r12,[rip+workers]
    jb .Lspawn
    lea rbx,[rip+contexts]
    xor r15d,r15d
.Ljoin:
    mov rdi,[rbx+THREAD]
    xor esi,esi
    ext pthread_join
    or r15d,eax
    or r15d,[rbx+RESULT]
    add rbx,STRIDE
    dec r12
    jnz .Ljoin
    ext curl_global_cleanup
    test r15d,r15d
    jnz .Lstopped
    // Atomic publication with no overwrite, even if the target appeared mid-transfer.
#ifdef _WIN32
    lea rdi,[rip+partname]
    mov rsi,[rip+target]
    ext MoveFileA
    test eax,eax
    jz .Lerror
#else
    lea rdi,[rip+partname]
    mov rsi,[rip+target]
    ext link
    test eax,eax
    jnz .Lerror
    lea rdi,[rip+partname]
    ext rm_file
#endif
.Lremove_state:
    mov rdi,[rip+lockfp]
    ext fclose
    lea rdi,[rip+mapname]
    ext rm_file
    mov rdi,[rip+job_path]
    test rdi,rdi
    jz .Ldone
    ext rm_file
    test eax,eax
    jne .Lerror
.Ldone:
    lea rdi,[rip+done_msg]
    ext puts
    xor eax,eax
    jmp .Lexit
.Lusage:
    lea rdi,[rip+usage]
    jmp .Lfail
.Lchanged:
    lea rdi,[rip+changed_msg]
    jmp .Lfail
.Lstopped:
    lea rdi,[rip+stopped_msg]
    jmp .Lfail
.Lerror:
    lea rdi,[rip+error_msg]
.Lfail:
    ext puts
    mov eax,1
.Lexit:
    add rsp,32
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    callback_ret
#if !defined(_WIN32) && !defined(__APPLE__)
.section .note.GNU-stack,"",@progbits
#endif

// SPDX-License-Identifier: MPL-2.0
// A browser-owned ticket binds one destination to the original URL and
// BOTH open files. Never scan the Downloads directory for work to resume.
// The browser reads only the NUL-terminated destination (first 4096 bytes).
.equ JOB_SIZE,12320
.bss
.balign 16
job_path: .zero 8
job_action: .zero 8
ticket: .zero JOB_SIZE
expected_ticket: .zero JOB_SIZE
.data
job_env: .asciz "SCORCH_JOB"
recover_arg: .asciz "--recover"
cancel_arg: .asciz "--cancel"
ready_msg: .asciz "REGISTERED"
.text

// FILE*, destination -> file system identifier and file index.
file_id:
    enter_fn 160
    mov rbx,rsi
    ext file_no
    mov edi,eax
#ifdef _WIN32
    ext _get_osfhandle
    mov rdi,rax
    mov rsi,rsp
    ext GetFileInformationByHandle
    test eax,eax
    jz .Lid_error
    mov eax,[rsp+28]
    mov [rbx],rax
    mov rax,[rsp+44]
#else
    mov rsi,rsp
#ifdef __APPLE__
    ext fstat$INODE64
#else
    ext fstat
#endif
    test eax,eax
    jne .Lid_error
#ifdef __APPLE__
    mov eax,[rsp]
#else
    mov rax,[rsp]
#endif
    mov [rbx],rax
    mov rax,[rsp+8]
#endif
    mov [rbx+8],rax
    xor eax,eax
    jmp .Lid_end
.Lid_error:
    mov eax,1
.Lid_end:
    exit_fn 160

// Called under the journal lock, before DNS or any network activity.
// New job tickets require exclusive creation. Recovery and cancel require
// an exact match, even if another download has since reused the same name.
bind_job:
    enter_fn
    cmp QWORD PTR [rip+job_path],0
    jne .Lmanaged
    mov rax,[rip+job_action]
    jmp .Lbound
.Lmanaged:
    lea rdi,[rip+ticket]
    mov rsi,[rip+target]
    ext strcpy
    lea rdi,[rip+ticket+4096]
    lea rsi,[rip+identity]
    mov edx,8192
    ext memcpy
    mov rdi,[rip+lockfp]
    lea rsi,[rip+ticket+12288]
    call file_id
    test eax,eax
    jnz .Lbind_error
    lea rdi,[rip+partname]
    xor esi,esi
    call open_sidecar
    test rax,rax
    jz .Lbind_error
    mov rbx,rax
    mov rdi,rax
    lea rsi,[rip+ticket+12304]
    call file_id
    mov r12d,eax
    mov rdi,rbx
    ext fclose
    test r12d,r12d
    jnz .Lbind_error
    mov rdi,[rip+job_path]
    xor esi,esi
    cmp QWORD PTR [rip+job_action],0
    sete sil
    call open_sidecar
    test rax,rax
    jz .Lbind_error
    mov rbx,rax
    mov rcx,rax
    mov esi,JOB_SIZE
    mov edx,1
    cmp QWORD PTR [rip+job_action],0
    jne .Lread_ticket
    lea rdi,[rip+ticket]
    ext fwrite
    cmp eax,1
    jne .Lbad_ticket
    mov rdi,rbx
    call durable
    test eax,eax
    jne .Lbad_ticket
    jmp .Lgood_ticket
.Lread_ticket:
    lea rdi,[rip+expected_ticket]
    ext fread
    cmp eax,1
    jne .Lbad_ticket
    lea rdi,[rip+ticket]
    lea rsi,[rip+expected_ticket]
    mov edx,JOB_SIZE
    ext memcmp
    test eax,eax
    jnz .Lbad_ticket
.Lgood_ticket:
    mov rdi,rbx
    ext fclose
    lea rdi,[rip+ready_msg]
    ext puts
    xor edi,edi
    ext fflush
    xor eax,eax
    jmp .Lbound
.Lbad_ticket:
    mov rdi,rbx
    ext fclose
.Lbind_error:
    mov eax,1
.Lbound:
    exit_fn

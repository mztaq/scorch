// SPDX-License-Identifier: MPL-2.0
// Internal calls use the six SysV integer registers. Convert at the DLL boundary.
// All stack frames are aligned before calls, including the 32 byte Win64 home area.
.macro ext name
#ifdef _WIN32
    sub rsp,48
    mov [rsp+32],r8
    mov [rsp+40],r9
    mov r9,rcx
    mov r8,rdx
    mov rdx,rsi
    mov rcx,rdi
    call \name
    add rsp,48
#elif defined(__APPLE__)
    call _\name
#else
    call \name@PLT
#endif
.endm

.macro enter_fn locals=0
    push rbx
    push r12
    push r13
    push r14
    push r15
    sub rsp,\locals
.endm
.macro exit_fn locals=0
    add rsp,\locals
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    ret
.endm
.macro callback
#ifdef _WIN32
    push rdi
    push rsi
    mov rdi,rcx
    mov rsi,rdx
    mov rdx,r8
    mov rcx,r9
#endif
.endm
.macro callback_ret
#ifdef _WIN32
    pop rsi
    pop rdi
#endif
    ret
.endm

#ifdef _WIN32
#define snprintf __mingw_snprintf
#define printf __mingw_printf
#define seek64 _fseeki64
#define file_no _fileno
#define sync_fd _commit
#define rm_file _unlink
#define access_file _access
#else
#define seek64 fseeko
#define file_no fileno
#define sync_fd fsync
#define rm_file unlink
#define access_file access
#endif

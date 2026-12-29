// SPDX-License-Identifier: MPL-2.0
// rdi = path, esi = create exclusively (1) or reopen (0).
// Inspect the opened object before writing any data. Refuse links, pipes
// and devices, including for per-worker reopens of a saved transfer.
open_sidecar:
    enter_fn 160
#ifdef _WIN32
    mov r8d,3                       // OPEN_EXISTING
    test esi,esi
    jz 1f
    mov r8d,1                       // CREATE_NEW
1:
    mov rcx,rdi
    mov edx,0xc0000000              // GENERIC_READ | GENERIC_WRITE
    mov [rsp+32],r8
    mov QWORD PTR [rsp+40],0x200080 // OPEN_REPARSE_POINT | NORMAL
    mov QWORD PTR [rsp+48],0
    mov r8d,3                       // share reads and writes between workers
    xor r9d,r9d
    call CreateFileA
    cmp rax,-1
    je .Lopen_failed
    mov rbx,rax
    mov rdi,rbx
    mov rsi,rsp
    ext GetFileInformationByHandle
    test eax,eax
    jz .Lbad_handle
    test DWORD PTR [rsp],0x410      // directory or reparse point
    jnz .Lbad_handle
    cmp DWORD PTR [rsp+40],1        // nNumberOfLinks
    jne .Lbad_handle
    mov rdi,rbx
    mov esi,0x8002                  // _O_BINARY | _O_RDWR
    ext _open_osfhandle
    test eax,eax
    js .Lbad_handle
    mov ebx,eax
    mov edi,eax
    lea rsi,[rip+updatefile]
    ext _fdopen
    test rax,rax
    jnz .Lopened
    mov edi,ebx
    ext _close
    jmp .Lopen_failed
.Lbad_handle:
    mov rdi,rbx
    ext CloseHandle
#else
    // O_RDWR | O_NONBLOCK | O_NOFOLLOW, plus O_CREAT | O_EXCL for new files.
#ifdef __APPLE__
    imul esi,0xa00
    or esi,0x106
#else
    imul esi,0xc0
    or esi,0x20802
#endif
    mov edx,384
    xor eax,eax
    ext open
    test eax,eax
    js .Lopen_failed
    mov ebx,eax
    mov edi,eax
    mov rsi,rsp
#ifdef __APPLE__
    ext fstat$INODE64
    test eax,eax
    jnz .Lbad_fd
    cmp WORD PTR [rsp+6],1
    jne .Lbad_fd
    movzx eax,WORD PTR [rsp+4]
#else
    ext fstat
    test eax,eax
    jnz .Lbad_fd
    cmp QWORD PTR [rsp+16],1
    jne .Lbad_fd
    mov eax,[rsp+24]
#endif
    and eax,0xf000
    cmp eax,0x8000
    jne .Lbad_fd
    mov edi,ebx
    lea rsi,[rip+updatefile]
    ext fdopen
    test rax,rax
    jnz .Lopened
.Lbad_fd:
    mov edi,ebx
    ext close
#endif
.Lopen_failed:
    xor eax,eax
.Lopened:
    exit_fn 160

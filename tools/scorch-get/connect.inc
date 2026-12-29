// SPDX-License-Identifier: MPL-2.0
// Each worker initiates its own nonblocking TCP connect. libcurl resolves the
// address (including a configured proxy) and owns HTTP and TLS after handoff.
// curl_opensocket_callback(client, purpose, struct curl_sockaddr *address)
open_socket:
    callback
    enter_fn 32
    test esi,esi
    jne .Lbad_socket
    mov r12,rdx
    cmp DWORD PTR [r12+4],1
    jne .Lbad_socket
    mov edi,[r12]
    mov esi,1
    mov edx,[r12+8]
    ext socket
#ifdef _WIN32
    cmp rax,-1
    je .Lbad_socket
    mov rbx,rax
    mov DWORD PTR [rsp+16],1
    mov rdi,rbx
    mov esi,0x8004667e // FIONBIO
    lea rdx,[rsp+16]
    ext ioctlsocket
#else
    test eax,eax
    js .Lbad_socket
    mov ebx,eax
    mov edi,ebx
    mov esi,4 // F_SETFL on a fresh socket
#ifdef __APPLE__
    mov edx,4
#else
    mov edx,2048
#endif
    xor eax,eax
    ext fcntl
#endif
    test eax,eax
    jne .Lclose_socket
    mov rdi,rbx
    lea rsi,[r12+16]
    mov edx,[r12+12]
#ifdef _WIN32
    ext connect
    test eax,eax
    jz .Lconnected
    ext WSAGetLastError
    cmp eax,10035
    jne .Lclose_socket
    mov [rsp],rbx
    mov DWORD PTR [rsp+8],0x10 // POLLWRNORM
#elif defined(__APPLE__)
    ext connect
    test eax,eax
    jz .Lconnected
    ext __error
    cmp DWORD PTR [rax],36
    jne .Lclose_socket
    mov [rsp],ebx
    mov DWORD PTR [rsp+4],4
#else
    mov eax,42 // Linux x86-64 connect
    syscall
    test eax,eax
    jz .Lconnected
    cmp eax,-115 // EINPROGRESS
    jne .Lclose_socket
    mov [rsp],ebx
    mov DWORD PTR [rsp+4],4 // POLLOUT
#endif
    mov rdi,rsp
    mov esi,1
    mov edx,7000
#ifdef _WIN32
    ext WSAPoll
#else
    ext poll
#endif
    cmp eax,1
    jne .Lclose_socket
    // Writability also signals failed connects. Always read SO_ERROR.
    mov DWORD PTR [rsp+16],-1
    mov DWORD PTR [rsp+20],4
    mov rdi,rbx
#if defined(_WIN32) || defined(__APPLE__)
    mov esi,65535
    mov edx,0x1007
#else
    mov esi,1
    mov edx,4
#endif
    lea rcx,[rsp+16]
    lea r8,[rsp+20]
    ext getsockopt
    test eax,eax
    jne .Lclose_socket
    cmp DWORD PTR [rsp+16],0
    jne .Lclose_socket
.Lconnected:
    mov rax,rbx
    jmp .Lsocket_return
.Lclose_socket:
    mov rdi,rbx
#ifdef _WIN32
    ext closesocket
#else
    ext close
#endif
.Lbad_socket:
    mov rax,-1
.Lsocket_return:
    add rsp,32
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    callback_ret

socket_ready:
    mov eax,2 // CURL_SOCKOPT_ALREADY_CONNECTED
    ret

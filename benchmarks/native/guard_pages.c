/* SPDX-License-Identifier: MPL-2.0 */
#define _GNU_SOURCE
#define _DARWIN_C_SOURCE
#include "kernels.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <sys/mman.h>
#include <unistd.h>
#endif

static size_t reference(const unsigned char *data, size_t size, unsigned char needle) {
    size_t count = 0;
    for (size_t i = 0; i < size; ++i) count += data[i] == needle;
    return count;
}

#ifdef SCORCH_X86_64_ASM
/* CPUID and OS vector state checks work with both GCC and LLVM, without
 * depending on platform-specific compiler-runtime CPU detection symbols. */
static void cpuid(unsigned leaf, unsigned out[4]) {
    __asm__ volatile("cpuid"
                     : "=a"(out[0]), "=b"(out[1]), "=c"(out[2]), "=d"(out[3])
                     : "a"(leaf), "c"(0));
}

static unsigned xcr0_low(void) {
    unsigned low, high;
    __asm__ volatile("xgetbv" : "=a"(low), "=d"(high) : "c"(0));
    (void)high;
    return low;
}
#endif

int main(void) {
#ifdef SCORCH_X86_64_ASM
    unsigned cpu[4];
    cpuid(0, cpu);
    const unsigned max_leaf = cpu[0];
    cpuid(1, cpu);
    const int popcnt = (cpu[2] & (1u << 23)) != 0;
    const unsigned avx_os = (1u << 26) | (1u << 27) | (1u << 28);
    const unsigned xcr0 = (cpu[2] & avx_os) == avx_os ? xcr0_low() : 0;
    unsigned extended = 0;
    if (max_leaf >= 7) {
        cpuid(7, cpu);
        extended = cpu[1];
    }
    const int avx2 = (xcr0 & 6) == 6 && (extended & (1u << 5)) != 0;
    const unsigned avx512_bits = (1u << 16) | (1u << 30);
    const int avx512 = (xcr0 & 0xe6) == 0xe6 &&
                       (extended & avx512_bits) == avx512_bits && popcnt;
    const int avx2_popcnt = avx2 && popcnt;
#endif
#ifdef _WIN32
    SYSTEM_INFO info;
    GetSystemInfo(&info);
    const size_t page = info.dwPageSize;
    assert(page >= 1024);
    unsigned char *map = VirtualAlloc(NULL, page * 3, MEM_RESERVE | MEM_COMMIT, PAGE_NOACCESS);
    assert(map != NULL);
    unsigned char *middle = map + page;
    DWORD previous;
    assert(VirtualProtect(middle, page, PAGE_READWRITE, &previous));
#else
    const long page_size = sysconf(_SC_PAGESIZE);
    assert(page_size >= 1024);
    const size_t page = (size_t)page_size;
    unsigned char *map = mmap(NULL, page * 3, PROT_NONE,
                              MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    assert(map != MAP_FAILED);
    unsigned char *middle = map + page;
    assert(mprotect(middle, page, PROT_READ | PROT_WRITE) == 0);
#endif
#ifdef SCORCH_X86_64_ASM
#define PREMULTIPLY scorch_premultiply_avx2
    const int native_pixels = avx2;
#elif defined(SCORCH_AARCH64_ASM)
#define PREMULTIPLY scorch_premultiply_neon
    const int native_pixels = 1;
#endif
#ifdef PREMULTIPLY
    if (native_pixels) {
        /* Each input abuts a different protected page. Reverse them as well. */
        for (size_t len = 32; len <= 511; ++len) {
            unsigned char *a = middle;
            unsigned char *b = middle + page - len;
            memset(a, 0x20, len);
            memset(b, 0x20, len);
            assert(scorch_changed_span(a, b, len) == 0);
            for (size_t i = 0; i < len; ++i) {
                b[i] = 0x80;
                uint64_t one = ((uint64_t)(i + 1) << 32) | i;
                assert(scorch_changed_span(a, b, len) == one);
                assert(scorch_changed_span(b, a, len) == one);
                if (len % 32 == 0) {
                    assert(!scorch_ascii(b, len / 32));
                    assert(scorch_find_byte(b, len / 32, 0x80) == i);
                }
                b[i] = 0x20;
            }
            if (len % 32 == 0) {
                assert(scorch_ascii(b, len / 32));
                assert(scorch_find_byte(b, len / 32, '<') == len);
            }
            b[0] = b[len - 1] = 1;
            assert(scorch_changed_span(a, b, len) == (uint64_t)len << 32);
        }
        puts("HTML, CSS and animation span guard pages passed");
        for (size_t blocks = 0; blocks <= page / 112; ++blocks) {
            for (int edge = 0; edge < 2; ++edge) {
                unsigned char *src = edge ? middle : middle + page - blocks * 48;
                unsigned char *dst = edge ? middle + page - blocks * 64 : middle;
                memset(middle, 0xcc, page);
                for (size_t i = 0; i < blocks * 48; ++i) src[i] = (unsigned char)(i * 37);
                scorch_expand_rgb(src, dst, blocks);
                for (size_t i = 0; i < blocks * 64; ++i) {
                    size_t n = (i / 4) * 3 + i % 4;
                    assert(dst[i] == (i % 4 == 3 ? 255 : (unsigned char)(n * 37)));
                }
            }
        }
        puts("RGB24 expansion guard pages passed");
        const struct {
            void (*expand)(const unsigned char *, unsigned char *, size_t);
            size_t stride;
        } layouts[] = {
            {scorch_expand_l8, 1}, {scorch_expand_la8, 2},
            {scorch_expand_l16, 2}, {scorch_expand_la16, 4},
            {scorch_expand_rgb16, 6}, {scorch_expand_rgba16, 8}
        };
        for (size_t k = 0; k < sizeof(layouts) / sizeof(layouts[0]); ++k) {
            size_t step = 16 * layouts[k].stride;
            for (size_t blocks = 0; blocks <= page / (step + 64); ++blocks) {
                for (int edge = 0; edge < 2; ++edge) {
                    unsigned char *src = edge ? middle : middle + page - blocks * step;
                    unsigned char *dst = edge ? middle + page - blocks * 64 : middle;
                    memset(middle, 0xcc, page);
                    memset(src, 255, blocks * step);
                    layouts[k].expand(src, dst, blocks);
                    for (size_t i = 0; i < blocks * 64; ++i) assert(dst[i] == 255);
                }
            }
        }
        puts("Grayscale and 16-bit expansion guard pages passed");
        for (size_t blocks = 0; blocks <= page / 32; ++blocks) {
            size_t bytes = blocks * 32;
            unsigned char *edges[] = {middle, middle + page - bytes};
            for (int e = 0; e < 2; ++e) {
                memset(middle, 255, page);
                unsigned char *p = edges[e];
                for (size_t i = 0; i < bytes; i += 4) {
                    p[i] = 0;
                    p[i + 3] = i % 8 ? 127 : 255;
                }
                scorch_swap_premultiply(p, blocks);
                for (size_t i = 0; i < bytes; i += 4) {
                    assert(p[i] == (i % 8 ? 127 : 255));
                    assert(p[i + 1] == p[i] && p[i + 2] == 0 && p[i + 3] == p[i]);
                }
                scorch_force_opaque(p, blocks, 1);
                scorch_force_opaque(p, blocks, 0);
                for (size_t i = 0; i < bytes; i += 4) {
                    assert(p[i] == 0 && p[i + 2] == (i % 8 ? 127 : 255) && p[i + 3] == 255);
                }
                memset(middle, 255, page);
                assert(PREMULTIPLY(edges[e], blocks) == 1);
                if (!blocks) continue;
                edges[e][bytes - 1] = 128;
                assert(PREMULTIPLY(edges[e], blocks) == 0);
                for (size_t i = 0; i < page; ++i) {
                    unsigned char *last = edges[e] + bytes - 4;
                    int changed = middle + i >= last && middle + i < last + 4;
                    assert(middle[i] == (changed ? 128 : 255));
                }
            }
        }
        /* Exercise both ends of the writable page as source and destination.
         * Keep the two disjoint even at the largest block count. */
        for (size_t blocks = 0; blocks <= page / 96; ++blocks) {
            for (int e = 0; e < 2; ++e) {
                unsigned char *src = e ? middle : middle + page - blocks * 32;
                unsigned char *dst = e ? middle + page - blocks * 64 : middle;
                memset(middle, 0xcc, page);
                for (size_t i = 0; i < blocks * 32; ++i) src[i] = (unsigned char)i;
                scorch_swap_rb(src, blocks);
                scorch_duplicate_rgba(src, dst, blocks);
                for (size_t i = 0; i < blocks * 64; ++i) {
                    size_t channel = i % 4;
                    size_t swapped = channel % 2 ? channel : 2 - channel;
                    assert(dst[i] == (unsigned char)((i / 8) * 4 + swapped));
                }
            }
        }
        puts("RGBA8 premultiply, swap and nearest doubling guard pages passed");
    }
#endif
    for (size_t i = 0; i < page; ++i) middle[i] = (unsigned char)(i % 251);
#ifdef _WIN32
    assert(VirtualProtect(middle, page, PAGE_READONLY, &previous));
#else
    assert(mprotect(middle, page, PROT_READ) == 0);
#endif
    for (size_t size = 0; size <= 257; ++size) {
        const unsigned char *edges[] = {middle, middle + page - size};
        for (size_t edge = 0; edge < 2; ++edge) {
            size_t units = size;
            for (size_t i = 0; i < size; ++i) {
                unsigned char b = edges[edge][i];
                if (b >= 0x80 && b < 0xc0) --units;
                if (b >= 0xf0) ++units;
            }
#ifdef SCORCH_AARCH64_ASM
            assert(scorch_utf16_neon(edges[edge], size) == units);
#endif
#ifdef SCORCH_X86_64_ASM
            if (avx2_popcnt) assert(scorch_utf16_avx2(edges[edge], size) == units);
            if (avx512) assert(scorch_utf16_avx512(edges[edge], size) == units);
#endif
            for (unsigned needle = 0; needle < 256; ++needle) {
                const unsigned char *data = edges[edge];
                const size_t expected = reference(data, size, (unsigned char)needle);
                assert(scorch_count_c(data, size, (unsigned char)needle) == expected);
#ifdef SCORCH_AARCH64_ASM
                assert(scorch_count_neon(data, size, (unsigned char)needle) == expected);
#endif
#ifdef SCORCH_X86_64_ASM
                assert(scorch_count_sse2(data, size, (unsigned char)needle) == expected);
                if (avx2) assert(scorch_count_avx2(data, size, (unsigned char)needle) == expected);
                if (avx512) assert(scorch_count_avx512(data, size, (unsigned char)needle) == expected);
#endif
            }
        }
    }
    for (size_t size = 0; size <= 257; ++size) {
        const unsigned char *data = middle + page - size;
        size_t bins[256] = {0};
        unsigned char copy[257];
        for (size_t i = 0; i < size; ++i) copy[i] = data[i];
        scorch_histogram(data, size, bins);
        for (unsigned n = 0; n < 256; ++n)
            assert(bins[n] == reference(data, size, (unsigned char)n));
        assert(scorch_common_prefix(data, copy, size) == size);
        assert(scorch_common_prefix(copy, data, size) == size);
#ifdef SCORCH_AARCH64_ASM
        assert(scorch_prefix_neon(data, copy, size) == size);
        assert(scorch_prefix_neon(copy, data, size) == size);
#endif
#ifdef SCORCH_X86_64_ASM
        if (avx2) {
            assert(scorch_prefix_avx2(data, copy, size) == size);
            assert(scorch_prefix_avx2(copy, data, size) == size);
        }
        if (avx512) {
            assert(scorch_prefix_avx512(data, copy, size) == size);
            assert(scorch_prefix_avx512(copy, data, size) == size);
        }
#endif
        if (size != 0) {
            copy[size - 1] ^= 1;
            assert(scorch_common_prefix(data, copy, size) == size - 1);
#ifdef SCORCH_AARCH64_ASM
            assert(scorch_prefix_neon(data, copy, size) == size - 1);
#endif
#ifdef SCORCH_X86_64_ASM
            if (avx2) assert(scorch_prefix_avx2(data, copy, size) == size - 1);
            if (avx512) assert(scorch_prefix_avx512(data, copy, size) == size - 1);
#endif
        }
    }
    puts("258 additional histogram and prefix boundary lengths passed");
#ifdef SCORCH_X86_64_ASM
    if (avx2_popcnt) {
        /* Guard both the ASCII prefix and the transition to a non-ASCII
         * vector near the end of the mapping. No writable input at call time. */
#ifdef _WIN32
        assert(VirtualProtect(middle, page, PAGE_READWRITE, &previous));
#else
        assert(mprotect(middle, page, PROT_READ | PROT_WRITE) == 0);
#endif
        memset(middle, 'a', page);
#ifdef _WIN32
        assert(VirtualProtect(middle, page, PAGE_READONLY, &previous));
#else
        assert(mprotect(middle, page, PROT_READ) == 0);
#endif
        for (size_t size = 0; size <= 257; ++size) {
            assert(scorch_utf16_avx2(middle, size) == size);
            assert(scorch_utf16_avx2(middle + page - size, size) == size);
        }
#ifdef _WIN32
        assert(VirtualProtect(middle, page, PAGE_READWRITE, &previous));
#else
        assert(mprotect(middle, page, PROT_READ | PROT_WRITE) == 0);
#endif
        const unsigned char emoji[] = {0xf0, 0x9f, 0x98, 0x80};
        memcpy(middle + page - sizeof emoji, emoji, sizeof emoji);
#ifdef _WIN32
        assert(VirtualProtect(middle, page, PAGE_READONLY, &previous));
#else
        assert(mprotect(middle, page, PROT_READ) == 0);
#endif
        for (size_t size = sizeof emoji; size <= 257; ++size) {
            assert(scorch_utf16_avx2(middle + page - size, size) == size - 2);
        }
        puts("AVX2 ASCII-prefix and Unicode transition guard pages passed");
    }
#endif
#ifdef _WIN32
    assert(VirtualFree(map, 0, MEM_RELEASE));
#else
    assert(munmap(map, page * 3) == 0);
#endif
#ifdef SCORCH_AARCH64_ASM
    puts("132096 guard-page cases passed for both C and NEON");
#endif
#ifdef SCORCH_X86_64_ASM
    puts("132096 guard-page cases passed for both C and SSE2");
    puts(avx2 ? "AVX2: 132096 count guard-page cases and prefix boundary checks passed" : "AVX2 unavailable: guard-page tests skipped for AVX2 only");
    puts(avx512 ? "AVX-512: 132096 count guard-page cases and prefix boundary checks passed" : "AVX-512 unavailable: AVX-512 guard-page checks skipped");
#endif
    return 0;
}

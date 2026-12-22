/* SPDX-License-Identifier: MPL-2.0 */
#define _GNU_SOURCE
#include "kernels.h"
#include <assert.h>
#include <stdio.h>
#include <sys/mman.h>
#include <unistd.h>

static size_t reference(const unsigned char *data, size_t size, unsigned char needle) {
    size_t count = 0;
    for (size_t i = 0; i < size; ++i) count += data[i] == needle;
    return count;
}

int main(void) {
    const int avx2 = __builtin_cpu_supports("avx2") != 0;
    const int avx512 = __builtin_cpu_supports("avx512f") &&
                       __builtin_cpu_supports("avx512bw") &&
                       __builtin_cpu_supports("popcnt");
    const int avx2_popcnt = avx2 && __builtin_cpu_supports("popcnt");
    const long page_size = sysconf(_SC_PAGESIZE);
    assert(page_size >= 1024);
    const size_t page = (size_t)page_size;
    unsigned char *map = mmap(NULL, page * 3, PROT_NONE,
                              MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    assert(map != MAP_FAILED);
    unsigned char *middle = map + page;
    assert(mprotect(middle, page, PROT_READ | PROT_WRITE) == 0);
    for (size_t i = 0; i < page; ++i) middle[i] = (unsigned char)(i % 251);
    assert(mprotect(middle, page, PROT_READ) == 0);
    for (size_t size = 0; size <= 257; ++size) {
        const unsigned char *edges[] = {middle, middle + page - size};
        for (size_t edge = 0; edge < 2; ++edge) {
            size_t units = size;
            for (size_t i = 0; i < size; ++i) {
                unsigned char b = edges[edge][i];
                if (b >= 0x80 && b < 0xc0) --units;
                if (b >= 0xf0) ++units;
            }
            if (avx2_popcnt) assert(scorch_utf16_avx2(edges[edge], size) == units);
            if (avx512) assert(scorch_utf16_avx512(edges[edge], size) == units);
            for (unsigned needle = 0; needle < 256; ++needle) {
                const unsigned char *data = edges[edge];
                const size_t expected = reference(data, size, (unsigned char)needle);
                assert(scorch_count_c(data, size, (unsigned char)needle) == expected);
                assert(scorch_count_sse2(data, size, (unsigned char)needle) == expected);
                if (avx2) assert(scorch_count_avx2(data, size, (unsigned char)needle) == expected);
                if (avx512) assert(scorch_count_avx512(data, size, (unsigned char)needle) == expected);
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
        if (avx2) {
            assert(scorch_prefix_avx2(data, copy, size) == size);
            assert(scorch_prefix_avx2(copy, data, size) == size);
        }
        if (avx512) {
            assert(scorch_prefix_avx512(data, copy, size) == size);
            assert(scorch_prefix_avx512(copy, data, size) == size);
        }
        if (size != 0) {
            copy[size - 1] ^= 1;
            assert(scorch_common_prefix(data, copy, size) == size - 1);
            if (avx2) assert(scorch_prefix_avx2(data, copy, size) == size - 1);
            if (avx512) assert(scorch_prefix_avx512(data, copy, size) == size - 1);
        }
    }
    puts("258 additional histogram and prefix boundary lengths passed");
    assert(munmap(map, page * 3) == 0);
    puts("132096 guard-page cases passed for both C and SSE2");
    puts(avx2 ? "AVX2: 132096 count guard-page cases and prefix boundary checks passed" : "AVX2 unavailable: guard-page tests skipped for AVX2 only");
    puts(avx512 ? "AVX-512: 132096 count guard-page cases and prefix boundary checks passed" : "AVX-512 unavailable: AVX-512 guard-page checks skipped");
    return 0;
}

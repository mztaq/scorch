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
            for (unsigned needle = 0; needle < 256; ++needle) {
                const unsigned char *data = edges[edge];
                const size_t expected = reference(data, size, (unsigned char)needle);
                assert(scorch_count_c(data, size, (unsigned char)needle) == expected);
                assert(scorch_count_sse2(data, size, (unsigned char)needle) == expected);
            }
        }
    }
    assert(munmap(map, page * 3) == 0);
    puts("132096 guard-page cases passed for both C and SSE2");
    return 0;
}

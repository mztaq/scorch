/* SPDX-License-Identifier: MPL-2.0 */
#include "kernels.h"

/* Portable reference for compiler auto-vectorization. */
size_t scorch_count_c(const unsigned char *data, size_t size, unsigned char needle) {
    size_t count = 0;
    for (size_t i = 0; i < size; ++i) {
        count += (size_t)(data[i] == needle);
    }
    return count;
}

/* The caller supplies exactly 256 writable, initially zero bins. */
void scorch_histogram(const unsigned char *data, size_t size, size_t *bins) {
    for (size_t i = 0; i < size; ++i) {
        ++bins[data[i]];
    }
}

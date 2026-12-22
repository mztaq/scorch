// SPDX-License-Identifier: MPL-2.0
#include "kernels.h"

/* Handwritten bounded comparison. No allocation or C++ runtime dependency. */
extern "C" size_t scorch_common_prefix(const unsigned char *a, const unsigned char *b, size_t size) {
    size_t i = 0;
    while (i < size && a[i] == b[i]) {
        ++i;
    }
    return i;
}

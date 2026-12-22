// SPDX-License-Identifier: MPL-2.0
#include "kernels.h"
#include <algorithm>

/* Standard-library alternative; the compiler selects its own instructions. */
extern "C" size_t scorch_count_cpp(const unsigned char *data, size_t size, unsigned char needle) {
    if (size == 0) return 0;
    return static_cast<size_t>(std::count(data, data + size, needle));
}

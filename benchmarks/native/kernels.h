/* SPDX-License-Identifier: MPL-2.0 */
#ifndef SCORCH_KERNELS_H
#define SCORCH_KERNELS_H
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
size_t scorch_count_c(const unsigned char *data, size_t size, unsigned char needle);
size_t scorch_count_cpp(const unsigned char *data, size_t size, unsigned char needle);
#ifdef SCORCH_X86_64_ASM
size_t scorch_count_sse2(const unsigned char *data, size_t size, unsigned char needle);
#endif
#ifdef __cplusplus
}
#endif
#endif

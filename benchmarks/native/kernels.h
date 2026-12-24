/* SPDX-License-Identifier: MPL-2.0 */
#ifndef SCORCH_KERNELS_H
#define SCORCH_KERNELS_H
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
size_t scorch_count_c(const unsigned char *data, size_t size, unsigned char needle);
size_t scorch_count_cpp(const unsigned char *data, size_t size, unsigned char needle);
void scorch_histogram(const unsigned char *data, size_t size, size_t *bins);
size_t scorch_common_prefix(const unsigned char *a, const unsigned char *b, size_t size);
size_t scorch_find_byte(const unsigned char *data, size_t blocks, unsigned char needle);
int scorch_ascii(const unsigned char *data, size_t blocks);
uint64_t scorch_changed_span(const unsigned char *a, const unsigned char *b, size_t length);
void scorch_swap_rb(unsigned char *rgba, size_t blocks);
void scorch_swap_premultiply(unsigned char *rgba, size_t blocks);
void scorch_force_opaque(unsigned char *rgba, size_t blocks, size_t swap);
void scorch_expand_l8(const unsigned char *src, unsigned char *dst, size_t blocks);
void scorch_expand_la8(const unsigned char *src, unsigned char *dst, size_t blocks);
void scorch_expand_l16(const unsigned char *src, unsigned char *dst, size_t blocks);
void scorch_expand_la16(const unsigned char *src, unsigned char *dst, size_t blocks);
void scorch_expand_rgb16(const unsigned char *src, unsigned char *dst, size_t blocks);
void scorch_expand_rgba16(const unsigned char *src, unsigned char *dst, size_t blocks);
void scorch_expand_rgb(const unsigned char *src, unsigned char *dst, size_t blocks);
void scorch_duplicate_rgba(const unsigned char *src, unsigned char *dst, size_t blocks);
#ifdef SCORCH_X86_64_ASM
int scorch_premultiply_avx2(unsigned char *rgba, size_t blocks);
size_t scorch_count_sse2(const unsigned char *data, size_t size, unsigned char needle);
size_t scorch_count_avx2(const unsigned char *data, size_t size, unsigned char needle);
size_t scorch_prefix_avx2(const unsigned char *a, const unsigned char *b, size_t size);
size_t scorch_count_avx512(const unsigned char *data, size_t size, unsigned char needle);
size_t scorch_prefix_avx512(const unsigned char *a, const unsigned char *b, size_t size);
size_t scorch_utf16_avx2(const unsigned char *data, size_t size);
size_t scorch_utf16_avx512(const unsigned char *data, size_t size);
#endif
#ifdef SCORCH_AARCH64_ASM
int scorch_premultiply_neon(unsigned char *rgba, size_t blocks);
size_t scorch_count_neon(const unsigned char *data, size_t size, unsigned char needle);
size_t scorch_prefix_neon(const unsigned char *a, const unsigned char *b, size_t size);
size_t scorch_utf16_neon(const unsigned char *data, size_t size);
#endif
#ifdef __cplusplus
}
#endif
#endif

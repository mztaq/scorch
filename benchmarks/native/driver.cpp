// SPDX-License-Identifier: MPL-2.0
#include "kernels.h"
#include <chrono>
#include <iostream>
#include <iterator>
#include <stdexcept>
#include <string>
#include <vector>

using Kernel = size_t (*)(const unsigned char *, size_t, unsigned char);

int main(int argc, char **argv) {
    try {
        if (argc != 5) throw std::runtime_error("usage: native KIND NEEDLE OFFSET ITERATIONS");
        const std::string kind(argv[1]);
        const auto needle = std::stoul(argv[2]);
        const auto offset = std::stoull(argv[3]);
        const auto iterations = std::stoull(argv[4]);
        if (needle > 255 || iterations == 0 || iterations > 10000)
            throw std::runtime_error("invalid arguments");
        const std::vector<unsigned char> bytes(
            (std::istreambuf_iterator<char>(std::cin)), std::istreambuf_iterator<char>());
        if (offset > bytes.size()) throw std::runtime_error("invalid offset");
        const size_t size = bytes.size() - static_cast<size_t>(offset);
        const unsigned char empty = 0;
        const auto *data = bytes.empty() ? &empty : bytes.data() + offset;
        Kernel kernel = nullptr;
        if (kind == "c") kernel = scorch_count_c;
        else if (kind == "cpp") kernel = scorch_count_cpp;
#ifdef SCORCH_X86_64_ASM
        else if (kind == "asm") kernel = scorch_count_sse2;
#endif
        else throw std::runtime_error("unknown kernel");
        const auto target = static_cast<unsigned char>(needle);
        const auto expected = kernel(data, size, target);
        size_t result = 0;
        const auto start = std::chrono::steady_clock::now();
        // Separate translation units, no LTO; volatile indirect call prevents hoisting.
        Kernel volatile call = kernel;
        for (unsigned long long i = 0; i < iterations; ++i) {
            result = call(data, size, target);
            if (result != expected) throw std::runtime_error("inconsistent result");
        }
        const auto elapsed = std::chrono::duration_cast<std::chrono::nanoseconds>(
            std::chrono::steady_clock::now() - start).count();
        std::cout << "{\"count\":" << result << ",\"elapsed_ns\":" << elapsed << "}\n";
        return 0;
    } catch (const std::exception &error) {
        std::cerr << error.what() << '\n';
        return 1;
    }
}

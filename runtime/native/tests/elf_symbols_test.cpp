#include "../elf_symbols.h"
#include <elf.h>
#include <cassert>
#include <cstring>
#include <fstream>
#include <iterator>

extern "C" __attribute__((noinline, used)) int df_elf_test_sentinel() { return 42; }
int main() {
    std::ifstream stream("/proc/self/exe", std::ios::binary);
    std::vector<unsigned char> image(std::istreambuf_iterator<char>(stream), {});
    ElfSymbols symbols;
    assert(symbols.load_image(image.data(), image.size(), 0));
    assert(symbols.find("df_elf_test_sentinel"));
    assert(symbols.find("df_elf_test_sentin", true) == symbols.find("df_elf_test_sentinel"));
    assert(!symbols.find("df_elf_test_absent"));
    assert(!symbols.find("", true));
    for (size_t length = 0; length < sizeof(Elf64_Ehdr); ++length)
        assert(!symbols.load_image(image.data(), length, 0));
    auto corrupt = image;
    corrupt[EI_CLASS] = ELFCLASS32;
    assert(!symbols.load_image(corrupt.data(), corrupt.size(), 0));
    corrupt = image;
    Elf64_Ehdr header;
    memcpy(&header, corrupt.data(), sizeof(header));
    header.e_shoff = UINT64_MAX - 1;
    memcpy(corrupt.data(), &header, sizeof(header));
    assert(!symbols.load_image(corrupt.data(), corrupt.size(), 0));
    assert(!symbols.find("df_elf_test_sentinel"));
    assert(!symbols.load_image(image.data(), image.size(), UINTPTR_MAX));
}

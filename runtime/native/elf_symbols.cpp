#include "elf_symbols.h"
#include <elf.h>
#include <link.h>
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>
#include <cstring>
#include <limits>
#ifdef DF_WITH_XDL
#include "xdl_lzma.h"
#include <cstdlib>
#endif

namespace {
bool range(size_t offset, size_t length, size_t size) {
    return offset <= size && length <= size - offset;
}
template<class T> bool read(const unsigned char* data, size_t size, size_t offset, T& value) {
    if (!range(offset, sizeof(T), size)) return false;
    memcpy(&value, data + offset, sizeof(T));
    return true;
}
}

bool ElfSymbols::load_image(const unsigned char* data, size_t size, uintptr_t bias) {
    symbols_.clear();
    return load_table(data, size, bias, true);
}

bool ElfSymbols::load_table(const unsigned char* data, size_t size, uintptr_t bias, bool decompress) {
    Elf64_Ehdr header{};
    if (!read(data, size, 0, header) || memcmp(header.e_ident, ELFMAG, SELFMAG) ||
        header.e_ident[EI_CLASS] != ELFCLASS64 || header.e_ident[EI_DATA] != ELFDATA2LSB ||
        header.e_shentsize != sizeof(Elf64_Shdr) ||
        !range(header.e_shoff, size_t(header.e_shnum) * sizeof(Elf64_Shdr), size)) return false;
    for (size_t i = 0; i < header.e_shnum; ++i) {
        Elf64_Shdr section{}, strings{};
        read(data, size, header.e_shoff + i * sizeof(section), section);
#ifdef DF_WITH_XDL
        // Android release ART commonly stores local symbols in compressed
        // .gnu_debugdata. Decode/index it before ART suspension, only one level.
        if (decompress && section.sh_type == SHT_PROGBITS && header.e_shstrndx < header.e_shnum &&
            section.sh_size > 0 && range(section.sh_offset, section.sh_size, size)) {
            Elf64_Shdr names{};
            read(data, size, header.e_shoff + header.e_shstrndx * sizeof(names), names);
            constexpr char debug_name[] = ".gnu_debugdata";
            if (range(names.sh_offset, names.sh_size, size) &&
                range(section.sh_name, sizeof(debug_name), names.sh_size) &&
                !memcmp(data + names.sh_offset + section.sh_name, debug_name, sizeof(debug_name))) {
                std::vector<uint8_t> compressed(data + section.sh_offset, data + section.sh_offset + section.sh_size);
                uint8_t* decoded = nullptr;
                size_t decoded_size = 0;
                if (xdl_lzma_decompress(compressed.data(), compressed.size(), &decoded, &decoded_size) == 0) {
                    if (decoded && decoded_size <= 256 * 1024 * 1024) load_table(decoded, decoded_size, bias, false);
                    free(decoded);
                }
            }
        }
#else
        (void)decompress;
#endif
        if (section.sh_type != SHT_DYNSYM && section.sh_type != SHT_SYMTAB) continue;
        if (section.sh_entsize != sizeof(Elf64_Sym) || section.sh_link >= header.e_shnum ||
            section.sh_size % sizeof(Elf64_Sym) || !range(section.sh_offset, section.sh_size, size)) continue;
        read(data, size, header.e_shoff + section.sh_link * sizeof(strings), strings);
        if (strings.sh_type != SHT_STRTAB || !range(strings.sh_offset, strings.sh_size, size)) continue;
        for (size_t j = 0; j < section.sh_size / sizeof(Elf64_Sym); ++j) {
            Elf64_Sym symbol{};
            read(data, size, section.sh_offset + j * sizeof(symbol), symbol);
            if (symbol.st_shndx == SHN_UNDEF || !symbol.st_value || symbol.st_name >= strings.sh_size ||
                symbol.st_value > std::numeric_limits<uintptr_t>::max() - bias) continue;
            const char* name = reinterpret_cast<const char*>(data + strings.sh_offset + symbol.st_name);
            const void* end = memchr(name, '\0', strings.sh_size - symbol.st_name);
            if (!end || name == end) continue;
            symbols_.emplace_back(std::string(name, static_cast<const char*>(end) - name),
                                  symbol.st_shndx == SHN_ABS ? symbol.st_value : bias + symbol.st_value);
        }
    }
    return !symbols_.empty();
}

bool ElfSymbols::load_art() {
    struct Image { std::string path; uintptr_t bias{}; } image;
    dl_iterate_phdr([](dl_phdr_info* info, size_t, void* opaque) {
        std::string_view path(info->dlpi_name ? info->dlpi_name : "");
        if (!path.ends_with("/libart.so")) return 0;
        auto* result = static_cast<Image*>(opaque);
        result->path = path;
        result->bias = info->dlpi_addr;
        return 1;
    }, &image);
    if (image.path.empty()) return false;
    int fd = open(image.path.c_str(), O_RDONLY | O_CLOEXEC);
    if (fd < 0) return false;
    struct stat statbuf{};
    if (fstat(fd, &statbuf) || statbuf.st_size <= 0 || statbuf.st_size > 256 * 1024 * 1024) {
        close(fd);
        return false;
    }
    size_t size = static_cast<size_t>(statbuf.st_size);
    void* mapped = mmap(nullptr, size, PROT_READ, MAP_PRIVATE, fd, 0);
    close(fd);
    if (mapped == MAP_FAILED) return false;
    bool ok = load_image(static_cast<const unsigned char*>(mapped), size, image.bias);
    munmap(mapped, size);
    return ok;
}

void* ElfSymbols::find(std::string_view name, bool prefix) const {
    if (name.empty()) return nullptr;
    for (const auto& [symbol, address] : symbols_) {
        if (prefix ? std::string_view(symbol).starts_with(name) : symbol == name)
            return reinterpret_cast<void*>(address);
    }
    return nullptr;
}

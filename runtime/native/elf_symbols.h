#pragma once
#include <cstdint>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

// Index both .dynsym and .symtab before ART suspension. Resolution itself does
// no file I/O, JNI, locking or allocation while LSPlant installs internal hooks.
class ElfSymbols {
public:
    bool load_art();
    bool load_image(const unsigned char* data, size_t size, uintptr_t bias);
    void* find(std::string_view name, bool prefix = false) const;
    size_t size() const { return symbols_.size(); }
private:
    bool load_table(const unsigned char* data, size_t size, uintptr_t bias, bool decompress);
    std::vector<std::pair<std::string, uintptr_t>> symbols_;
};

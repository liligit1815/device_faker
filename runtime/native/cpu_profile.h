#pragma once
#include <optional>
#include <string>
#include <string_view>
namespace df::cpu {
struct Profile {
    std::optional<std::string> name, hardware;
    std::optional<unsigned> cores;
};
bool valid(const Profile& profile);
// Only description/count views change; feature/ISA/ABI/part fields stay real.
std::optional<std::string> cpuinfo(const Profile& profile, std::string_view real);
bool matches(std::string_view path, const Profile& profile);
std::optional<std::string> contents(std::string_view path, const Profile& profile, std::string_view real);
}

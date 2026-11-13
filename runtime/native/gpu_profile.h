#pragma once
#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace df::gpu {
enum class Mode { Preserve = 0, Filter = 1, Experimental = 2 };
struct Version {
    int major;
    int minor;
    bool operator==(const Version&) const = default;
};
struct Profile {
    std::optional<std::string> vendor, renderer, version;
    std::optional<std::vector<std::string>> extensions;
    Mode mode = Mode::Preserve;
};
struct View {
    std::optional<std::string> version, shading_language;
    std::optional<Version> numeric_version;
    std::optional<std::vector<std::string>> extensions;
    std::string extensions_joined;
};
std::optional<Version> parse_version(std::string_view value);
bool valid_profile(const Profile& profile);
View build_view(const Profile& profile, std::string_view real_version, std::string_view real_extensions);
}

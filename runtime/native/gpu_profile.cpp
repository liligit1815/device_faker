#include "gpu_profile.h"
#include <algorithm>
#include <set>

namespace df::gpu {
std::optional<Version> parse_version(std::string_view value) {
    for (auto prefix : {"OpenGL ES ", "OpenGL ES-CM ", "OpenGL ES-CL "}) {
        if (!value.starts_with(prefix)) continue;
        value.remove_prefix(std::char_traits<char>::length(prefix));
        if (value.size() < 3 || value[0] < '1' || value[0] > '3' || value[1] != '.' ||
            value[2] < '0' || value[2] > '2' || (value.size() > 3 && value[3] != ' ' && value[3] != '.')) return {};
        Version version{value[0] - '0', value[2] - '0'};
        if ((version.major == 1 && version.minor > 1) || (version.major == 2 && version.minor != 0)) return {};
        if (value.size() > 3 && value[3] == '.') {
            size_t end = 4;
            while (end < value.size() && value[end] >= '0' && value[end] <= '9') ++end;
            if (end == 4 || (end < value.size() && value[end] != ' ')) return {};
        }
        return version;
    }
    return {};
}

bool valid_profile(const Profile& p) {
    if (p.mode != Mode::Preserve && p.mode != Mode::Filter && p.mode != Mode::Experimental) return false;
    for (const auto* value : {&p.vendor, &p.renderer, &p.version})
        if (value->has_value() && ((*value)->size() > 4096 || (*value)->find('\0') != std::string::npos)) return false;
    if ((p.version || p.extensions) && p.mode == Mode::Preserve) return false;
    if (p.version && !parse_version(*p.version)) return false;
    if (p.extensions) {
        if (p.extensions->size() > 512) return false;
        std::set<std::string> names;
        for (const auto& name : *p.extensions) {
            if (name.size() > 256 || !name.starts_with("GL_") || name.size() <= 3 ||
                !std::all_of(name.begin(), name.end(), [](unsigned char c) {
                    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '_';
                }) || !names.insert(name).second) return false;
        }
    }
    return true;
}

View build_view(const Profile& p, std::string_view real_version, std::string_view real_extensions) {
    View view;
    if (p.mode == Mode::Preserve) return view;
    const auto real = parse_version(real_version);
    if (!real) return view;
    const auto desired = p.version ? parse_version(*p.version) : std::nullopt;
    if (real && desired && (p.mode == Mode::Experimental ||
        (desired->major == real->major && desired->minor <= real->minor))) {
        view.version = p.version;
        view.numeric_version = desired;
        if (desired->major >= 2) {
            view.shading_language = desired->major == 2 ? "OpenGL ES GLSL ES 1.00" :
                "OpenGL ES GLSL ES 3." + std::to_string(desired->minor) + "0";
        }
    }
    if (p.extensions) {
        std::set<std::string_view> supported;
        while (!real_extensions.empty()) {
            auto split = real_extensions.find(' ');
            auto item = real_extensions.substr(0, split);
            if (!item.empty()) supported.insert(item);
            if (split == std::string_view::npos) break;
            real_extensions.remove_prefix(split + 1);
        }
        view.extensions.emplace();
        for (const auto& name : *p.extensions) {
            if (p.mode == Mode::Filter && !supported.contains(name)) continue;
            if (!view.extensions_joined.empty()) view.extensions_joined += ' ';
            view.extensions_joined += name;
            view.extensions->push_back(name);
        }
    }
    return view;
}
}

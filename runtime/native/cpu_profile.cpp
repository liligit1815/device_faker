#include "cpu_profile.h"
#include <charconv>
#include <vector>

namespace df::cpu {
namespace {
constexpr size_t kMaxBytes = 1024 * 1024;
std::string_view trim(std::string_view value) {
    const auto first = value.find_first_not_of(" \t\r");
    if (first == std::string_view::npos) return {};
    return value.substr(first, value.find_last_not_of(" \t\r") - first + 1);
}
std::string_view key(const std::string& line) {
    const auto colon = line.find(':');
    return colon == std::string::npos ? std::string_view{} : trim(std::string_view(line).substr(0, colon));
}
void replace(std::string& line, std::string_view value) {
    line.resize(line.find(':') + 1);
    line += ' ';
    line += value;
}
struct Record { std::vector<std::string> lines; bool processor = false; };
}
bool valid(const Profile& p) {
    for (const auto* value : {&p.name, &p.hardware}) {
        if (*value && ((*value)->size() > 256 || (*value)->find_first_of("\r\n\t") != std::string::npos)) return false;
        if (*value) for (unsigned char c : **value) if (c < 32 || c == 127) return false;
    }
    return !p.cores || (*p.cores >= 1 && *p.cores <= 256);
}
std::optional<std::string> cpuinfo(const Profile& p, std::string_view real) {
    if (!valid(p) || real.empty() || real.size() > kMaxBytes) return {};
    if (!p.name && !p.hardware && !p.cores) return std::string(real);
    std::vector<Record> records;
    Record current;
    bool has_hardware = false;
    while (!real.empty()) {
        const auto end = real.find('\n');
        std::string line(real.substr(0, end));
        real = end == std::string_view::npos ? std::string_view{} : real.substr(end + 1);
        if (trim(line).empty()) {
            if (!current.lines.empty()) { records.push_back(std::move(current)); current = {}; }
            continue;
        }
        if (key(line) == "processor") {
            if (current.processor) return {}; // unfamiliar record layout, no partial rewrite
            const auto value = trim(std::string_view(line).substr(line.find(':') + 1));
            if (value.empty()) return {};
            unsigned id = 0;
            const auto result = std::from_chars(value.data(), value.data() + value.size(), id);
            if (result.ec != std::errc{} || result.ptr != value.data() + value.size()) return {};
            current.processor = true;
        }
        if (key(line) == "Hardware") has_hardware = true;
        current.lines.push_back(std::move(line));
    }
    if (!current.lines.empty()) records.push_back(std::move(current));
    std::vector<const Record*> processors;
    for (const auto& record : records) if (record.processor) processors.push_back(&record);
    if (p.cores && processors.empty()) return {};
    std::string output;
    auto emit = [&](const Record& record, std::optional<unsigned> id) -> bool {
        bool has_name = false;
        for (auto line : record.lines) {
            const auto field = key(line);
            if (id && field == "processor") replace(line, std::to_string(*id));
            else if (field == "model name" || field == "Processor") {
                has_name = true;
                if (p.name) replace(line, *p.name);
            } else if (field == "Hardware" && p.hardware) replace(line, *p.hardware);
            if (line.size() + 2 > kMaxBytes - output.size()) return false;
            output += line;
            output += '\n';
        }
        if (record.processor && p.name && !has_name) {
            if (p.name->size() + 15 > kMaxBytes - output.size()) return false;
            output += "model name\t: " + *p.name + "\n";
        }
        output += '\n';
        return true;
    };
    bool expanded = false;
    for (const auto& record : records) {
        if (p.cores && record.processor) {
            if (!expanded) for (unsigned id = 0; id < *p.cores; ++id) if (!emit(*processors[id % processors.size()], id)) return {};
            expanded = true;
        } else if (!emit(record, {})) return {};
    }
    if (p.hardware && !has_hardware) output += "Hardware\t: " + *p.hardware + "\n";
    if (output.size() > kMaxBytes) return {};
    return output;
}
bool matches(std::string_view path, const Profile& p) {
    if (path == "/proc/cpuinfo") return p.name || p.hardware || p.cores;
    return p.cores && (path == "/sys/devices/system/cpu/online" || path == "/sys/devices/system/cpu/present" ||
        path == "/sys/devices/system/cpu/possible" || path == "/sys/devices/system/cpu/offline");
}
std::optional<std::string> contents(std::string_view path, const Profile& p, std::string_view real) {
    if (!valid(p) || !matches(path, p)) return {};
    if (path == "/proc/cpuinfo") return cpuinfo(p, real);
    if (path == "/sys/devices/system/cpu/offline") return "\n";
    return *p.cores == 1 ? "0\n" : "0-" + std::to_string(*p.cores - 1) + "\n";
}
}

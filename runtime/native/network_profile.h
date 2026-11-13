#pragma once
#include <array>
#include <ifaddrs.h>
#include <net/if.h>
#include <optional>
#include <string_view>
#include <netinet/in.h>
namespace df::network {
struct Profile {
    std::optional<std::array<unsigned char, 6>> mac;
    std::optional<std::array<unsigned char, 4>> ipv4;
};
bool wifi_name(std::string_view name);
void map_interfaces(ifaddrs* list, const Profile& profile);
void map_request(int request, ifreq& value, const Profile& profile, const in_addr* netmask = nullptr);
void map_config(ifconf& config, const Profile& profile);
}

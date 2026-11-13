#include "network_profile.h"
#include <cstring>
#include <linux/if_packet.h>
#include <net/if_arp.h>
#include <sys/ioctl.h>

namespace df::network {
namespace {
in_addr address(const Profile& p) {
    in_addr result{};
    memcpy(&result, p.ipv4->data(), 4);
    return result;
}
bool wifi(const char* name) {
    if (!name) return false;
    return wifi_name(std::string_view(name, strnlen(name, IFNAMSIZ)));
}
}
bool wifi_name(std::string_view name) {
    if (!name.starts_with("wlan") || name.size() <= 4 || name.size() >= IFNAMSIZ) return false;
    for (char c : name.substr(4)) if (c < '0' || c > '9') return false;
    return true;
}
void map_interfaces(ifaddrs* list, const Profile& p) {
    for (auto* item = list; item; item = item->ifa_next) {
        if (!wifi(item->ifa_name) || !item->ifa_addr) continue;
        if (p.mac && item->ifa_addr->sa_family == AF_PACKET) {
            auto* link = reinterpret_cast<sockaddr_ll*>(item->ifa_addr);
            if (link->sll_hatype == ARPHRD_ETHER && link->sll_halen == 6) memcpy(link->sll_addr, p.mac->data(), 6);
        }
        if (p.ipv4 && item->ifa_addr->sa_family == AF_INET) {
            reinterpret_cast<sockaddr_in*>(item->ifa_addr)->sin_addr = address(p);
            if ((item->ifa_flags & IFF_BROADCAST) && !(item->ifa_flags & IFF_POINTOPOINT) &&
                item->ifa_broadaddr && item->ifa_broadaddr->sa_family == AF_INET &&
                item->ifa_netmask && item->ifa_netmask->sa_family == AF_INET) {
                const auto mask = reinterpret_cast<sockaddr_in*>(item->ifa_netmask)->sin_addr;
                reinterpret_cast<sockaddr_in*>(item->ifa_broadaddr)->sin_addr.s_addr = address(p).s_addr | ~mask.s_addr;
            }
        }
    }
}
void map_request(int request, ifreq& value, const Profile& p, const in_addr* netmask) {
    if (!wifi(value.ifr_name)) return;
    if (request == SIOCGIFHWADDR && p.mac && value.ifr_hwaddr.sa_family == ARPHRD_ETHER) memcpy(value.ifr_hwaddr.sa_data, p.mac->data(), 6);
    if (!p.ipv4) return;
    if (request == SIOCGIFADDR && value.ifr_addr.sa_family == AF_INET) reinterpret_cast<sockaddr_in*>(&value.ifr_addr)->sin_addr = address(p);
    if (request == SIOCGIFBRDADDR && netmask && value.ifr_broadaddr.sa_family == AF_INET)
        reinterpret_cast<sockaddr_in*>(&value.ifr_broadaddr)->sin_addr.s_addr = address(p).s_addr | ~netmask->s_addr;
}
void map_config(ifconf& config, const Profile& p) {
    if (!p.ipv4 || !config.ifc_req || config.ifc_len < 0 || config.ifc_len > 1024 * 1024 || config.ifc_len % sizeof(ifreq)) return;
    for (size_t i = 0; i < static_cast<size_t>(config.ifc_len) / sizeof(ifreq); ++i) map_request(SIOCGIFADDR, config.ifc_req[i], p);
}
}

#include "../network_profile.h"
#include <arpa/inet.h>
#include <cassert>
#include <cstring>
#include <iostream>
#include <linux/if_packet.h>
#include <net/if_arp.h>
#include <sys/ioctl.h>
using namespace df::network;
int main() {
    Profile p{std::array<unsigned char, 6>{2, 17, 34, 51, 68, 85}, std::array<unsigned char, 4>{192, 168, 2, 5}};
    for (auto name : {"wlan0", "wlan12"}) assert(wifi_name(name));
    for (auto name : {"wlan", "wlan0extra", "rmnet0", "lo", "wlan-1", "wlan0:1", "wlan0123456789012"}) assert(!wifi_name(name));
    sockaddr_in addr{}, mask{}, broadcast{}, other{};
    addr.sin_family = mask.sin_family = broadcast.sin_family = other.sin_family = AF_INET;
    inet_pton(AF_INET, "10.2.3.4", &addr.sin_addr); other = addr;
    inet_pton(AF_INET, "255.255.255.0", &mask.sin_addr);
    inet_pton(AF_INET, "10.2.3.255", &broadcast.sin_addr);
    sockaddr_ll mac{}; mac.sll_family = AF_PACKET; mac.sll_halen = 6; mac.sll_hatype = ARPHRD_ETHER;
    sockaddr_in6 ipv6{}; ipv6.sin6_family = AF_INET6; inet_pton(AF_INET6, "2001:db8::123", &ipv6.sin6_addr);
    const auto before_ipv6 = ipv6;
    ifaddrs ethernet{}, six{}, link{}, four{};
    ethernet.ifa_name = const_cast<char*>("eth0"); ethernet.ifa_addr = reinterpret_cast<sockaddr*>(&other);
    six.ifa_name = const_cast<char*>("wlan0"); six.ifa_addr = reinterpret_cast<sockaddr*>(&ipv6); six.ifa_next = &ethernet;
    link.ifa_name = const_cast<char*>("wlan0"); link.ifa_addr = reinterpret_cast<sockaddr*>(&mac); link.ifa_next = &six;
    four.ifa_name = const_cast<char*>("wlan0"); four.ifa_addr = reinterpret_cast<sockaddr*>(&addr); four.ifa_netmask = reinterpret_cast<sockaddr*>(&mask);
    four.ifa_broadaddr = reinterpret_cast<sockaddr*>(&broadcast); four.ifa_flags = IFF_BROADCAST; four.ifa_next = &link;
    map_interfaces(&four, p);
    assert(memcmp(&addr.sin_addr, p.ipv4->data(), 4) == 0);
    in_addr expected{}; inet_pton(AF_INET, "192.168.2.255", &expected);
    assert(broadcast.sin_addr.s_addr == expected.s_addr);
    assert(memcmp(mac.sll_addr, p.mac->data(), 6) == 0);
    assert(memcmp(&ipv6, &before_ipv6, sizeof(ipv6)) == 0);
    inet_pton(AF_INET, "10.2.3.4", &expected); assert(other.sin_addr.s_addr == expected.s_addr);
    // Missing optional fields, null addresses and unrelated interfaces remain untouched.
    auto prior = addr; auto prior_mac = mac;
    map_interfaces(&four, {});
    assert(memcmp(&prior, &addr, sizeof(addr)) == 0 && memcmp(&prior_mac, &mac, sizeof(mac)) == 0);
    ifaddrs missing{}; missing.ifa_name = const_cast<char*>("wlan0"); map_interfaces(&missing, p);
    four.ifa_flags |= IFF_POINTOPOINT; broadcast.sin_addr = expected;
    map_interfaces(&four, p); assert(broadcast.sin_addr.s_addr == expected.s_addr);
    ifreq request{}; strcpy(request.ifr_name, "wlan0"); request.ifr_addr.sa_family = AF_INET;
    map_request(SIOCGIFADDR, request, p);
    assert(memcmp(&reinterpret_cast<sockaddr_in*>(&request.ifr_addr)->sin_addr, p.ipv4->data(), 4) == 0);
    request.ifr_hwaddr.sa_family = ARPHRD_ETHER; map_request(SIOCGIFHWADDR, request, p);
    assert(memcmp(request.ifr_hwaddr.sa_data, p.mac->data(), 6) == 0);
    request.ifr_broadaddr.sa_family = AF_INET; map_request(SIOCGIFBRDADDR, request, p, &mask.sin_addr);
    inet_pton(AF_INET, "192.168.2.255", &expected);
    assert(reinterpret_cast<sockaddr_in*>(&request.ifr_broadaddr)->sin_addr.s_addr == expected.s_addr);
    ifreq rows[2]{}; strcpy(rows[0].ifr_name, "wlan0"); strcpy(rows[1].ifr_name, "lo");
    rows[0].ifr_addr.sa_family = rows[1].ifr_addr.sa_family = AF_INET;
    ifconf config{}; config.ifc_req = rows; config.ifc_len = sizeof(rows);
    map_config(config, p);
    assert(memcmp(&reinterpret_cast<sockaddr_in*>(&rows[0].ifr_addr)->sin_addr, p.ipv4->data(), 4) == 0);
    assert(reinterpret_cast<sockaddr_in*>(&rows[1].ifr_addr)->sin_addr.s_addr == 0);
    // Malformed lengths and nonterminated names must not read beyond the input.
    config.ifc_len = -1; map_config(config, p); config.ifc_len = sizeof(rows) - 1; map_config(config, p);
    config.ifc_len = 1024 * 1024 + 1; map_config(config, p);
    memset(request.ifr_name, 'w', IFNAMSIZ); auto snapshot = request; map_request(SIOCGIFADDR, request, p);
    assert(memcmp(&snapshot, &request, sizeof(request)) == 0);
    std::cout << "PASS network profile: interface isolation, IPv4/MAC/broadcast, request bounds, IPv6 and optional fields\n";
}

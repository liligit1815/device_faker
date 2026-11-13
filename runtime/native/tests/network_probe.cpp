#include "network_probe.h"
#include "../network_profile.h"
#include <atomic>
#include <cerrno>
#include <cstring>
#include <dirent.h>
#include <ifaddrs.h>
#include <linux/if_packet.h>
#include <net/if_arp.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <thread>
#include <unistd.h>
#include <vector>
namespace {
std::atomic<int> checks{0}, failures{0};
struct Baseline { std::string name; ifreq address{}, mac{}, mask{}; bool has_address = false, has_mac = false, has_mask = false; };
std::vector<Baseline> baseline;
constexpr unsigned char fake_ip[] = {192, 168, 2, 5}, fake_mac[] = {2, 17, 34, 51, 68, 85};
void require(bool ok, const char* name) {
    checks.fetch_add(1);
    if (!ok) { failures.fetch_add(1); fprintf(stderr, "Network check failed: %s errno=%d\n", name, errno); }
}
bool query(int fd, int request, const char* name, ifreq& result, bool raw) {
    result = {}; strncpy(result.ifr_name, name, IFNAMSIZ - 1);
    return (raw ? syscall(SYS_ioctl, fd, request, &result) : ioctl(fd, request, &result)) == 0;
}
int fd_count() { DIR* dir = opendir("/proc/self/fd"); if (!dir) return -1; int count = 0; while (readdir(dir)) count++; closedir(dir); return count; }
void check_interfaces(bool ip, bool mac) {
    ifaddrs* list = nullptr;
    require(getifaddrs(&list) == 0, "getifaddrs success");
    for (auto* item = list; item; item = item->ifa_next) {
        if (!item->ifa_name || !item->ifa_addr) continue;
        bool wifi = df::network::wifi_name(item->ifa_name);
        for (const auto& real : baseline) {
            if (real.name != item->ifa_name) continue;
            if (item->ifa_addr->sa_family == AF_INET && real.has_address) {
                const auto* expected = ip && wifi ? fake_ip : reinterpret_cast<const unsigned char*>(&reinterpret_cast<const sockaddr_in*>(&real.address.ifr_addr)->sin_addr);
                require(memcmp(&reinterpret_cast<sockaddr_in*>(item->ifa_addr)->sin_addr, expected, 4) == 0, "enumerated IPv4 isolated by interface");
                if (wifi && ip && (item->ifa_flags & IFF_BROADCAST) && item->ifa_netmask && item->ifa_broadaddr) {
                    uint32_t address; memcpy(&address, fake_ip, 4);
                    uint32_t mask = reinterpret_cast<sockaddr_in*>(item->ifa_netmask)->sin_addr.s_addr;
                    require(reinterpret_cast<sockaddr_in*>(item->ifa_broadaddr)->sin_addr.s_addr == (address | ~mask), "enumerated broadcast");
                }
            }
            if (item->ifa_addr->sa_family == AF_PACKET && real.has_mac) {
                auto* link = reinterpret_cast<sockaddr_ll*>(item->ifa_addr);
                if (link->sll_halen == 6 && link->sll_hatype == ARPHRD_ETHER) {
                    const auto* expected = mac && wifi ? fake_mac : reinterpret_cast<const unsigned char*>(real.mac.ifr_hwaddr.sa_data);
                    require(memcmp(link->sll_addr, expected, 6) == 0, "enumerated MAC isolated by interface");
                }
            }
        }
    }
    freeifaddrs(list);
}
}
void prepare_network_probe() {
    int fd = socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    require(fd >= 0, "baseline socket");
    ifaddrs* list = nullptr; require(getifaddrs(&list) == 0, "baseline enumeration");
    for (auto* item = list; item; item = item->ifa_next) {
        if (!item->ifa_name) continue;
        bool found = false; for (const auto& prior : baseline) if (prior.name == item->ifa_name) found = true;
        if (found) continue;
        Baseline value; value.name = item->ifa_name;
        value.has_address = query(fd, SIOCGIFADDR, item->ifa_name, value.address, true);
        value.has_mac = query(fd, SIOCGIFHWADDR, item->ifa_name, value.mac, true);
        value.has_mask = query(fd, SIOCGIFNETMASK, item->ifa_name, value.mask, true);
        baseline.push_back(value);
    }
    freeifaddrs(list); if (fd >= 0) close(fd);
}
std::string run_network_probe(const char* mode) {
    bool ip = !strcmp(mode, "full") || !strcmp(mode, "ipv4");
    bool mac = !strcmp(mode, "full") || !strcmp(mode, "mac");
    int fd = socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    require(fd >= 0, "test socket");
    int wifi_ip = 0, wifi_mac = 0;
    for (const auto& real : baseline) {
        ifreq value{};
        bool wifi = df::network::wifi_name(real.name);
        if (real.has_address) {
            require(query(fd, SIOCGIFADDR, real.name.c_str(), value, false), "IPv4 ioctl success");
            const auto* expected = wifi && ip ? fake_ip : reinterpret_cast<const unsigned char*>(&reinterpret_cast<const sockaddr_in*>(&real.address.ifr_addr)->sin_addr);
            require(memcmp(&reinterpret_cast<sockaddr_in*>(&value.ifr_addr)->sin_addr, expected, 4) == 0, "IPv4 ioctl mapping");
            require(query(fd, SIOCGIFADDR, real.name.c_str(), value, true) && memcmp(&value.ifr_addr, &real.address.ifr_addr, sizeof(sockaddr)) == 0, "raw ioctl still real");
            if (wifi) wifi_ip++;
        }
        if (real.has_mac && real.mac.ifr_hwaddr.sa_family == ARPHRD_ETHER) {
            require(query(fd, SIOCGIFHWADDR, real.name.c_str(), value, false), "MAC ioctl success");
            require(memcmp(value.ifr_hwaddr.sa_data, wifi && mac ? fake_mac : reinterpret_cast<const unsigned char*>(real.mac.ifr_hwaddr.sa_data), 6) == 0, "MAC ioctl mapping");
            require(query(fd, SIOCGIFHWADDR, real.name.c_str(), value, true) && memcmp(&value.ifr_hwaddr, &real.mac.ifr_hwaddr, sizeof(sockaddr)) == 0, "kernel MAC unchanged");
            if (wifi) wifi_mac++;
        }
        if (wifi && ip && real.has_mask && query(fd, SIOCGIFBRDADDR, real.name.c_str(), value, false)) {
            uint32_t address; memcpy(&address, fake_ip, 4);
            const auto mask = reinterpret_cast<const sockaddr_in*>(&real.mask.ifr_netmask)->sin_addr.s_addr;
            require(reinterpret_cast<sockaddr_in*>(&value.ifr_broadaddr)->sin_addr.s_addr == (address | ~mask), "broadcast ioctl mapping");
        }
    }
    require(wifi_ip > 0 && wifi_mac > 0, "real Wi-Fi IPv4 and Ethernet MAC coverage");
    ifconf config{}; require(ioctl(fd, SIOCGIFCONF, &config) == 0 && config.ifc_len > 0, "interface config size");
    std::vector<ifreq> rows(static_cast<size_t>(config.ifc_len) / sizeof(ifreq) + 8);
    config.ifc_req = rows.data(); config.ifc_len = rows.size() * sizeof(ifreq);
    require(ioctl(fd, SIOCGIFCONF, &config) == 0, "interface config payload");
    for (size_t i = 0; i < static_cast<size_t>(config.ifc_len) / sizeof(ifreq); ++i) {
        if (ip && df::network::wifi_name(rows[i].ifr_name)) require(memcmp(&reinterpret_cast<sockaddr_in*>(&rows[i].ifr_addr)->sin_addr, fake_ip, 4) == 0, "ifconf IPv4 mapping");
    }
    ifreq invalid{};
    errno = 0; require(ioctl(-1, SIOCGIFADDR, &invalid) == -1 && errno == EBADF, "invalid FD errno preserved");
    require(!query(fd, SIOCGIFADDR, "df_nonexistent", invalid, false) && errno == ENODEV, "unknown interface remains absent");
    int available = -1; require(ioctl(fd, FIONREAD, &available) == 0 && available == 0, "unrelated ioctl preserved");
    require(ioctl(fd, FIOCLEX) == 0, "no-argument ioctl preserved");
    if (fd >= 0) close(fd);
    int before = fd_count();
    check_interfaces(ip, mac);
    std::vector<std::thread> threads;
    for (int n = 0; n < 4; n++) threads.emplace_back([&] { for (int round = 0; round < 25; round++) check_interfaces(ip, mac); });
    for (auto& thread : threads) thread.join();
    require(fd_count() == before, "no descriptor leaks");
    return std::string(failures ? "FAIL " : "PASS ") + std::to_string(checks.load()) + " native network checks; mode=" + mode + "; Wi-Fi IPv4=" + std::to_string(wifi_ip) + "; Wi-Fi MAC=" + std::to_string(wifi_mac) + "; 100 concurrent enumerations";
}

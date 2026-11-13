#include "network_hooks.h"
#include "network_profile.h"
#include <atomic>
#include <cerrno>
#include <cstring>
#include <cstdint>
#include <dobby.h>
#include <mutex>
#include <sched.h>
#include <sys/ioctl.h>
#include <sys/syscall.h>
#include <unistd.h>
#include <xdl.h>

namespace df::network {
namespace {
using GetIfaddrs = int (*)(ifaddrs**);
using Ioctl = int (*)(int, int, ...);
void* getifaddrs_target = nullptr;
void* ioctl_target = nullptr;
std::atomic<GetIfaddrs> original_getifaddrs{nullptr};
std::atomic<Ioctl> original_ioctl{nullptr};
std::atomic<bool> enabled{false};
std::mutex install_mutex;
bool resolved = false, attempted = false;
Profile profile;
int getifaddrs_hook(ifaddrs** result) {
    GetIfaddrs original;
    while (!(original = original_getifaddrs.load(std::memory_order_acquire))) sched_yield();
    const int status = original(result);
    const int saved = errno;
    if (status == 0 && result && enabled.load(std::memory_order_acquire)) map_interfaces(*result, profile);
    errno = saved;
    return status;
}
// This module only builds for AArch64 Android: ioctl's optional word is in x2.
// Capture that register without reading a possibly absent va_arg. The original
// variadic libc wrapper receives the same bits as an explicit pointer argument.
int ioctl_hook(int fd, int request, uintptr_t word) {
    void* argument = reinterpret_cast<void*>(word);
    auto original = original_ioctl.load(std::memory_order_acquire);
    const int status = original ? original(fd, request, argument) : static_cast<int>(syscall(SYS_ioctl, fd, request, argument));
    const int saved = errno;
    if (status == 0 && argument && enabled.load(std::memory_order_acquire)) {
        if (request == SIOCGIFCONF) map_config(*static_cast<ifconf*>(argument), profile);
        else if (request == SIOCGIFADDR || request == SIOCGIFHWADDR || request == SIOCGIFBRDADDR) {
            auto& value = *static_cast<ifreq*>(argument);
            in_addr mask{};
            const in_addr* available = nullptr;
            if (request == SIOCGIFBRDADDR && profile.ipv4 && original &&
                wifi_name(std::string_view(value.ifr_name, strnlen(value.ifr_name, IFNAMSIZ)))) {
                ifreq query{};
                memcpy(query.ifr_name, value.ifr_name, IFNAMSIZ);
                if (original(fd, SIOCGIFNETMASK, &query) == 0 && query.ifr_netmask.sa_family == AF_INET) {
                    mask = reinterpret_cast<sockaddr_in*>(&query.ifr_netmask)->sin_addr;
                    available = &mask;
                }
            }
            map_request(request, value, profile, available);
        }
    }
    errno = saved;
    return status;
}
template<size_t N> bool bytes(JNIEnv* env, jbyteArray input, std::optional<std::array<unsigned char, N>>& output) {
    if (!input) return true;
    if (env->GetArrayLength(input) != static_cast<jsize>(N)) return false;
    output.emplace();
    env->GetByteArrayRegion(input, 0, N, reinterpret_cast<jbyte*>(output->data()));
    return !env->ExceptionCheck();
}
}
bool prepare() {
    std::lock_guard lock(install_mutex);
    if (resolved) return true;
    void* libc = xdl_open("libc.so", XDL_DEFAULT);
    if (!libc) return false;
    getifaddrs_target = xdl_sym(libc, "getifaddrs", nullptr);
    // Never patch the short __ioctl syscall stub. Binder threads can already be
    // asleep in its svc instruction and resume into bytes overwritten by a far
    // jump. Patch the public wrapper's prologue, away from syscall return PCs.
    ioctl_target = xdl_sym(libc, "ioctl", nullptr);
    xdl_close(libc);
    resolved = getifaddrs_target && ioctl_target;
    return resolved;
}
jint configure_jni(JNIEnv* env, jclass, jbyteArray mac, jbyteArray ipv4) {
    std::lock_guard lock(install_mutex);
    if (attempted || !resolved) return -1;
    Profile proposed;
    if (!bytes(env, mac, proposed.mac) || !bytes(env, ipv4, proposed.ipv4) || (!proposed.mac && !proposed.ipv4)) return -2;
    profile = proposed;
    attempted = true;
    dobby_dummy_func_t backup = nullptr;
    if (DobbyHook(getifaddrs_target, reinterpret_cast<dobby_dummy_func_t>(getifaddrs_hook), &backup) || !backup) return -3;
    original_getifaddrs.store(reinterpret_cast<GetIfaddrs>(backup), std::memory_order_release);
    backup = nullptr;
    if (DobbyHook(ioctl_target, reinterpret_cast<dobby_dummy_func_t>(ioctl_hook), &backup) || !backup) return -3;
    original_ioctl.store(reinterpret_cast<Ioctl>(backup), std::memory_order_release);
    enabled.store(true, std::memory_order_release);
    return 0;
}
}

#include "cpu_hooks.h"
#include "cpu_file.h"
#include <android/log.h>
#include <atomic>
#include <cerrno>
#include <cstdlib>
#include <dobby.h>
#include <fcntl.h>
#include <mutex>
#include <sched.h>
#include <sys/syscall.h>
#include <sys/stat.h>
#include <unistd.h>
#include <xdl.h>

namespace df::cpu {
namespace {
using Open = int (*)(const char*, int, ...);
using Openat = int (*)(int, const char*, int, ...);
using Open2 = int (*)(const char*, int);
using Openat2 = int (*)(int, const char*, int);
using Sysconf = long (*)(int);
using Count = int (*)();
template<class F> struct Slot {
    void* target = nullptr;
    std::atomic<F> original{nullptr};
    template<class Replacement> bool install(Replacement replacement) {
        dobby_dummy_func_t backup = nullptr;
        if (!target || DobbyHook(target, reinterpret_cast<dobby_dummy_func_t>(replacement), &backup) || !backup) return false;
        original.store(reinterpret_cast<F>(backup), std::memory_order_release);
        return true;
    }
    F get() const {
        F result;
        while (!(result = original.load(std::memory_order_acquire))) sched_yield();
        return result;
    }
};
Slot<Openat> openat_slot;
Slot<Open> open_slot;
Slot<Open2> open2_slot;
Slot<Openat2> openat2_slot;
Slot<Sysconf> sysconf_slot;
Slot<Count> online_slot, configured_slot;
std::atomic<bool> enabled{false};
std::atomic<uint64_t> file_failures{0};
std::mutex install_mutex;
Profile profile;
std::string app_data_directory;
int private_directory = -1; // resident after enable; closed on failed setup
bool resolved = false, attempted = false;
thread_local bool replacing = false;
int mapped(int fd, int flags) {
    if (fd >= 0 && enabled.load(std::memory_order_acquire) && !replacing) {
        replacing = true;
        if (replace_opened_file(fd, flags, profile, nullptr, private_directory) == Replacement::Failed) file_failures.fetch_add(1, std::memory_order_relaxed);
        replacing = false;
    }
    return fd;
}
bool needs_mode(int flags) { return (flags & O_CREAT) || (flags & O_TMPFILE) == O_TMPFILE; }
// AArch64 argument registers retain the optional mode word; only use it for
// flags that require it. No va_arg is read for the two-argument open call.
int open_hook(const char* path, int flags, int incoming_mode) {
    const int mode = needs_mode(flags) ? incoming_mode : 0;
    auto original = open_slot.original.load(std::memory_order_acquire);
    return mapped(original ? original(path, flags, mode) : static_cast<int>(syscall(SYS_openat, AT_FDCWD, path, flags, mode)), flags);
}
int openat_hook(int dir, const char* path, int flags, int incoming_mode) {
    const int mode = needs_mode(flags) ? incoming_mode : 0;
    auto original = openat_slot.original.load(std::memory_order_acquire);
    return mapped(original ? original(dir, path, flags, mode) : static_cast<int>(syscall(SYS_openat, dir, path, flags, mode)), flags);
}
int open2_hook(const char* path, int flags) {
    auto original = open2_slot.original.load(std::memory_order_acquire);
    if (!original && needs_mode(flags)) abort(); // preserve fortify rejection
    return mapped(original ? original(path, flags) : static_cast<int>(syscall(SYS_openat, AT_FDCWD, path, flags, 0)), flags);
}
int openat2_hook(int dir, const char* path, int flags) {
    auto original = openat2_slot.original.load(std::memory_order_acquire);
    if (!original && needs_mode(flags)) abort();
    return mapped(original ? original(dir, path, flags) : static_cast<int>(syscall(SYS_openat, dir, path, flags, 0)), flags);
}
long sysconf_hook(int name) {
    const auto original = sysconf_slot.get();
    if (enabled.load(std::memory_order_acquire) && profile.cores &&
        (name == _SC_NPROCESSORS_CONF || name == _SC_NPROCESSORS_ONLN)) return *profile.cores;
    return original(name);
}
int online_hook() {
    auto original = online_slot.get();
    return enabled.load(std::memory_order_acquire) && profile.cores ? static_cast<int>(*profile.cores) : original();
}
int configured_hook() {
    auto original = configured_slot.get();
    return enabled.load(std::memory_order_acquire) && profile.cores ? static_cast<int>(*profile.cores) : original();
}
bool bytes(JNIEnv* env, jbyteArray input, std::optional<std::string>& output) {
    if (!input) return true;
    const jsize size = env->GetArrayLength(input);
    if (size < 0 || size > 256) return false;
    output.emplace(size, '\0');
    env->GetByteArrayRegion(input, 0, size, reinterpret_cast<jbyte*>(output->data()));
    return !env->ExceptionCheck();
}
}
bool prepare() {
    std::lock_guard lock(install_mutex);
    if (resolved) return true;
    void* libc = xdl_open("libc.so", XDL_DEFAULT);
    if (!libc) return false;
    // Keep the syscall stub intact: an existing thread blocked in openat must
    // return to its original svc continuation, not a newly installed literal.
    open_slot.target = xdl_sym(libc, "open", nullptr);
    openat_slot.target = xdl_sym(libc, "openat", nullptr);
    open2_slot.target = xdl_sym(libc, "__open_2", nullptr);
    openat2_slot.target = xdl_sym(libc, "__openat_2", nullptr);
    sysconf_slot.target = xdl_sym(libc, "sysconf", nullptr);
    online_slot.target = xdl_sym(libc, "get_nprocs", nullptr);
    configured_slot.target = xdl_sym(libc, "get_nprocs_conf", nullptr);
    const bool aliases = xdl_sym(libc, "open64", nullptr) == open_slot.target && xdl_sym(libc, "openat64", nullptr) == openat_slot.target;
    xdl_close(libc);
    resolved = aliases && open_slot.target && openat_slot.target && open2_slot.target && openat2_slot.target && sysconf_slot.target && online_slot.target && configured_slot.target;
    return resolved;
}
bool set_app_data_directory(const char* path) {
    std::lock_guard lock(install_mutex);
    if (attempted || !path) return false;
    std::string candidate(path);
    if ((!candidate.empty() && candidate.front() != '/') || candidate.size() > 4096) return false;
    app_data_directory = std::move(candidate);
    return true;
}
jint configure_jni(JNIEnv* env, jclass, jbyteArray name, jbyteArray hardware, jint cores) {
    std::lock_guard lock(install_mutex);
    if (attempted || !resolved) return -1;
    Profile proposed;
    if (!bytes(env, name, proposed.name) || !bytes(env, hardware, proposed.hardware) || cores < -1 || cores == 0) return -2;
    if (cores > 0) proposed.cores = static_cast<unsigned>(cores);
    if (!valid(proposed)) return -2;
    if (!proposed.name && !proposed.hardware && !proposed.cores) return -2;
    // Exercise the entire FD replacement under the app's current permissions
    // before installing hooks. Permission failure is not a successful profile.
    const int fd = open("/proc/cpuinfo", O_RDONLY | O_CLOEXEC);
    if (fd < 0) { __android_log_print(ANDROID_LOG_WARN, "DeviceFakerRuntime", "CPU preflight source_open failed: errno=%d", errno); return -3; }
    Failure failure;
    bool preflight = replace_opened_file(fd, O_RDONLY | O_CLOEXEC, proposed, &failure) == Replacement::Replaced;
    int candidate_directory = -1;
    if (!preflight && (failure.error == EACCES || failure.error == EPERM || failure.error == ENOSYS || failure.error == EINVAL)
        && std::string_view(failure.stage).starts_with("memfd_") && !app_data_directory.empty() && getuid() % 100000 >= 10000) {
        // No root-created output or policy changes: access and ownership are
        // checked under the final app UID. A missing/inaccessible directory,
        // symlink, unsupported O_TMPFILE, or any write failure keeps the group off.
        candidate_directory = static_cast<int>(syscall(SYS_openat, AT_FDCWD, app_data_directory.c_str(), O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC, 0));
        struct stat directory_metadata{};
        if (candidate_directory >= 0 && fstat(candidate_directory, &directory_metadata) == 0 && directory_metadata.st_uid == getuid()) {
            preflight = replace_opened_file(fd, O_RDONLY | O_CLOEXEC, proposed, &failure, candidate_directory) == Replacement::Replaced;
        }
        if (!preflight && candidate_directory >= 0) { close(candidate_directory); candidate_directory = -1; }
    }
    close(fd);
    if (!preflight) { __android_log_print(ANDROID_LOG_WARN, "DeviceFakerRuntime", "CPU preflight %s failed: errno=%d", failure.stage, failure.error); return -3; }
    profile = std::move(proposed);
    private_directory = candidate_directory;
    attempted = true;
    // Partial installations remain resident and pass through while disabled.
    auto failed_install = [] { if (private_directory >= 0) { close(private_directory); private_directory = -1; } return -4; };
    if (profile.cores && (!sysconf_slot.install(sysconf_hook) || !online_slot.install(online_hook) || !configured_slot.install(configured_hook))) return failed_install();
    if (!open_slot.install(open_hook) || !openat_slot.install(openat_hook) || !open2_slot.install(open2_hook) || !openat2_slot.install(openat2_hook)) return failed_install();
    __android_log_print(ANDROID_LOG_INFO, "DeviceFakerRuntime", "CPU snapshot backend: %s", private_directory >= 0 ? "private_unnamed_file" : "sealed_memfd");
    enabled.store(true, std::memory_order_release);
    return 0;
}
}

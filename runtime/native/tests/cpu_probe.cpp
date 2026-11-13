#include "cpu_probe.h"
#include "../cpu_profile.h"
#include <atomic>
#include <chrono>
#include <cerrno>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <dirent.h>
#include <dlfcn.h>
#include <fcntl.h>
#include <sched.h>
#include <string>
#include <sys/auxv.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/sysinfo.h>
#include <thread>
#include <unistd.h>
#include <vector>
namespace {
std::atomic<int> failures{0}, checks{0};
long real_online = 0, real_configured = 0, real_page = 0;
unsigned long real_hwcap = 0, real_hwcap2 = 0;
cpu_set_t real_affinity{};
int before_fd = -1;
std::string real_info, real_online_text, real_possible_text;
std::thread blocked_open;
std::string fifo_path;
std::atomic<pid_t> blocked_tid{0};
std::atomic<bool> blocked_returned{false};
void require(bool condition, const char* name) {
    checks.fetch_add(1);
    if (!condition) { failures.fetch_add(1); fprintf(stderr, "CPU check failed: %s errno=%d\n", name, errno); }
}
std::string read_fd(int fd) {
    if (fd < 0) return {};
    std::string text;
    char buffer[103];
    ssize_t size;
    while ((size = read(fd, buffer, sizeof(buffer))) > 0) text.append(buffer, static_cast<size_t>(size));
    require(size == 0, "read reaches EOF");
    return text;
}
std::string file(const char* path, bool raw = false) {
    const int fd = raw ? static_cast<int>(syscall(SYS_openat, AT_FDCWD, path, O_RDONLY | O_CLOEXEC, 0)) : open(path, O_RDONLY | O_CLOEXEC);
    require(fd >= 0, "open readable fixture");
    const auto text = read_fd(fd);
    if (fd >= 0) close(fd);
    return text;
}
int fd_count() {
    DIR* dir = opendir("/proc/self/fd");
    if (!dir) return -1;
    int result = 0; while (readdir(dir)) ++result;
    closedir(dir); return result;
}
void descriptor(const std::string& expected, int flags) {
    int dir = open("/proc", O_PATH | O_DIRECTORY | O_CLOEXEC);
    require(dir >= 0, "proc directory");
    int fd = openat(dir, "cpuinfo", flags); close(dir);
    require(fd >= 0, "relative openat");
    if (fd < 0) return;
    require((fcntl(fd, F_GETFL) & O_ACCMODE) == O_RDONLY, "readonly access");
    require((fcntl(fd, F_GETFD) & FD_CLOEXEC) == ((flags & O_CLOEXEC) ? FD_CLOEXEC : 0), "cloexec preserved");
    char bytes[13];
    require(read(fd, bytes, 7) == 7 && std::string(bytes, 7) == expected.substr(0, 7), "short read");
    require(pread(fd, bytes, 13, 5) == 13 && std::string(bytes, 13) == expected.substr(5, 13), "pread offset");
    int alias = dup(fd); require(alias >= 0, "dup");
    require(read(alias, bytes, 7) == 7 && std::string(bytes, 7) == expected.substr(7, 7), "dup shared offset");
    require(lseek(fd, 0, SEEK_CUR) == 14, "original offset after dup");
    if (alias >= 0) close(alias);
    errno = 0; require(write(fd, "x", 1) == -1 && errno == EBADF, "write rejected");
    require(lseek(fd, 0, SEEK_SET) == 0 && read_fd(fd) == expected, "seek and reread");
    close(fd);
}
}
void prepare_cpu_probe() {
    real_online = sysconf(_SC_NPROCESSORS_ONLN);
    real_configured = sysconf(_SC_NPROCESSORS_CONF);
    real_page = sysconf(_SC_PAGESIZE);
    real_hwcap = getauxval(AT_HWCAP); real_hwcap2 = getauxval(AT_HWCAP2);
    require(sched_getaffinity(0, sizeof(real_affinity), &real_affinity) == 0, "baseline affinity");
    before_fd = open("/proc/cpuinfo", O_RDONLY | O_CLOEXEC);
    real_info = file("/proc/cpuinfo", true);
    real_online_text = file("/sys/devices/system/cpu/online", true);
    real_possible_text = file("/sys/devices/system/cpu/possible", true);
    fifo_path = "/data/local/tmp/device-faker-cpu-open-" + std::to_string(getpid());
    const bool created = mkfifo(fifo_path.c_str(), 0600) == 0;
    require(created, "create owned blocking-open fixture");
    if (!created) { fifo_path.clear(); return; }
    blocked_open = std::thread([] {
        blocked_tid.store(static_cast<pid_t>(syscall(SYS_gettid)), std::memory_order_release);
        int fd = open(fifo_path.c_str(), O_RDONLY | O_CLOEXEC);
        blocked_returned.store(fd >= 0, std::memory_order_release);
        if (fd >= 0) close(fd);
    });
    bool sleeping_in_open = false;
    for (int round = 0; round < 2000; round++) {
        auto tid = blocked_tid.load(std::memory_order_acquire);
        if (tid) {
            auto state = file(("/proc/self/task/" + std::to_string(tid) + "/syscall").c_str(), true);
            sleeping_in_open = state.starts_with(std::to_string(SYS_openat) + " ");
            if (sleeping_in_open) break;
        }
        std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    require(sleeping_in_open && !blocked_returned.load(), "existing thread blocked inside openat before hooks");
}
void finish_cpu_probe() {
    if (fifo_path.empty()) return;
    int partner = static_cast<int>(syscall(SYS_openat, AT_FDCWD, fifo_path.c_str(), O_RDWR | O_NONBLOCK | O_CLOEXEC, 0));
    require(partner >= 0, "release blocking-open fixture");
    if (partner < 0) abort(); // do not hang the test runner on a failed fixture
    if (blocked_open.joinable()) blocked_open.join();
    require(blocked_returned.load(), "pre-existing blocked open resumes through untouched syscall stub");
    close(partner); unlink(fifo_path.c_str()); fifo_path.clear();
}
std::string run_cpu_probe(const char* mode) {
    finish_cpu_probe();
    const std::string_view kind(mode);
    const bool counts = kind == "full" || kind == "cores";
    const bool names = kind == "full" || kind == "names";
    const bool enabled = counts || names;
    df::cpu::Profile p;
    if (counts) p.cores = 3;
    if (names) { p.name = "DF Test CPU 中文"; p.hardware = "DF Test SoC"; }
    const auto transformed = df::cpu::cpuinfo(p, real_info);
    require(transformed.has_value(), "expected view parse");
    if (!transformed) return "FAIL CPU expected view";
    require(sysconf(_SC_NPROCESSORS_ONLN) == (counts ? 3 : real_online), "sysconf online");
    require(sysconf(_SC_NPROCESSORS_CONF) == (counts ? 3 : real_configured), "sysconf configured");
    require(get_nprocs() == (counts ? 3 : real_online), "get_nprocs");
    require(get_nprocs_conf() == (counts ? 3 : real_configured), "get_nprocs_conf");
    require(sysconf(_SC_PAGESIZE) == real_page, "unrelated sysconf");
    require(getauxval(AT_HWCAP) == real_hwcap && getauxval(AT_HWCAP2) == real_hwcap2, "instruction capability unchanged");
    cpu_set_t affinity{};
    require(sched_getaffinity(0, sizeof(affinity), &affinity) == 0 && memcmp(&affinity, &real_affinity, sizeof(affinity)) == 0, "physical affinity unchanged");
    require(read_fd(before_fd) == real_info, "already-open descriptor remains real");
    close(before_fd); before_fd = -1;
    require(file("/proc/cpuinfo", true) == real_info, "direct syscall remains real");
    require(file("/proc/cpuinfo") == *transformed, "new native open view");
    using Open2 = int (*)(const char*, int);
    using Openat2 = int (*)(int, const char*, int);
    auto open2 = reinterpret_cast<Open2>(dlsym(RTLD_DEFAULT, "__open_2"));
    auto openat2 = reinterpret_cast<Openat2>(dlsym(RTLD_DEFAULT, "__openat_2"));
    for (int fd : {open64("/proc/cpuinfo", O_RDONLY), openat64(AT_FDCWD, "/proc/cpuinfo", O_RDONLY),
        open2 ? open2("/proc/cpuinfo", O_RDONLY) : -1, openat2 ? openat2(AT_FDCWD, "/proc/cpuinfo", O_RDONLY) : -1}) {
        require(fd >= 0 && read_fd(fd) == *transformed, "public/fortify/largefile open entry");
        if (fd >= 0) close(fd);
    }
    require(file("/sys/devices/system/cpu/online") == (counts ? "0-2\n" : real_online_text), "online list");
    require(file("/sys/devices/system/cpu/possible") == (counts ? "0-2\n" : real_possible_text), "possible list");
    require(file("/proc/version") == file("/proc/version", true), "unrelated file unchanged");
    errno = 0; require(open("/proc/device-faker-does-not-exist", O_RDONLY) == -1 && errno == ENOENT, "missing path not fabricated");
    FILE* stream = fopen("/proc/cpuinfo", "re");
    require(stream != nullptr, "fopen");
    if (stream) {
        std::string stdio_text; char chunk[51];
        while (fgets(chunk, sizeof(chunk), stream)) stdio_text += chunk;
        require(feof(stream) && !ferror(stream) && stdio_text == *transformed, "stdio shares view");
        fclose(stream);
    }
    const int initial_fds = fd_count();
    if (enabled) {
        descriptor(*transformed, O_RDONLY | O_CLOEXEC);
        descriptor(*transformed, O_RDONLY);
        std::vector<std::thread> workers;
        for (int n = 0; n < 4; ++n) workers.emplace_back([&] {
            for (int round = 0; round < 12; ++round) descriptor(*transformed, O_RDONLY | O_CLOEXEC);
        });
        for (auto& worker : workers) worker.join();
    }
    require(fd_count() == initial_fds, "no FD leak");
    return std::string(failures.load() ? "FAIL " : "PASS ") + std::to_string(checks.load()) +
        " CPU native assertions; mode=" + mode + "; failures=" + std::to_string(failures.load());
}

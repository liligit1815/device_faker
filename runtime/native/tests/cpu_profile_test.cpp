#include "../cpu_profile.h"
#include "../cpu_file.h"
#include <cassert>
#include <cerrno>
#include <dirent.h>
#include <fcntl.h>
#include <iostream>
#include <string>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <thread>
#include <unistd.h>
#include <vector>
using namespace df::cpu;
namespace {
const std::string source = "processor\t: 0\nFeatures\t: fp asimd aes\nCPU part\t: 0xd01\n\nprocessor\t: 4\nFeatures\t: fp asimd aes\nCPU part\t: 0xd02\n\nHardware\t: original\nRevision\t: 42\n";
std::string read_all(int fd) {
    std::string result;
    char bytes[17];
    ssize_t count;
    while ((count = read(fd, bytes, sizeof(bytes))) > 0) result.append(bytes, static_cast<size_t>(count));
    assert(count == 0);
    return result;
}
int fd_count() {
    DIR* dir = opendir("/proc/self/fd"); assert(dir);
    int count = 0;
    while (readdir(dir)) ++count;
    closedir(dir);
    return count;
}
void descriptor_check(const Profile& profile, int directory = -1) {
    int fd = open("/proc/cpuinfo", O_RDONLY | O_CLOEXEC); assert(fd >= 0);
    const auto original = read_all(fd);
    assert(lseek(fd, 0, SEEK_SET) == 0);
    const auto expected = cpuinfo(profile, original); assert(expected);
    errno = EDOM;
    assert(replace_opened_file(fd, O_RDONLY | O_CLOEXEC, profile, nullptr, directory) == Replacement::Replaced);
    assert(errno == EDOM);
    assert((fcntl(fd, F_GETFL) & O_ACCMODE) == O_RDONLY);
    assert((fcntl(fd, F_GETFD) & FD_CLOEXEC) != 0);
    struct stat metadata{};
    assert(fstat(fd, &metadata) == 0 && (metadata.st_mode & 0111) == 0);
    if (directory < 0) {
        const int seals = F_SEAL_WRITE | F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL;
        const int actual_seals = fcntl(fd, F_GET_SEALS);
        assert(actual_seals >= 0 && (actual_seals & seals) == seals);
        // Reopening the descriptor must not turn the sealed CPU view writable.
        const auto path = "/proc/self/fd/" + std::to_string(fd);
        int writable = open(path.c_str(), O_RDWR);
        if (writable >= 0) {
            assert(pwrite(writable, "x", 1, 0) == -1 && errno == EPERM);
            assert(ftruncate(writable, 0) == -1 && errno == EPERM);
            close(writable);
        } else assert(errno == EACCES || errno == EPERM);
    } else {
        assert(metadata.st_nlink == 0 && (metadata.st_mode & 0777) == 0400 && metadata.st_uid == getuid());
    }
    char head[7];
    assert(read(fd, head, 7) == 7 && std::string(head, 7) == expected->substr(0, 7));
    char offset[13];
    assert(pread(fd, offset, 13, 5) == 13 && std::string(offset, 13) == expected->substr(5, 13));
    int alias = dup(fd); assert(alias >= 0);
    assert(read(alias, head, 7) == 7 && std::string(head, 7) == expected->substr(7, 7));
    assert(lseek(fd, 0, SEEK_CUR) == 14);
    close(alias);
    assert(write(fd, "x", 1) == -1 && errno == EBADF);
    assert(lseek(fd, 0, SEEK_SET) == 0);
    assert(read_all(fd) == *expected);
    close(fd);
}
}
int main() {
    Profile empty;
    assert(cpuinfo(empty, source) == source);
    Profile named{std::string("虚拟 CPU"), std::string("Test SoC"), {}};
    auto text = cpuinfo(named, source); assert(text);
    assert(text->find("processor\t: 4") != std::string::npos);
    assert(text->find("model name\t: 虚拟 CPU") != std::string::npos);
    assert(text->find("Hardware\t: Test SoC") != std::string::npos);
    assert(text->find("Features\t: fp asimd aes") != std::string::npos);
    assert(text->find("CPU part\t: 0xd02") != std::string::npos);
    assert(text->find("Revision\t: 42") != std::string::npos);
    Profile changed = named; changed.cores = 3;
    text = cpuinfo(changed, source); assert(text);
    assert(text->find("processor\t: 2") != std::string::npos);
    assert(text->find("processor\t: 4") == std::string::npos);
    assert(contents("/sys/devices/system/cpu/online", changed, "0-7\n") == "0-2\n");
    assert(contents("/sys/devices/system/cpu/offline", changed, "4\n") == "\n");
    changed.cores = 1;
    assert(contents("/sys/devices/system/cpu/possible", changed, "0-7\n") == "0\n");
    assert(!matches("/sys/devices/system/cpu/online", named));
    assert(!matches("/proc/cpuinfo.extra", changed));
    assert(!matches("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq", changed));
    assert(!cpuinfo(changed, "unrecognized format\n"));
    assert(!cpuinfo(changed, "processor :\n"));
    assert(!cpuinfo(changed, "processor : 0\nprocessor : 1\n"));
    for (auto invalid : {std::string("name\nFeatures: injected"), std::string(257, 'a'), std::string("a\0b", 3)}) {
        auto profile = named; profile.name = invalid;
        assert(!valid(profile));
    }
    changed.cores = 256;
    assert(!cpuinfo(changed, "processor : 0\nopaque : " + std::string(100000, 'x') + "\n"));
    changed.cores = 3;
    descriptor_check(changed);
    // Existing offsets and unrelated files must not be altered.
    int unrelated = open("/proc/version", O_RDONLY); assert(unrelated >= 0);
    assert(lseek(unrelated, 3, SEEK_SET) == 3);
    assert(replace_opened_file(unrelated, O_RDONLY, changed) == Replacement::Unrelated);
    assert(lseek(unrelated, 0, SEEK_CUR) == 3); close(unrelated);
    int count = fd_count();
    std::vector<std::thread> threads;
    for (int n = 0; n < 4; ++n) threads.emplace_back([&] { for (int round = 0; round < 10; ++round) descriptor_check(changed); });
    for (auto& thread : threads) thread.join();
    assert(fd_count() == count);
    char temporary[] = "/tmp/device-faker-cpu-XXXXXX";
    assert(mkdtemp(temporary));
    int directory = open(temporary, O_RDONLY | O_DIRECTORY | O_CLOEXEC); assert(directory >= 0);
    int private_count = fd_count();
    threads.clear();
    for (int n = 0; n < 4; ++n) threads.emplace_back([&] { for (int round = 0; round < 10; ++round) descriptor_check(changed, directory); });
    for (auto& thread : threads) thread.join();
    assert(fd_count() == private_count);
    close(directory);
    assert(rmdir(temporary) == 0); // no named temporary files remain
    int no_temporary_files = open("/proc", O_RDONLY | O_DIRECTORY | O_CLOEXEC); assert(no_temporary_files >= 0);
    int unchanged = open("/proc/cpuinfo", O_RDONLY | O_CLOEXEC); assert(unchanged >= 0);
    const auto unchanged_text = read_all(unchanged); assert(lseek(unchanged, 7, SEEK_SET) == 7);
    Failure private_failure;
    assert(replace_opened_file(unchanged, O_RDONLY | O_CLOEXEC, changed, &private_failure, no_temporary_files) == Replacement::Failed);
    assert(std::string(private_failure.stage) == "private_file_create" && private_failure.error != 0);
    assert(lseek(unchanged, 0, SEEK_CUR) == 7 && read_all(unchanged) == unchanged_text.substr(7));
    close(unchanged); close(no_temporary_files);
    // Resource exhaustion must leave the original descriptor valid and real.
    pid_t child = fork(); assert(child >= 0);
    if (child == 0) {
        int fd = open("/proc/cpuinfo", O_RDONLY); assert(fd >= 0);
        const auto real = read_all(fd); assert(lseek(fd, 0, SEEK_SET) == 0);
        rlimit limit{static_cast<rlim_t>(fd + 1), static_cast<rlim_t>(fd + 1)};
        assert(setrlimit(RLIMIT_NOFILE, &limit) == 0);
        Failure failure;
        assert(replace_opened_file(fd, O_RDONLY, changed, &failure) == Replacement::Failed);
        assert(std::string(failure.stage) == "memfd_create" && failure.error == EMFILE);
        assert(read_all(fd) == real); close(fd); _exit(0);
    }
    int status = 0; assert(waitpid(child, &status, 0) == child && WIFEXITED(status) && WEXITSTATUS(status) == 0);
    std::cout << "PASS CPU profile, bounds, descriptor semantics, concurrency and exhaustion\n";
}

#include "cpu_file.h"
#include <cerrno>
#include <cstdio>
#include <fcntl.h>
#include <linux/memfd.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <unistd.h>

namespace df::cpu {
namespace {
// Raw syscalls avoid re-entering open hooks and libc descriptor ownership hooks
// while constructing a replacement that has not yet been returned to libc.
struct Fd {
    int value = -1;
    ~Fd() { if (value >= 0) syscall(SYS_close, value); }
};
struct Errno { int value = errno; ~Errno() { errno = value; } };
bool failed(Failure* failure, const char* stage, int error = errno) {
    if (failure) { failure->stage = stage; failure->error = error; }
    return false;
}
std::optional<std::string> read_cpuinfo(int fd, Failure* failure) {
    std::string text;
    char buffer[4096];
    for (;;) {
        const auto count = syscall(SYS_pread64, fd, buffer, sizeof(buffer), static_cast<off_t>(text.size()));
        if (count < 0) { if (errno == EINTR) continue; failed(failure, "source_read"); return {}; }
        if (count == 0) return text;
        text.append(buffer, static_cast<size_t>(count));
        if (text.size() > 1024 * 1024) { failed(failure, "source_size", 0); return {}; }
    }
}
bool materialize(int original, int flags, const std::string& text, Failure* failure, int private_directory) {
    struct stat metadata{};
    if (fstat(original, &metadata)) return failed(failure, "source_stat");
    if (!S_ISREG(metadata.st_mode)) return failed(failure, "source_type", 0);
    // CPU text is data. New kernels can create a non-executable memfd without
    // fchmod, which ordinary Android app domains may forbid on anonymous files.
    // Older kernels reject this flag with EINVAL; only that case may retry the
    // legacy API, and removal of execute bits is then mandatory before use.
    constexpr unsigned noexec_seal = 0x0008U; // MFD_NOEXEC_SEAL, Linux UAPI
    const bool private_file = private_directory >= 0;
    Fd memory{private_file
        ? static_cast<int>(syscall(SYS_openat, private_directory, ".", O_TMPFILE | O_RDWR | O_CLOEXEC, 0600))
        : static_cast<int>(syscall(SYS_memfd_create, "df_cpu_view", MFD_CLOEXEC | MFD_ALLOW_SEALING | noexec_seal))};
    if (!private_file && memory.value < 0 && errno == EINVAL) {
        memory.value = static_cast<int>(syscall(SYS_memfd_create, "df_cpu_view", MFD_CLOEXEC | MFD_ALLOW_SEALING));
        if (memory.value >= 0 && fchmod(memory.value, metadata.st_mode & 0666)) return failed(failure, "memfd_legacy_mode");
    }
    if (memory.value < 0) return failed(failure, private_file ? "private_file_create" : "memfd_create");
    struct stat memory_metadata{};
    if (fstat(memory.value, &memory_metadata)) return failed(failure, "memfd_stat");
    if ((memory_metadata.st_mode & 0111) != 0) return failed(failure, "memfd_executable", 0);
    size_t position = 0;
    while (position < text.size()) {
        const auto count = syscall(SYS_write, memory.value, text.data() + position, text.size() - position);
        if (count < 0 && errno == EINTR) continue;
        if (count <= 0) return failed(failure, "memfd_write", count < 0 ? errno : 0);
        position += static_cast<size_t>(count);
    }
    if (private_file) {
        // An O_TMPFILE has no pathname and disappears when the last FD closes.
        // Drop its writer after committing the readonly FD. Unlike memfd this
        // backend does not promise kernel seals or original procfs metadata.
        if (fchmod(memory.value, S_IRUSR)) return failed(failure, "private_file_mode");
    } else if (fcntl(memory.value, F_ADD_SEALS, F_SEAL_WRITE | F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL)) return failed(failure, "memfd_seal");
    char path[64];
    snprintf(path, sizeof(path), "/proc/self/fd/%d", memory.value);
    const int retained_flags = flags & (O_NONBLOCK | O_APPEND | O_CLOEXEC | O_SYNC | O_DSYNC | O_NOCTTY);
    Fd readonly{static_cast<int>(syscall(SYS_openat, AT_FDCWD, path, O_RDONLY | retained_flags, 0))};
    if (readonly.value < 0) return failed(failure, private_file ? "private_file_readonly_open" : "memfd_readonly_open");
    // Retain the original descriptor number and requested close-on-exec state.
    // dup3 commits only after all preparation has succeeded; no FD map or close
    // interception is needed for read/pread/lseek/dup/stdio and concurrent reuse.
    if (syscall(SYS_dup3, readonly.value, original, flags & O_CLOEXEC) < 0) return failed(failure, "descriptor_commit");
    return true;
}
}
Replacement replace_opened_file(int fd, int flags, const Profile& profile, Failure* failure, int private_directory) {
    if (fd < 0 || (flags & O_ACCMODE) != O_RDONLY || (flags & (O_PATH | O_DIRECTORY))) return Replacement::Unrelated;
    Errno restore_errno;
    char reference[64], target[4096];
    snprintf(reference, sizeof(reference), "/proc/self/fd/%d", fd);
    const auto length = syscall(SYS_readlinkat, AT_FDCWD, reference, target, sizeof(target));
    if (length <= 0 || static_cast<size_t>(length) >= sizeof(target)) { failed(failure, "descriptor_target", length < 0 ? errno : 0); return Replacement::Unrelated; }
    const std::string_view path(target, static_cast<size_t>(length));
    if (!matches(path, profile)) { failed(failure, "unrelated_source", 0); return Replacement::Unrelated; }
    auto real = path == "/proc/cpuinfo" ? read_cpuinfo(fd, failure) : std::optional<std::string>("");
    if (!real) return Replacement::Failed;
    auto replacement = contents(path, profile, *real);
    if (!replacement) { failed(failure, "source_format", 0); return Replacement::Failed; }
    return materialize(fd, flags, *replacement, failure, private_directory) ? Replacement::Replaced : Replacement::Failed;
}
}

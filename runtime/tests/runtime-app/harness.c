#define _GNU_SOURCE
#include <jni.h>
#include <android/log.h>
#include <dlfcn.h>
#include <pthread.h>
#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <unistd.h>

static char cpu_before[65536], version_before[8192];
static int cpu_before_fd = -1;
static int version_before_ok, version_before_error;
static int cpu_backend;
static long cores_before, pages_before;
static int read_text(int fd, char* bytes, size_t capacity) {
    size_t used = 0;
    while (used + 1 < capacity) {
        ssize_t count = read(fd, bytes + used, capacity - used - 1);
        if (count < 0 && errno == EINTR) continue;
        if (count < 0) return 0;
        if (count == 0) { bytes[used] = 0; return 1; }
        used += (size_t)count;
    }
    return 0;
}
static int file_text(const char* path, char* bytes, size_t capacity, int raw) {
    int fd = raw ? (int)syscall(SYS_openat, AT_FDCWD, path, O_RDONLY | O_CLOEXEC, 0) : open(path, O_RDONLY | O_CLOEXEC);
    if (fd < 0) return 0;
    int result = read_text(fd, bytes, capacity); close(fd); return result;
}
static void cpu_baseline(void) {
    cores_before = sysconf(_SC_NPROCESSORS_ONLN); pages_before = sysconf(_SC_PAGESIZE);
    cpu_before_fd = open("/proc/cpuinfo", O_RDONLY | O_CLOEXEC);
    if (cpu_before_fd < 0 || !read_text(cpu_before_fd, cpu_before, sizeof(cpu_before)) || lseek(cpu_before_fd, 0, SEEK_SET) != 0) cpu_before[0] = 0;
    version_before_ok = file_text("/proc/version", version_before, sizeof(version_before), 0);
    version_before_error = errno;
}
JNIEXPORT jint JNICALL Java_io_github_liligit1815_devicefaker_runtimeprobe_MainActivity_cpuChecks(
    JNIEnv* env, jclass type, jboolean enabled) {
    (void)env; (void)type;
    int bits = 0; char text[65536], raw[65536];
    if (cpu_before[0] && cores_before > 0) bits |= 1;
    if (sysconf(_SC_NPROCESSORS_ONLN) == (enabled ? 3 : cores_before)) bits |= 2;
    if (sysconf(_SC_PAGESIZE) == pages_before) bits |= 4;
    if (cpu_before_fd >= 0) {
        if (read_text(cpu_before_fd, text, sizeof(text)) && strcmp(text, cpu_before) == 0) bits |= 8;
        close(cpu_before_fd); cpu_before_fd = -1;
    }
    if (file_text("/proc/cpuinfo", raw, sizeof(raw), 1) && strcmp(raw, cpu_before) == 0) bits |= 16;
    int version_after_ok = file_text("/proc/version", text, sizeof(text), 0);
    int version_after_error = errno;
    if (version_before_ok ? version_after_ok && strcmp(text, version_before) == 0
        : !version_after_ok && version_after_error == version_before_error) bits |= 32;
    int fd = open("/proc/cpuinfo", O_RDONLY | O_CLOEXEC);
    if (fd < 0) return bits;
    if ((fcntl(fd, F_GETFL) & O_ACCMODE) == O_RDONLY && (fcntl(fd, F_GETFD) & FD_CLOEXEC)) bits |= 64;
    if (read_text(fd, text, sizeof(text))) {
        unsigned processors = 0;
        for (char* at = text; *at; at++) if ((at == text || at[-1] == '\n') && strncmp(at, "processor\t:", 11) == 0) processors++;
        if (enabled ? processors == 3 && strstr(text, "DF Test CPU") && strstr(text, "DF Test SoC") : strcmp(text, cpu_before) == 0) bits |= 128;
        char head[7], offset[7];
        if (lseek(fd, 0, SEEK_SET) == 0 && read(fd, head, sizeof(head)) == sizeof(head)
            && pread(fd, offset, sizeof(offset), 0) == sizeof(offset) && memcmp(head, offset, sizeof(head)) == 0
            && lseek(fd, 0, SEEK_CUR) == sizeof(head)) bits |= 256;
    }
    struct stat metadata = {0};
    if (fstat(fd, &metadata) == 0 && (metadata.st_mode & 0111) == 0) bits |= 512;
    const int seals = F_SEAL_WRITE | F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL;
    const int actual_seals = enabled ? fcntl(fd, F_GET_SEALS) : 0;
    if (!enabled) bits |= 1024;
    else if (actual_seals >= 0 && (actual_seals & seals) == seals) { bits |= 1024; cpu_backend = 1; }
    else if (S_ISREG(metadata.st_mode) && (metadata.st_mode & 0777) == 0400 && metadata.st_nlink == 0 && metadata.st_uid == getuid()) {
        bits |= 1024; cpu_backend = 2;
    }
    if (write(fd, "x", 1) == -1 && errno == EBADF) bits |= 2048;
    close(fd);
    return bits;
}
JNIEXPORT jint JNICALL Java_io_github_liligit1815_devicefaker_runtimeprobe_MainActivity_cpuBackend(JNIEnv* env, jclass type) {
    (void)env; (void)type; return cpu_backend;
}

typedef int (*prepare_fn)(JNIEnv*, const uint8_t*, size_t);
typedef int (*install_fn)(JNIEnv*, jstring, int);
typedef int (*storage_fn)(const char*);
static FILE* output;
static size_t written;
static pthread_mutex_t log_lock = PTHREAD_MUTEX_INITIALIZER;
static void logger(const struct __android_log_message* message) {
    const char* tag = message->tag ? message->tag : "";
    const char* text = message->message ? message->message : "";
    if (strncmp(tag, "DeviceFaker", 11) != 0 && strcmp(tag, "LSPlant") != 0 && strcmp(tag, "JNIHelper") != 0
        && strncmp(text, "hiddenapi:", 10) != 0) return;
    pthread_mutex_lock(&log_lock);
    if (output && written < 256 * 1024) {
        int count = fprintf(output, "%s: %s\n", tag, text);
        if (count > 0) written += (size_t)count;
        fflush(output);
    }
    pthread_mutex_unlock(&log_lock);
}
struct request { JavaVM* vm; prepare_fn prepare; uint8_t* dex; size_t length; int status; };
static void* prepare_attached(void* data) {
    struct request* request = data;
    JNIEnv* env = NULL;
    if ((*request->vm)->AttachCurrentThread(request->vm, &env, NULL) != JNI_OK) { request->status = -902; return NULL; }
    request->status = request->prepare(env, request->dex, request->length);
    if ((*env)->ExceptionCheck(env)) { (*env)->ExceptionClear(env); request->status = -903; }
    (*request->vm)->DetachCurrentThread(request->vm);
    return NULL;
}
JNIEXPORT jintArray JNICALL Java_io_github_liligit1815_devicefaker_runtimeprobe_MainActivity_runNative(
    JNIEnv* env, jclass type, jbyteArray dex, jstring profile, jint sdk, jstring path, jboolean attached) {
    (void)type;
    cpu_baseline();
    jint values[2] = {-900, -900};
    const char* log_path = (*env)->GetStringUTFChars(env, path, NULL);
    if (!log_path) return NULL;
    char* app_directory = strdup(log_path);
    if (app_directory) { char* slash = strrchr(app_directory, '/'); if (slash) *slash = 0; }
    output = fopen(log_path, "w");
    (*env)->ReleaseStringUTFChars(env, path, log_path);
    __android_log_set_logger(logger);
    __android_log_set_minimum_priority(ANDROID_LOG_VERBOSE);
    void* library = dlopen("libdf_runtime.so", RTLD_NOW | RTLD_NOLOAD);
    prepare_fn prepare = library ? (prepare_fn)dlsym(library, "df_runtime_prepare") : NULL;
    install_fn install = library ? (install_fn)dlsym(library, "df_runtime_install") : NULL;
    storage_fn storage = library ? (storage_fn)dlsym(library, "df_runtime_set_app_data_dir") : NULL;
    jsize length = (*env)->GetArrayLength(env, dex);
    uint8_t* bytes = malloc((size_t)length);
    if (prepare && install && storage && app_directory && storage(app_directory) == 0 && bytes) {
        (*env)->GetByteArrayRegion(env, dex, 0, length, (jbyte*)bytes);
        if (!(*env)->ExceptionCheck(env)) {
            if (attached) {
                struct request request = {.prepare = prepare, .dex = bytes, .length = (size_t)length, .status = -901};
                (*env)->GetJavaVM(env, &request.vm);
                pthread_t worker;
                if (pthread_create(&worker, NULL, prepare_attached, &request) == 0) { pthread_join(worker, NULL); values[0] = request.status; }
            } else values[0] = prepare(env, bytes, (size_t)length);
            if (values[0] == 0) values[1] = install(env, profile, sdk);
        }
    }
    if ((*env)->ExceptionCheck(env)) { (*env)->ExceptionClear(env); values[1] = -904; }
    free(bytes);
    free(app_directory);
    // Product code and installed hooks stay loaded until this dedicated app exits.
    jintArray result = (*env)->NewIntArray(env, 2);
    if (result) (*env)->SetIntArrayRegion(env, result, 0, 2, values);
    return result;
}

#include "platform_reflection.h"
#include <atomic>
#include <cerrno>
#include <new>
#include <pthread.h>
#include <time.h>
#ifdef DF_RUNTIME_PROBE
#include <unistd.h>
#endif

namespace df::reflection {
namespace {
JavaVM* vm = nullptr;
jmethodID enumerate[3] = {};
jmethodID class_loader = nullptr;
jobject platform_loader = nullptr;
std::atomic<unsigned> active{0};
std::atomic<bool> timed_out{false};
#ifdef DF_RUNTIME_PROBE
std::atomic<bool> probe_blocked{false}, probe_failure{false};
#endif

struct Request {
    pthread_mutex_t mutex = PTHREAD_MUTEX_INITIALIZER;
    pthread_cond_t condition;
    jobject type = nullptr, result = nullptr;
    jthrowable error = nullptr;
    int kind = 0;
    bool condition_ready = false, done = false, abandoned = false, failed = false;
};

void dispose(JNIEnv* env, Request* request) {
    if (request->type) env->DeleteGlobalRef(request->type);
    if (request->result) env->DeleteGlobalRef(request->result);
    if (request->error) env->DeleteGlobalRef(request->error);
    if (request->condition_ready) pthread_cond_destroy(&request->condition);
    pthread_mutex_destroy(&request->mutex);
    delete request;
}

void* worker(void* data) {
    auto* request = static_cast<Request*>(data);
    JNIEnv* env = nullptr;
    bool attached = vm->AttachCurrentThreadAsDaemon(&env, nullptr) == JNI_OK;
    if (attached) {
        // This native thread has no application Java caller frames. Only
        // boot-class metadata is resolved here; no app class loaders execute.
        jobject result = nullptr;
#ifdef DF_RUNTIME_PROBE
        while (probe_blocked.load()) usleep(1000);
        if (probe_failure.exchange(false)) {
            auto failure = env->FindClass("java/lang/NoSuchMethodError");
            if (failure) { env->ThrowNew(failure, "synthetic metadata failure"); env->DeleteLocalRef(failure); }
        } else
#endif
        result = env->CallObjectMethod(request->type, enumerate[request->kind]);
        if (env->ExceptionCheck()) {
            auto error = env->ExceptionOccurred(); env->ExceptionClear();
            request->error = static_cast<jthrowable>(env->NewGlobalRef(error));
            env->DeleteLocalRef(error);
            request->failed = true;
        } else if (result) {
            request->result = env->NewGlobalRef(result);
            env->DeleteLocalRef(result);
        }
        if (env->ExceptionCheck()) { env->ExceptionClear(); request->failed = true; }
        if (!request->result) request->failed = true;
    } else request->failed = true;
    pthread_mutex_lock(&request->mutex);
    request->done = true;
    bool abandoned = request->abandoned;
    pthread_cond_signal(&request->condition);
    pthread_mutex_unlock(&request->mutex);
    // After publishing completion the caller owns the request. An abandoned
    // request is owned by this worker instead, so no stack data outlives a wait.
    if (abandoned && attached) dispose(env, request);
    // Attach failure combined with an expired wait can retain one global class
    // reference until process exit. A timeout permanently closes this backend.
    if (attached) vm->DetachCurrentThread();
    active.fetch_sub(1);
    return nullptr;
}

jobjectArray unavailable(JNIEnv* env, const char* message) {
    auto type = env->FindClass("java/lang/ReflectiveOperationException");
    if (type) { env->ThrowNew(type, message); env->DeleteLocalRef(type); }
    return nullptr;
}

jobjectArray members(JNIEnv* env, jclass, jclass type, jint kind) {
    if (!type || kind < 0 || kind > 2 || !vm || timed_out.load()) return unavailable(env, "Platform metadata unavailable");
    auto loader = env->CallObjectMethod(type, class_loader);
    if (env->ExceptionCheck()) return nullptr;
    bool platform = env->IsSameObject(loader, platform_loader);
    if (loader) env->DeleteLocalRef(loader);
    if (!platform) return unavailable(env, "Only boot-class metadata is accepted");
    if (active.fetch_add(1) >= 8) { active.fetch_sub(1); return unavailable(env, "Platform metadata worker capacity reached"); }
    auto* request = new (std::nothrow) Request;
    if (!request) { active.fetch_sub(1); return unavailable(env, "Platform metadata allocation failed"); }
    request->type = env->NewGlobalRef(type);
    request->kind = kind;
    if (!request->type) { dispose(env, request); active.fetch_sub(1); return nullptr; }
    // A monotonic deadline prevents a blocked lookup from indefinitely holding
    // application startup. Subsequent lookups fail closed after any timeout.
    pthread_condattr_t attributes;
    if (pthread_condattr_init(&attributes) != 0) { dispose(env, request); active.fetch_sub(1); return unavailable(env, "Platform metadata wait unavailable"); }
    bool condition_ready = pthread_condattr_setclock(&attributes, CLOCK_MONOTONIC) == 0
        && pthread_cond_init(&request->condition, &attributes) == 0;
    pthread_condattr_destroy(&attributes);
    request->condition_ready = condition_ready;
    if (!condition_ready) { dispose(env, request); active.fetch_sub(1); return unavailable(env, "Platform metadata clock unavailable"); }
    timespec deadline{};
    if (clock_gettime(CLOCK_MONOTONIC, &deadline) != 0) { dispose(env, request); active.fetch_sub(1); return unavailable(env, "Platform metadata deadline unavailable"); }
    deadline.tv_sec += 5;
    pthread_attr_t thread_attributes;
    if (pthread_attr_init(&thread_attributes) != 0) { dispose(env, request); active.fetch_sub(1); return unavailable(env, "Platform metadata thread attributes unavailable"); }
    if (pthread_attr_setdetachstate(&thread_attributes, PTHREAD_CREATE_DETACHED) != 0) {
        pthread_attr_destroy(&thread_attributes); dispose(env, request); active.fetch_sub(1); return unavailable(env, "Platform metadata thread mode unavailable");
    }
    pthread_t thread;
    int created = pthread_create(&thread, &thread_attributes, worker, request);
    pthread_attr_destroy(&thread_attributes);
    if (created != 0) { dispose(env, request); active.fetch_sub(1); return unavailable(env, "Platform metadata thread unavailable"); }
    pthread_mutex_lock(&request->mutex);
    while (!request->done) {
        int result = pthread_cond_timedwait(&request->condition, &request->mutex, &deadline);
        if (result != 0 && !request->done) {
            request->abandoned = true; timed_out.store(true);
            pthread_mutex_unlock(&request->mutex);
            return unavailable(env, "Platform metadata lookup timed out");
        }
    }
    pthread_mutex_unlock(&request->mutex);
    auto result = static_cast<jobjectArray>(env->NewLocalRef(request->result));
    if (request->error && !env->ExceptionCheck()) env->Throw(request->error);
    else if (request->failed && !env->ExceptionCheck()) unavailable(env, "Platform metadata lookup failed");
    dispose(env, request);
    return result;
}
}

#ifdef DF_RUNTIME_PROBE
jint probe_control(JNIEnv*, jclass, jint command) {
    switch (command) {
        case 1: probe_blocked.store(true); break;
        case 2: probe_blocked.store(false); break;
        case 3: probe_failure.store(true); break;
        case 4: return timed_out.load() ? 1 : 0;
        default: break;
    }
    return static_cast<jint>(active.load());
}
#endif

bool prepare(JNIEnv* env, jclass bridge) {
    if (env->GetJavaVM(&vm) != JNI_OK) return false;
    auto type = env->FindClass("java/lang/Class");
    if (!type) return false;
    enumerate[0] = env->GetMethodID(type, "getDeclaredMethods", "()[Ljava/lang/reflect/Method;");
    enumerate[1] = env->GetMethodID(type, "getDeclaredFields", "()[Ljava/lang/reflect/Field;");
    enumerate[2] = env->GetMethodID(type, "getDeclaredConstructors", "()[Ljava/lang/reflect/Constructor;");
    class_loader = env->GetMethodID(type, "getClassLoader", "()Ljava/lang/ClassLoader;");
    env->DeleteLocalRef(type);
    if (env->ExceptionCheck() || !enumerate[0] || !enumerate[1] || !enumerate[2] || !class_loader) return false;
    auto build = env->FindClass("android/os/Build");
    if (!build) return false;
    auto loader = env->CallObjectMethod(build, class_loader);
    env->DeleteLocalRef(build);
    if (env->ExceptionCheck()) return false;
    if (loader) { platform_loader = env->NewGlobalRef(loader); env->DeleteLocalRef(loader); if (!platform_loader) return false; }
    JNINativeMethod method{const_cast<char*>("members"), const_cast<char*>("(Ljava/lang/Class;I)[Ljava/lang/Object;"), reinterpret_cast<void*>(members)};
    return env->RegisterNatives(bridge, &method, 1) == JNI_OK && !env->ExceptionCheck();
}
}

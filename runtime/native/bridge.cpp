#include <jni.h>
#include <android/log.h>
#include <dobby.h>
#include <cstdint>
#include <cstring>
#include <vector>
#include "elf_symbols.h"
#include "lsplant.hpp"
#include "gpu_hooks.h"
#include "cpu_hooks.h"
#include "network_hooks.h"
#include "platform_reflection.h"
#ifdef DF_RUNTIME_PROBE
#include "tests/gpu_probe.h"
#include "tests/cpu_probe.h"
#include "tests/network_probe.h"
#include <cstdlib>
#endif

namespace {
constexpr char kTag[] = "DeviceFakerRuntime";
constexpr char kBootstrap[] = "io.github.liligit1815.devicefaker.runtime.RuntimeBootstrap";
constexpr char kBridge[] = "io.github.liligit1815.devicefaker.runtime.HookBridge";
std::vector<uint8_t> dex_storage;
jclass bootstrap = nullptr;
jobject loader = nullptr;
jmethodID install_method = nullptr;
bool prepared = false;
ElfSymbols art_symbols;

bool check(JNIEnv* env, const char* stage) {
    if (!env->ExceptionCheck()) return true;
    // Log the failing operation, never identifiers or the profile JSON.
    __android_log_print(ANDROID_LOG_ERROR, kTag, "JNI failure: %s", stage);
    env->ExceptionClear();
    return false;
}

jclass load_class(JNIEnv* env, jobject class_loader, jmethodID method, const char* name) {
    jstring value = env->NewStringUTF(name); // these class names are ASCII
    if (!value || !check(env, "class name")) return nullptr;
    auto result = static_cast<jclass>(env->CallObjectMethod(class_loader, method, value));
    env->DeleteLocalRef(value);
    return check(env, name) ? result : nullptr;
}

jobject hook(JNIEnv* env, jclass, jobject target, jobject callback_owner, jobject callback) {
    if (!prepared || !target || !callback_owner || !callback) return nullptr;
    return lsplant::Hook(env, target, callback_owner, callback);
}

jboolean unhook(JNIEnv* env, jclass, jobject target) {
    return prepared && target && lsplant::UnHook(env, target);
}

jboolean deoptimize(JNIEnv* env, jclass, jobject target) {
    return prepared && target && lsplant::Deoptimize(env, target);
}

void* inline_hook(void* target, void* replacement) {
    dobby_dummy_func_t backup = nullptr;
    return DobbyHook(target, reinterpret_cast<dobby_dummy_func_t>(replacement), &backup) == 0
        ? reinterpret_cast<void*>(backup) : nullptr;
}
}

// Called before property/Build changes, while real platform version and root
// file access are still available. All state is in the forked app, not zygote.
extern "C" __attribute__((visibility("default")))
int df_runtime_prepare(JNIEnv* env, const uint8_t* dex, size_t length) {
    if (!env || env->ExceptionCheck()) return -1; // preserve caller exceptions
    if (prepared) return 0;
    if (!dex || length < 8 || length > 8 * 1024 * 1024 || memcmp(dex, "dex\n", 4)) return -2;
    if (env->PushLocalFrame(32) != JNI_OK) { check(env, "local frame"); return -3; }
    auto fail = [&](int code) {
        check(env, "prepare");
        env->PopLocalFrame(nullptr);
        return code;
    };
    dex_storage.assign(dex, dex + length);
    auto buffer = env->NewDirectByteBuffer(dex_storage.data(), dex_storage.size());
    auto class_loader_type = env->FindClass("java/lang/ClassLoader");
    if (!buffer || !class_loader_type || !check(env, "loader types")) return fail(-4);
    auto system_loader = env->GetStaticMethodID(class_loader_type, "getSystemClassLoader", "()Ljava/lang/ClassLoader;");
    auto load = env->GetMethodID(class_loader_type, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;");
    if (!system_loader || !load || !check(env, "loader methods")) return fail(-5);
    auto parent = env->CallStaticObjectMethod(class_loader_type, system_loader);
    if (!parent || !check(env, "system loader")) return fail(-6);
    auto dex_loader_type = env->FindClass("dalvik/system/InMemoryDexClassLoader");
    if (!dex_loader_type || !check(env, "dex loader")) return fail(-7);
    auto ctor = env->GetMethodID(dex_loader_type, "<init>", "(Ljava/nio/ByteBuffer;Ljava/lang/ClassLoader;)V");
    if (!ctor || !check(env, "dex constructor")) return fail(-8);
    auto local_loader = env->NewObject(dex_loader_type, ctor, buffer, parent);
    if (!local_loader || !check(env, "dex instance")) return fail(-9);
    auto local_bootstrap = load_class(env, local_loader, load, kBootstrap);
    if (!local_bootstrap) return fail(-10);
    auto bridge = load_class(env, local_loader, load, kBridge);
    if (!bridge) return fail(-11);
    JNINativeMethod methods[] = {
        {const_cast<char*>("nativeHook"), const_cast<char*>("(Ljava/lang/reflect/Method;Ljava/lang/Object;Ljava/lang/reflect/Method;)Ljava/lang/reflect/Method;"), reinterpret_cast<void*>(hook)},
        {const_cast<char*>("nativeUnhook"), const_cast<char*>("(Ljava/lang/reflect/Method;)Z"), reinterpret_cast<void*>(unhook)},
        {const_cast<char*>("nativeDeoptimize"), const_cast<char*>("(Ljava/lang/reflect/Method;)Z"), reinterpret_cast<void*>(deoptimize)},
    };
    if (env->RegisterNatives(bridge, methods, 3) != JNI_OK || !check(env, "register bridge")) return fail(-12);
    auto native_views = load_class(env, local_loader, load, "io.github.liligit1815.devicefaker.runtime.NativeViews");
    if (!native_views) return fail(-17);
    JNINativeMethod view_methods[] = {
        {const_cast<char*>("configureGpu"), const_cast<char*>("([B[B[B[Ljava/lang/String;I)I"), reinterpret_cast<void*>(df::gpu::configure_jni)},
        {const_cast<char*>("configureCpu"), const_cast<char*>("([B[BI)I"), reinterpret_cast<void*>(df::cpu::configure_jni)},
        {const_cast<char*>("configureNetwork"), const_cast<char*>("([B[B)I"), reinterpret_cast<void*>(df::network::configure_jni)},
    };
    if (env->RegisterNatives(native_views, view_methods, 3) != JNI_OK || !check(env, "register native views")) return fail(-18);
    auto reflection = load_class(env, local_loader, load, "io.github.liligit1815.devicefaker.runtime.PlatformReflection");
    if (!reflection || !df::reflection::prepare(env, reflection) || !check(env, "platform reflection")) return fail(-19);
    install_method = env->GetStaticMethodID(local_bootstrap, "install", "(Ljava/lang/String;I)Ljava/lang/String;");
    if (!install_method || !check(env, "install method")) return fail(-13);
    loader = env->NewGlobalRef(local_loader);
    bootstrap = static_cast<jclass>(env->NewGlobalRef(local_bootstrap));
    if (!loader || !bootstrap || !check(env, "global references")) return fail(-14);

    if (!df::cpu::prepare()) __android_log_print(ANDROID_LOG_WARN, kTag, "CPU libc query group unavailable");
    if (!df::network::prepare()) __android_log_print(ANDROID_LOG_WARN, kTag, "Network libc query group unavailable");
    if (!art_symbols.load_art()) return fail(-15);
    lsplant::InitInfo info{};
    info.inline_hooker = inline_hook;
    info.inline_unhooker = [](void* target) { return DobbyDestroy(target) == 0; };
    info.art_symbol_resolver = [](std::string_view name) {
        void* symbol = art_symbols.find(name);
#ifdef DF_RUNTIME_PROBE
        if (!symbol) fprintf(stderr, "ART exact symbol missing: %.*s\n", static_cast<int>(name.size()), name.data());
#endif
        return symbol;
    };
    info.art_symbol_prefix_resolver = [](std::string_view name) {
        void* symbol = art_symbols.find(name, true);
#ifdef DF_RUNTIME_PROBE
        if (!symbol) fprintf(stderr, "ART prefix symbol missing: %.*s\n", static_cast<int>(name.size()), name.data());
#endif
        return symbol;
    };
    prepared = lsplant::Init(env, info);
    if (!prepared || !check(env, "ART initialize")) return fail(-16);
    env->PopLocalFrame(nullptr);
    __android_log_print(ANDROID_LOG_INFO, kTag, "Standalone ART backend initialized");
    return 0;
}

// A JSON jstring is created by Rust's UTF-16-aware JNI API, not NewStringUTF.
extern "C" __attribute__((visibility("default")))
int df_runtime_set_app_data_dir(const char* path) {
    return df::cpu::set_app_data_directory(path) ? 0 : -1;
}

static char registration_report[2049] = {};
extern "C" __attribute__((visibility("default")))
const char* df_runtime_report() { return registration_report; }

extern "C" __attribute__((visibility("default")))
int df_runtime_install(JNIEnv* env, jstring json, int real_sdk) {
    if (!prepared || !env || env->ExceptionCheck() || !json) return -1;
    auto report = static_cast<jstring>(env->CallStaticObjectMethod(bootstrap, install_method, json, real_sdk));
    if (!check(env, "install") || !report) return -2;
    const char* text = env->GetStringUTFChars(report, nullptr);
    if (!text || !check(env, "report")) { env->DeleteLocalRef(report); return -3; }
    snprintf(registration_report, sizeof(registration_report), "%s", text);
    __android_log_print(ANDROID_LOG_INFO, kTag, "%s", text);
    env->ReleaseStringUTFChars(report, text);
    env->DeleteLocalRef(report);
    return 0;
}

#ifdef DF_RUNTIME_PROBE
extern "C" JNIEXPORT jstring JNICALL
Java_io_github_liligit1815_devicefaker_runtime_StandaloneProbe_run(
    JNIEnv* env, jclass, jbyteArray bytes, jstring profile) {
    // Some OEM firmwares disable logd output. Capture only this test process;
    // do not change device-wide logging properties or buffers.
    __android_log_set_logger([](const __android_log_message* message) {
        fprintf(stderr, "%s: %s\n", message->tag, message->message);
    });
    __android_log_set_minimum_priority(ANDROID_LOG_VERBOSE);
    jsize size = env->GetArrayLength(bytes);
    std::vector<uint8_t> data(size);
    env->GetByteArrayRegion(bytes, 0, size, reinterpret_cast<jbyte*>(data.data()));
    if (!check(env, "probe DEX")) return env->NewStringUTF("probe DEX error");
    int status = df_runtime_prepare(env, data.data(), data.size());
    if (status != 0) {
        char message[64];
        snprintf(message, sizeof(message), "prepare=%d", status);
        return env->NewStringUTF(message);
    }
    const char* cpu_mode = getenv("DF_CPU_PROBE_MODE");
    if (cpu_mode) prepare_cpu_probe();
    const char* network_mode = getenv("DF_NETWORK_PROBE_MODE");
    if (network_mode) prepare_network_probe();
    {
        auto type = env->FindClass("java/lang/ClassLoader");
        auto method = env->GetMethodID(type, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;");
        auto test = load_class(env, loader, method, "io.github.liligit1815.devicefaker.runtime.TelephonySelfTest");
        if (!test || !check(env, "telephony preparation class")) return env->NewStringUTF("telephony test class missing");
        auto prepare = env->GetStaticMethodID(test, "prepare", "()V");
        if (!prepare || !check(env, "telephony preparation method")) return env->NewStringUTF("telephony preparation missing");
        env->CallStaticVoidMethod(test, prepare);
        if (env->ExceptionCheck()) env->ExceptionDescribe(); // Synthetic fixture failures only; no profile values.
        if (!check(env, "telephony preparation")) return env->NewStringUTF("telephony preparation failed");
    }
    {
        auto type = env->FindClass("java/lang/ClassLoader");
        auto method = env->GetMethodID(type, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;");
        auto test = load_class(env, loader, method, "io.github.liligit1815.devicefaker.runtime.AndroidIdSelfTest");
        if (!test || !check(env, "Android ID preparation class")) return env->NewStringUTF("Android ID test class missing");
        auto prepare = env->GetStaticMethodID(test, "prepare", "()V");
        if (!prepare || !check(env, "Android ID preparation method")) return env->NewStringUTF("Android ID preparation missing");
        env->CallStaticVoidMethod(test, prepare);
        if (env->ExceptionCheck()) env->ExceptionDescribe();
        if (!check(env, "Android ID preparation")) return env->NewStringUTF("Android ID preparation failed");
    }
    if (getenv("DF_SUBSCRIPTION_PROBE_MODE")) {
        auto type = env->FindClass("java/lang/ClassLoader");
        auto method = env->GetMethodID(type, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;");
        auto test = load_class(env, loader, method, "io.github.liligit1815.devicefaker.runtime.SubscriptionSelfTest");
        if (!test || !check(env, "subscription preparation class")) return env->NewStringUTF("subscription test class missing");
        auto prepare = env->GetStaticMethodID(test, "prepare", "()V");
        if (!prepare || !check(env, "subscription preparation method")) return env->NewStringUTF("subscription preparation missing");
        env->CallStaticVoidMethod(test, prepare);
        if (!check(env, "subscription preparation")) return env->NewStringUTF("subscription preparation failed");
    }
    auto version_type = env->FindClass("android/os/Build$VERSION");
    if (!version_type || !check(env, "probe SDK class")) return env->NewStringUTF("probe SDK class missing");
    auto sdk_field = env->GetStaticFieldID(version_type, "SDK_INT", "I");
    if (!sdk_field || !check(env, "probe SDK field")) return env->NewStringUTF("probe SDK field missing");
    int real_sdk = env->GetStaticIntField(version_type, sdk_field);
    if (!check(env, "probe SDK read")) return env->NewStringUTF("probe SDK read failed");
    if (df_runtime_install(env, profile, real_sdk) != 0) { if (cpu_mode) finish_cpu_probe(); return env->NewStringUTF("install failed"); }
    if (network_mode) {
        auto report = run_network_probe(network_mode);
        fprintf(stderr, "%s\n", report.c_str());
        if (!report.starts_with("PASS ")) return env->NewStringUTF(report.c_str());
    }
    if (cpu_mode) {
        auto cpu_report = run_cpu_probe(cpu_mode);
        fprintf(stderr, "%s\n", cpu_report.c_str());
        if (!cpu_report.starts_with("PASS ")) return env->NewStringUTF(cpu_report.c_str());
    }
    std::string gpu_report;
    if (const char* mode = getenv("DF_GPU_PROBE_MODE")) {
        gpu_report = begin_gpu_probe(mode);
        if (!gpu_report.starts_with("PASS ")) return env->NewStringUTF(gpu_report.c_str());
        fprintf(stderr, "%s\n", gpu_report.c_str());
    }
    auto type = env->FindClass("java/lang/ClassLoader");
    auto method = env->GetMethodID(type, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;");
    auto reflection_test = load_class(env, loader, method, "io.github.liligit1815.devicefaker.runtime.PlatformReflectionSelfTest");
    if (!reflection_test || !check(env, "reflection test class")) return env->NewStringUTF("reflection test class missing");
    JNINativeMethod reflection_control{const_cast<char*>("control"), const_cast<char*>("(I)I"), reinterpret_cast<void*>(df::reflection::probe_control)};
    if (env->RegisterNatives(reflection_test, &reflection_control, 1) != JNI_OK || !check(env, "reflection test control")) return env->NewStringUTF("reflection test control missing");
    auto test = load_class(env, loader, method, "io.github.liligit1815.devicefaker.runtime.RuntimeSelfTest");
    if (!test) { end_gpu_probe(); return env->NewStringUTF("test class missing"); }
    auto run = env->GetStaticMethodID(test, "run", "()Ljava/lang/String;");
    if (!run || !check(env, "test entry")) { end_gpu_probe(); return env->NewStringUTF("test entry missing"); }
    auto result = static_cast<jstring>(env->CallStaticObjectMethod(test, run));
    if (!gpu_report.empty()) end_gpu_probe();
    if (env->ExceptionCheck()) {
        env->ExceptionDescribe();
        env->ExceptionClear();
        return env->NewStringUTF("self test failed (see stderr)");
    }
    if (gpu_report.empty()) return result;
    const char* art_report = env->GetStringUTFChars(result, nullptr);
    if (!art_report) return nullptr;
    std::string combined = std::string(art_report) + "; " + gpu_report;
    env->ReleaseStringUTFChars(result, art_report);
    return env->NewStringUTF(combined.c_str());
}
#endif

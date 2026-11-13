#include "gpu_hooks.h"
#include <EGL/egl.h>
#include <GLES3/gl3.h>
#include <dlfcn.h>
#include <dobby.h>
#include <atomic>
#include <map>
#include <memory>
#include <mutex>
#include <sched.h>

namespace df::gpu {
namespace {
using String = const GLubyte* (*)(GLenum);
using Stringi = const GLubyte* (*)(GLenum, GLuint);
using Integer = void (*)(GLenum, GLint*);
using Integer64 = void (*)(GLenum, GLint64*);
using Float = void (*)(GLenum, GLfloat*);
using Boolean = void (*)(GLenum, GLboolean*);
using Proc = __eglMustCastToProperFunctionPointerType (*)(const char*);
using Current = EGLContext (*)();
std::map<void*, dobby_dummy_func_t> installed_slots;
template<class F> struct Slot {
    std::atomic<F> original{nullptr};
    F get() const {
        // Dobby publishes the relocated entry before patching, then returns.
        // No GL calls are made by the installing thread between those steps.
        F value;
        while (!(value = original.load(std::memory_order_acquire))) sched_yield();
        return value;
    }
    bool install(void* target, F replacement) {
        if (!target) return false;
        if (auto existing = installed_slots.find(target); existing != installed_slots.end()) {
            original.store(reinterpret_cast<F>(existing->second), std::memory_order_release);
            return true;
        }
        dobby_dummy_func_t backup = nullptr;
        if (DobbyHook(target, reinterpret_cast<dobby_dummy_func_t>(replacement), &backup) != 0 || !backup) return false;
        original.store(reinterpret_cast<F>(backup), std::memory_order_release);
        installed_slots.emplace(target, backup);
        return true;
    }
};
struct Api {
    Slot<String> string;
    Slot<Stringi> indexed;
    Slot<Integer> integer;
    Slot<Integer64> integer64;
    Slot<Float> floating;
    Slot<Boolean> boolean;
};
Api apis[3]; // GLES 1, 2 and 3 public libraries may have distinct stubs.
Slot<Proc> proc;
Current current = nullptr;
std::atomic<bool> enabled{false};
std::mutex install_mutex, cache_mutex;
bool attempted = false;
Profile profile;
// Key by actual capabilities, not EGLContext handles (which are reused after
// destruction). Entries own all returned bytes until process exit, max 32 views.
std::map<std::string, std::unique_ptr<const View>> views;

bool active() {
    return enabled.load(std::memory_order_acquire) && current && current() != EGL_NO_CONTEXT;
}

const View* view(String original) {
    if (!active() || profile.mode == Mode::Preserve) return nullptr;
    const auto* version = original(GL_VERSION);
    const auto* extensions = original(GL_EXTENSIONS);
    if (!version || !extensions) return nullptr;
    std::string key(reinterpret_cast<const char*>(version));
    key += '\n';
    key += reinterpret_cast<const char*>(extensions);
    if (key.size() > 256 * 1024) return nullptr;
    std::lock_guard lock(cache_mutex);
    auto found = views.find(key);
    if (found != views.end()) return found->second.get();
    if (views.size() >= 32) return nullptr; // retain all previously returned pointers
    auto item = std::make_unique<const View>(build_view(profile,
        reinterpret_cast<const char*>(version), reinterpret_cast<const char*>(extensions)));
    const View* result = item.get();
    views.emplace(std::move(key), std::move(item));
    return result;
}

const GLubyte* string_result(String original, GLenum name) {
    const GLubyte* real = original(name);
    if (!real || !active()) return real; // retain invalid enum / no-context behavior
    if (name == GL_VENDOR && profile.vendor) return reinterpret_cast<const GLubyte*>(profile.vendor->c_str());
    if (name == GL_RENDERER && profile.renderer) return reinterpret_cast<const GLubyte*>(profile.renderer->c_str());
    if (name != GL_VERSION && name != GL_EXTENSIONS && name != GL_SHADING_LANGUAGE_VERSION) return real;
    const auto* v = view(original);
    if (!v) return real;
    if (name == GL_VERSION && v->version) return reinterpret_cast<const GLubyte*>(v->version->c_str());
    if (name == GL_SHADING_LANGUAGE_VERSION && v->shading_language) return reinterpret_cast<const GLubyte*>(v->shading_language->c_str());
    if (name == GL_EXTENSIONS && v->extensions) return reinterpret_cast<const GLubyte*>(v->extensions_joined.c_str());
    return real;
}
template<int N> const GLubyte* get_string(GLenum name) { return string_result(apis[N].string.get(), name); }

bool supports_index(String original) {
    const auto* raw = original(GL_VERSION);
    auto version = raw ? parse_version(reinterpret_cast<const char*>(raw)) : std::nullopt;
    return version && version->major >= 3;
}

template<int N> const GLubyte* get_string_index(GLenum name, GLuint index) {
    auto original = apis[N].indexed.get();
    if (!active() || name != GL_EXTENSIONS || !supports_index(apis[N].string.get())) return original(name, index);
    const auto* v = view(apis[N].string.get());
    if (!v || !v->extensions) return original(name, index);
    if (index >= v->extensions->size()) {
        // Ask the driver to raise its own INVALID_VALUE without consuming any
        // existing error. Use the first invalid REAL index: UINT_MAX can pass
        // a signed vendor bounds check and crash inside glGetStringi.
        // Never call glGetError inside a hook.
        GLint real_count = 0;
        apis[N].integer.get()(GL_NUM_EXTENSIONS, &real_count);
        return original(GL_EXTENSIONS, real_count > 0 ? static_cast<GLuint>(real_count) : 0);
    }
    return reinterpret_cast<const GLubyte*>((*v->extensions)[index].c_str());
}

std::optional<GLint> number(GLenum name, String original) {
    if (!active() || (name != GL_NUM_EXTENSIONS && name != GL_MAJOR_VERSION && name != GL_MINOR_VERSION) || !supports_index(original)) return {};
    const auto* v = view(original);
    if (!v) return {};
    if (name == GL_NUM_EXTENSIONS && v->extensions) return static_cast<GLint>(v->extensions->size());
    if (v->numeric_version) return name == GL_MAJOR_VERSION ? v->numeric_version->major :
        name == GL_MINOR_VERSION ? std::optional<GLint>(v->numeric_version->minor) : std::nullopt;
    return {};
}
template<int N> void get_integer(GLenum name, GLint* out) {
    apis[N].integer.get()(name, out);
    if (out) if (auto value = number(name, apis[N].string.get())) *out = *value;
}
template<int N> void get_integer64(GLenum name, GLint64* out) {
    apis[N].integer64.get()(name, out);
    if (out) if (auto value = number(name, apis[N].string.get())) *out = *value;
}
template<int N> void get_float(GLenum name, GLfloat* out) {
    apis[N].floating.get()(name, out);
    if (out) if (auto value = number(name, apis[N].string.get())) *out = static_cast<GLfloat>(*value);
}
template<int N> void get_boolean(GLenum name, GLboolean* out) {
    apis[N].boolean.get()(name, out);
    if (out) if (auto value = number(name, apis[N].string.get())) *out = *value ? GL_TRUE : GL_FALSE;
}
__eglMustCastToProperFunctionPointerType get_proc(const char* name) {
    auto real = proc.get()(name);
    if (!real || !name || !enabled.load(std::memory_order_acquire)) return real;
    const std::string_view symbol(name);
#define DF_GPU_PROC(symbol_name, replacement) if (symbol == symbol_name) return reinterpret_cast<__eglMustCastToProperFunctionPointerType>(replacement)
    DF_GPU_PROC("glGetString", get_string<1>);
    DF_GPU_PROC("glGetStringi", get_string_index<1>);
    DF_GPU_PROC("glGetIntegerv", get_integer<1>);
    DF_GPU_PROC("glGetInteger64v", get_integer64<1>);
    DF_GPU_PROC("glGetFloatv", get_float<1>);
    DF_GPU_PROC("glGetBooleanv", get_boolean<1>);
#undef DF_GPU_PROC
    return real;
}

bool bytes(JNIEnv* env, jbyteArray input, std::optional<std::string>& output) {
    if (!input) return true;
    jsize size = env->GetArrayLength(input);
    if (size < 0 || size > 4096) return false;
    output.emplace(size, '\0');
    env->GetByteArrayRegion(input, 0, size, reinterpret_cast<jbyte*>(output->data()));
    return !env->ExceptionCheck();
}
template<int N> bool install_api(void* library) {
    return apis[N].string.install(dlsym(library, "glGetString"), get_string<N>) &&
        apis[N].indexed.install(dlsym(library, "glGetStringi"), get_string_index<N>) &&
        apis[N].integer.install(dlsym(library, "glGetIntegerv"), get_integer<N>) &&
        apis[N].integer64.install(dlsym(library, "glGetInteger64v"), get_integer64<N>) &&
        apis[N].floating.install(dlsym(library, "glGetFloatv"), get_float<N>) &&
        apis[N].boolean.install(dlsym(library, "glGetBooleanv"), get_boolean<N>);
}
}

int configure(Profile p) {
    std::lock_guard lock(install_mutex);
    if (attempted || !valid_profile(p)) return -1;
    attempted = true;
    profile = std::move(p);
    // Public Android stubs remain resident and dispatch to a later-loaded real
    // driver. No vendor library needs to be guessed or forcibly preloaded.
    void* egl = dlopen("libEGL.so", RTLD_NOW | RTLD_LOCAL);
    void* es2 = dlopen("libGLESv2.so", RTLD_NOW | RTLD_LOCAL);
    void* es1 = dlopen("libGLESv1_CM.so", RTLD_NOW | RTLD_LOCAL);
    void* es3 = dlopen("libGLESv3.so", RTLD_NOW | RTLD_LOCAL);
    if (!egl || !es2 || !es1 || !es3) return -2;
    current = reinterpret_cast<Current>(dlsym(egl, "eglGetCurrentContext"));
    if (!current) return -3;
    if (!install_api<1>(es2) || !install_api<2>(es3) ||
        !apis[0].string.install(dlsym(es1, "glGetString"), get_string<0>) ||
        // libandroid_runtime resolves common GLES symbols from GLESv1 on some
        // ROMs even for GLES20/GLES30 Java calls; all public stubs use current TLS.
        !apis[0].integer.install(dlsym(es1, "glGetIntegerv"), get_integer<0>) ||
        !apis[0].floating.install(dlsym(es1, "glGetFloatv"), get_float<0>) ||
        !apis[0].boolean.install(dlsym(es1, "glGetBooleanv"), get_boolean<0>) ||
        !proc.install(dlsym(egl, "eglGetProcAddress"), get_proc)) return -4;
    enabled.store(true, std::memory_order_release);
    return 0;
}

#ifdef DF_RUNTIME_PROBE
const unsigned char* original_string(unsigned int name) {
    return enabled.load(std::memory_order_acquire) ? apis[1].string.get()(name) : nullptr;
}
#endif

jint configure_jni(JNIEnv* env, jclass, jbyteArray vendor, jbyteArray renderer,
                   jbyteArray version, jobjectArray extensions, jint mode) {
    Profile p;
    p.mode = static_cast<Mode>(mode);
    if (!bytes(env, vendor, p.vendor) || !bytes(env, renderer, p.renderer) || !bytes(env, version, p.version)) return -10;
    if (extensions) {
        jsize count = env->GetArrayLength(extensions);
        if (count > 512) return -10;
        p.extensions.emplace();
        for (jsize i = 0; i < count; ++i) {
            auto item = static_cast<jstring>(env->GetObjectArrayElement(extensions, i));
            if (!item || env->ExceptionCheck()) return -10;
            const char* raw = env->GetStringUTFChars(item, nullptr); // extension names must be ASCII
            if (!raw || env->ExceptionCheck()) { env->DeleteLocalRef(item); return -10; }
            p.extensions->emplace_back(raw);
            env->ReleaseStringUTFChars(item, raw);
            env->DeleteLocalRef(item);
        }
    }
    return configure(std::move(p));
}
}

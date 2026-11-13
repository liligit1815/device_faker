#include "gpu_probe.h"
#include "../gpu_profile.h"
#include <EGL/egl.h>
#include <GLES3/gl3.h>
#include <atomic>
#include <cmath>
#include <cstring>
#include <dlfcn.h>
#include <string_view>
#include <thread>
#include <vector>

namespace df::gpu { const unsigned char* original_string(unsigned int name); }
namespace {
EGLDisplay display = EGL_NO_DISPLAY;
EGLSurface surface = EGL_NO_SURFACE;
EGLContext context = EGL_NO_CONTEXT;
EGLConfig config;
int checks = 0;
const EGLint surface_attributes[] = {EGL_WIDTH, 4, EGL_HEIGHT, 4, EGL_NONE};
const EGLint context_attributes[] = {EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE};
bool text(const GLubyte* value, const char* expected) { return value && !strcmp(reinterpret_cast<const char*>(value), expected); }
std::string failure(const char* reason) { end_gpu_probe(); return std::string("FAIL GPU: ") + reason; }
bool draw_triangle() {
    const char* vertex = "#version 300 es\nconst vec2 p[3]=vec2[3](vec2(-1.,-1.),vec2(3.,-1.),vec2(-1.,3.));void main(){gl_Position=vec4(p[gl_VertexID],0.,1.);}";
    const char* fragment = "#version 300 es\nprecision mediump float;out vec4 color;void main(){color=vec4(0.2,0.4,0.6,1.);}";
    GLuint vs = glCreateShader(GL_VERTEX_SHADER), fs = glCreateShader(GL_FRAGMENT_SHADER);
    glShaderSource(vs, 1, &vertex, nullptr); glCompileShader(vs);
    glShaderSource(fs, 1, &fragment, nullptr); glCompileShader(fs);
    GLint v = 0, f = 0, linked = 0;
    glGetShaderiv(vs, GL_COMPILE_STATUS, &v); glGetShaderiv(fs, GL_COMPILE_STATUS, &f);
    GLuint program = glCreateProgram();
    glAttachShader(program, vs); glAttachShader(program, fs); glLinkProgram(program);
    glGetProgramiv(program, GL_LINK_STATUS, &linked);
    glViewport(0, 0, 4, 4); glClearColor(1, 0, 0, 1); glClear(GL_COLOR_BUFFER_BIT);
    glUseProgram(program); glDrawArrays(GL_TRIANGLES, 0, 3);
    unsigned char pixel[4]{};
    glReadPixels(1, 1, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, pixel);
    glUseProgram(0); glDeleteProgram(program); glDeleteShader(vs); glDeleteShader(fs);
    return v && f && linked && std::abs(int(pixel[0]) - 51) <= 1 &&
        std::abs(int(pixel[1]) - 102) <= 1 && std::abs(int(pixel[2]) - 153) <= 1 && pixel[3] == 255 && glGetError() == GL_NO_ERROR;
}
}

void end_gpu_probe() {
    if (display != EGL_NO_DISPLAY) {
        eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
        if (context != EGL_NO_CONTEXT) eglDestroyContext(display, context);
        if (surface != EGL_NO_SURFACE) eglDestroySurface(display, surface);
        eglTerminate(display);
    }
    display = EGL_NO_DISPLAY; context = EGL_NO_CONTEXT; surface = EGL_NO_SURFACE;
}

std::string begin_gpu_probe(const char* mode) {
#define CHECK(condition, message) do { if (!(condition)) return failure(message); ++checks; } while (false)
    const bool preserve = std::string_view(mode) == "preserve";
    CHECK(glGetString(GL_VENDOR) == df::gpu::original_string(GL_VENDOR), "no-context behavior");
    display = eglGetDisplay(EGL_DEFAULT_DISPLAY);
    CHECK(display != EGL_NO_DISPLAY, "eglGetDisplay");
    CHECK(eglInitialize(display, nullptr, nullptr), "eglInitialize");
    EGLint config_count = 0;
    const EGLint config_attributes[] = {EGL_SURFACE_TYPE, EGL_PBUFFER_BIT, EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
        EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8, EGL_NONE};
    CHECK(eglChooseConfig(display, config_attributes, &config, 1, &config_count) && config_count, "ES3 pbuffer config");
    surface = eglCreatePbufferSurface(display, config, surface_attributes);
    context = eglCreateContext(display, config, EGL_NO_CONTEXT, context_attributes);
    CHECK(surface != EGL_NO_SURFACE && context != EGL_NO_CONTEXT, "offscreen context");
    CHECK(eglMakeCurrent(display, surface, surface, context), "make current");
    CHECK(text(glGetString(GL_VENDOR), "DF Test Vendor"), "native vendor");
    CHECK(text(glGetString(GL_RENDERER), "DF Test Renderer"), "native renderer");
    const char* real_version = reinterpret_cast<const char*>(df::gpu::original_string(GL_VERSION));
    const char* real_shading = reinterpret_cast<const char*>(df::gpu::original_string(GL_SHADING_LANGUAGE_VERSION));
    CHECK(real_version && real_shading, "original version strings");
    CHECK(text(glGetString(GL_VERSION), preserve ? real_version : "OpenGL ES 3.0 DeviceFaker"), "native version");
    CHECK(text(glGetString(GL_SHADING_LANGUAGE_VERSION), preserve ? real_shading : "OpenGL ES GLSL ES 3.00"), "shading language version");
    const auto expected_version = preserve ? df::gpu::parse_version(real_version) : std::optional(df::gpu::Version{3, 0});
    GLint major = 0, minor = -1;
    glGetIntegerv(GL_MAJOR_VERSION, &major); glGetIntegerv(GL_MINOR_VERSION, &minor);
    CHECK(expected_version && major == expected_version->major && minor == expected_version->minor, "numeric version");
    CHECK(glGetError() == GL_NO_ERROR, "version queries set error");
    const char* real_extensions = reinterpret_cast<const char*>(df::gpu::original_string(GL_EXTENSIONS));
    CHECK(real_extensions, "original extension list");
    std::vector<std::string> expected;
    const bool experimental = std::string_view(mode) == "experimental";
    const std::string real_set = std::string(" ") + real_extensions + " ";
    if (experimental || real_set.find(" GL_OES_EGL_image ") != std::string::npos) expected.emplace_back("GL_OES_EGL_image");
    if (experimental) expected.emplace_back("GL_DF_TEST_nonexistent");
    if (preserve) {
        expected.clear();
        std::string_view remaining(real_extensions);
        while (!remaining.empty()) {
            auto space = remaining.find(' ');
            if (space != 0) expected.emplace_back(remaining.substr(0, space));
            if (space == std::string_view::npos) break;
            remaining.remove_prefix(space + 1);
        }
    }
    GLint count = -1; GLint64 wide = -1; GLfloat floating = -1; GLboolean boolean = 2;
    glGetIntegerv(GL_NUM_EXTENSIONS, &count); glGetInteger64v(GL_NUM_EXTENSIONS, &wide);
    glGetFloatv(GL_NUM_EXTENSIONS, &floating); glGetBooleanv(GL_NUM_EXTENSIONS, &boolean);
    CHECK(count == static_cast<int>(expected.size()) && wide == count && floating == count && boolean == (count ? GL_TRUE : GL_FALSE), "numeric extension count views");
    std::string joined;
    for (GLuint index = 0; index < expected.size(); ++index) {
        CHECK(text(glGetStringi(GL_EXTENSIONS, index), expected[index].c_str()), "indexed extension string");
        if (!joined.empty()) joined += ' ';
        joined += expected[index];
    }
    // Some real drivers append a space. Preserve mode must keep those bytes.
    const char* expected_text = preserve ? real_extensions : joined.c_str();
    CHECK(text(glGetString(GL_EXTENSIONS), expected_text), "legacy/indexed consistency");
    CHECK(glGetStringi(GL_EXTENSIONS, expected.size()) == nullptr && glGetError() == GL_INVALID_VALUE, "filtered index bounds/error");
    // Preserve mode deliberately leaves driver index handling untouched.
    if (!preserve) CHECK(glGetStringi(GL_EXTENSIONS, 0xffffffffU) == nullptr && glGetError() == GL_INVALID_VALUE, "maximum index bounds/error");
    CHECK(glGetString(0xffffffff) == nullptr && glGetError() == GL_INVALID_ENUM, "invalid enum passthrough");
    glEnable(0xffffffff);
    CHECK(text(glGetString(GL_VENDOR), "DF Test Vendor") && glGetError() == GL_INVALID_ENUM, "preserve existing error");
    using String = const GLubyte* (*)(GLenum);
    using Stringi = const GLubyte* (*)(GLenum, GLuint);
    auto proc_string = reinterpret_cast<String>(eglGetProcAddress("glGetString"));
    auto proc_index = reinterpret_cast<Stringi>(eglGetProcAddress("glGetStringi"));
    CHECK(proc_string && text(proc_string(GL_RENDERER), "DF Test Renderer"), "EGL proc-address path");
    CHECK(proc_index && proc_index(GL_EXTENSIONS, expected.size()) == nullptr && glGetError() == GL_INVALID_VALUE, "EGL proc-address indexed bounds");
    void* es2 = dlopen("libGLESv2.so", RTLD_NOW | RTLD_LOCAL);
    auto direct = reinterpret_cast<String>(dlsym(es2, "glGetString"));
    CHECK(direct && text(direct(GL_VENDOR), "DF Test Vendor"), "late dlsym path");
    void* es1 = dlopen("libGLESv1_CM.so", RTLD_NOW | RTLD_LOCAL);
    auto alternate_count = reinterpret_cast<void (*)(GLenum, GLint*)>(dlsym(es1, "glGetIntegerv"));
    GLint common_count = -1;
    if (alternate_count) alternate_count(GL_NUM_EXTENSIONS, &common_count);
    CHECK(alternate_count && common_count == count, "GLES1 common numeric entry under ES3 context");
    CHECK(draw_triangle(), "real shader compilation/draw/readback");
    const GLubyte* retained = glGetString(GL_EXTENSIONS);
    std::atomic<int> thread_failures{0};
    std::vector<std::thread> threads;
    for (int worker = 0; worker < 4; ++worker) threads.emplace_back([&] {
        for (int iteration = 0; iteration < 12; ++iteration) {
            EGLSurface s = eglCreatePbufferSurface(display, config, surface_attributes);
            EGLContext c = eglCreateContext(display, config, EGL_NO_CONTEXT, context_attributes);
            if (s == EGL_NO_SURFACE || c == EGL_NO_CONTEXT || !eglMakeCurrent(display, s, s, c) ||
                !text(glGetString(GL_VENDOR), "DF Test Vendor") || !text(glGetString(GL_EXTENSIONS), expected_text)) ++thread_failures;
            eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
            if (c != EGL_NO_CONTEXT) eglDestroyContext(display, c);
            if (s != EGL_NO_SURFACE) eglDestroySurface(display, s);
        }
        eglReleaseThread();
    });
    for (auto& thread : threads) thread.join();
    CHECK(thread_failures.load() == 0, "48 parallel context lifecycles");
    CHECK(text(retained, expected_text), "returned string lifetime across contexts");
    CHECK(eglGetCurrentContext() == context && draw_triangle(), "original context remains usable");
    // Leave the main context current for Java GLES checks; caller tears it down.
    return "PASS " + std::to_string(checks) + " native GPU checks (48 context lifecycles)";
#undef CHECK
}

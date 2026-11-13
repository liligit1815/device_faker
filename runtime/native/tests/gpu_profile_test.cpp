#include "../gpu_profile.h"
#include <cassert>
using namespace df::gpu;
int main() {
    Profile preserve;
    preserve.vendor = "Test";
    assert(valid_profile(preserve));
    assert(!build_view(preserve, "OpenGL ES 3.2", "GL_ONE").extensions);
    Profile filtered;
    filtered.mode = Mode::Filter;
    filtered.version = "OpenGL ES 3.0 Test";
    filtered.extensions = std::vector<std::string>{"GL_B", "GL_NONEXISTENT", "GL_A"};
    assert(valid_profile(filtered));
    auto subset = build_view(filtered, "OpenGL ES 3.2 Real", "GL_A GL_B GL_C");
    assert(subset.version == filtered.version);
    assert(subset.shading_language == "OpenGL ES GLSL ES 3.00");
    assert((subset.numeric_version == Version{3, 0}));
    assert(subset.extensions_joined == "GL_B GL_A");
    assert(subset.extensions->size() == 2);
    auto incompatible = build_view(filtered, "OpenGL ES 2.0", "GL_A");
    assert(!incompatible.version && !incompatible.numeric_version);
    assert(incompatible.extensions_joined == "GL_A");
    assert(!build_view(filtered, "Unknown backend", "GL_A").extensions);
    auto experimental = filtered;
    experimental.mode = Mode::Experimental;
    auto replacement = build_view(experimental, "OpenGL ES 2.0", "GL_A");
    assert(replacement.version == filtered.version);
    assert(replacement.extensions_joined == "GL_B GL_NONEXISTENT GL_A");
    filtered.extensions = std::vector<std::string>{};
    auto empty = build_view(filtered, "OpenGL ES 3.2", "GL_A");
    assert(empty.extensions && empty.extensions->empty() && empty.extensions_joined.empty());
    for (auto value : {"", "OpenGL ES 3.20", "OpenGL ES 2.1", "OpenGL ES 4.0", "OpenGL ES 3.2.", "OpenGL ES 3.2.foo"})
        assert(!parse_version(value));
    assert((parse_version("OpenGL ES-CM 1.1") == Version{1, 1}));
    assert((parse_version("OpenGL ES 3.2.123 Vendor") == Version{3, 2}));
    filtered.extensions = std::vector<std::string>{"GL_A", "GL_A"};
    assert(!valid_profile(filtered));
}

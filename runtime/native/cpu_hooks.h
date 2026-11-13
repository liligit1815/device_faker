#pragma once
#include <jni.h>
namespace df::cpu {
// Resolve libc internals before specialization; an unsupported libc disables
// this group without preventing unrelated ART/GPU hooks from working.
bool prepare();
// Save the Zygisk-supplied application directory; open it only after specialize.
bool set_app_data_directory(const char* path);
jint configure_jni(JNIEnv*, jclass, jbyteArray name, jbyteArray hardware, jint cores);
}

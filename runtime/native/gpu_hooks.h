#pragma once
#include <jni.h>
#include "gpu_profile.h"
namespace df::gpu {
// Single immutable profile per process. Returns zero only if all required
// public GLES/EGL entry points were installed; partial installs pass through.
int configure(Profile profile);
jint configure_jni(JNIEnv* env, jclass, jbyteArray vendor, jbyteArray renderer,
                   jbyteArray version, jobjectArray extensions, jint mode);
}

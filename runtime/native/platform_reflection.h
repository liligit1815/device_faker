#pragma once
#include <jni.h>

namespace df::reflection {
bool prepare(JNIEnv* env, jclass bridge);
#ifdef DF_RUNTIME_PROBE
jint probe_control(JNIEnv* env, jclass type, jint command);
#endif
}

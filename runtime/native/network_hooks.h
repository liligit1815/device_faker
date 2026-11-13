#pragma once
#include <jni.h>
namespace df::network {
bool prepare();
jint configure_jni(JNIEnv*, jclass, jbyteArray mac, jbyteArray ipv4);
}

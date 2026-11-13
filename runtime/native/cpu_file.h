#pragma once
#include "cpu_profile.h"
namespace df::cpu {
enum class Replacement { Unrelated, Replaced, Failed };
struct Failure { const char* stage = "none"; int error = 0; };
// Caller already opened the real path, preserving kernel permission/flag checks.
// A failed replacement leaves that FD intact at its original offset.
// private_directory >= 0 selects an unnamed app-owned file instead of memfd.
Replacement replace_opened_file(int fd, int flags, const Profile& profile, Failure* failure = nullptr, int private_directory = -1);
}

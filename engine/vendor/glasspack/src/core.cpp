// The upstream core as it is, with names for the few GCC and Clang builtins
// it uses that Microsoft's compiler does not have.
#if defined(_MSC_VER) && !defined(__clang__)
#include <math.h>
#include <string.h>
#define __builtin_fabsf fabsf
#define __builtin_sqrtf sqrtf
#define __builtin_memset memset
#define __attribute__(x)
#endif
#include "../core/engine.cpp"

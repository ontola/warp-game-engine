// Names and bounds of the numbers in a spec, from the lists in engine.h.
#pragma once
#include "engine.h"
namespace {
constexpr int MaxCylinders = 12;
#define ENGINE_NAME(name, unit, low, high, note) name,
#define ENGINE_LOW(name, unit, low, high, note) float(low),
#define ENGINE_HIGH(name, unit, low, high, note) float(high),
enum Field { ENGINE_FIELDS(ENGINE_NAME) FieldCount };
enum Row { ENGINE_ROWS(ENGINE_NAME) RowCount };
constexpr float fieldLow[] = {ENGINE_FIELDS(ENGINE_LOW)}, fieldHigh[] = {ENGINE_FIELDS(ENGINE_HIGH)};
constexpr float rowLow[] = {ENGINE_ROWS(ENGINE_LOW)}, rowHigh[] = {ENGINE_ROWS(ENGINE_HIGH)};
#undef ENGINE_NAME
#undef ENGINE_LOW
#undef ENGINE_HIGH

template <class T> bool within(const T *x, const T *low, const T *high, int count) { // false for NaN
    for (int i = 0; i < count; i++)
        if (!(x[i] >= low[i] && x[i] <= high[i])) return false;
    return true;
}
inline bool valid(const float *spec, int count) {
    if (!spec || count < 2 + FieldCount || spec[0] != ENGINE_VERSION) return false;
    if (!(spec[1] >= 1 && spec[1] <= MaxCylinders) || spec[1] != int(spec[1])) return false;
    const int cylinders = int(spec[1]);
    if (count != 2 + FieldCount + cylinders * RowCount || !within(spec + 2, fieldLow, fieldHigh, FieldCount)) return false;
    for (int i = 0; i < cylinders; i++)
        if (!within(spec + 2 + FieldCount + i * RowCount, rowLow, rowHigh, RowCount)) return false;
    return true;
}
} // namespace

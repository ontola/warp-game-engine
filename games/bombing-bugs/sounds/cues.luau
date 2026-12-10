-- Bombing Bugs' little cues, from the Godot game's pickup_sound.gd: a
-- jingle per power-up (pickup_KIND), so every pickup is recognisable by
-- ear, the soft plop of laying a bomb, the remote's click and the curse.
-- Each note glides from one pitch to the next with a quick attack and a
-- gentle tail: chirpy, never clicky.


sound("pickup_capacity", function()
  length(0.230)
  local out = nil
  local n = tri(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 523, f1 = 523, a = 0.000, d = 0.07, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.000, d = 0.07, g = 0.584 })
  out = if out then out + n else n
  local n = tri(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 784, f1 = 784, a = 0.070, d = 0.11, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.070, d = 0.11, g = 0.584 })
  out = if out then out + n else n
  return out
end)

sound("pickup_range", function()
  length(0.290)
  local out = nil
  local n = sine(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 330, f1 = 1240, a = 0.000, d = 0.24, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.000, d = 0.24, g = 0.584 })
  out = if out then out + n else n
  return out
end)

sound("pickup_speed", function()
  length(0.245)
  local out = nil
  local n = tri(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 784, f1 = 784, a = 0.000, d = 0.035, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.000, d = 0.035, g = 0.584 })
  out = if out then out + n else n
  local n = tri(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 988, f1 = 988, a = 0.035, d = 0.035, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.035, d = 0.035, g = 0.584 })
  out = if out then out + n else n
  local n = tri(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 1175, f1 = 1175, a = 0.070, d = 0.035, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.070, d = 0.035, g = 0.584 })
  out = if out then out + n else n
  local n = tri(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 1568, f1 = 1568, a = 0.105, d = 0.09, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.105, d = 0.09, g = 0.584 })
  out = if out then out + n else n
  return out
end)

sound("pickup_kick", function()
  length(0.270)
  local out = nil
  local n = sine(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 110, f1 = 60, a = 0.000, d = 0.06, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.000, d = 0.06, g = 0.584 })
  out = if out then out + n else n
  local n = sine(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 300, f1 = 620, a = 0.060, d = 0.16, v = 0.04 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.060, d = 0.16, g = 0.584 })
  out = if out then out + n else n
  return out
end)

sound("pickup_ghost", function()
  length(0.470)
  local out = nil
  local n = sine(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 880, f1 = 420, a = 0.000, d = 0.42, v = 0.035 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.000, d = 0.42, g = 0.584 })
  out = if out then out + n else n
  return out
end)

sound("pickup_mega", function()
  length(0.490)
  local out = nil
  local n = square(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 523, f1 = 523, a = 0.000, d = 0.06, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.000, d = 0.06, g = 0.321 })
  out = if out then out + n else n
  local n = square(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 659, f1 = 659, a = 0.060, d = 0.06, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.060, d = 0.06, g = 0.321 })
  out = if out then out + n else n
  local n = square(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 784, f1 = 784, a = 0.120, d = 0.06, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.120, d = 0.06, g = 0.321 })
  out = if out then out + n else n
  local n = square(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 1047, f1 = 1047, a = 0.180, d = 0.26, v = 0.012 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.180, d = 0.26, g = 0.321 })
  out = if out then out + n else n
  return out
end)

sound("pickup_remote", function()
  length(0.270)
  local out = nil
  local n = square(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 1320, f1 = 1320, a = 0.000, d = 0.05, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.000, d = 0.05, g = 0.321 })
  out = if out then out + n else n
  local n = square(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 1320, f1 = 1320, a = 0.090, d = 0.05, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.090, d = 0.05, g = 0.321 })
  out = if out then out + n else n
  local n = square(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 1760, f1 = 1760, a = 0.140, d = 0.08, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.140, d = 0.08, g = 0.321 })
  out = if out then out + n else n
  return out
end)

sound("pickup_pierce", function()
  length(0.250)
  local out = nil
  local n = saw(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 2200, f1 = 700, a = 0.000, d = 0.2, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.000, d = 0.2, g = 0.350 })
  out = if out then out + n else n
  return out
end)

sound("pickup_square", function()
  length(0.285)
  local out = nil
  local n = square(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 440, f1 = 440, a = 0.000, d = 0.045, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.000, d = 0.045, g = 0.321 })
  out = if out then out + n else n
  local n = square(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 554, f1 = 554, a = 0.045, d = 0.045, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.045, d = 0.045, g = 0.321 })
  out = if out then out + n else n
  local n = square(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 659, f1 = 659, a = 0.090, d = 0.045, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.090, d = 0.045, g = 0.321 })
  out = if out then out + n else n
  local n = square(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 880, f1 = 880, a = 0.135, d = 0.1, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.135, d = 0.1, g = 0.321 })
  out = if out then out + n else n
  return out
end)

sound("pickup_line", function()
  length(0.290)
  local out = nil
  local n = tri(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 700, f1 = 700, a = 0.000, d = 0.05, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.000, d = 0.05, g = 0.584 })
  out = if out then out + n else n
  local n = tri(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 700, f1 = 700, a = 0.075, d = 0.05, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.075, d = 0.05, g = 0.584 })
  out = if out then out + n else n
  local n = tri(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 940, f1 = 940, a = 0.150, d = 0.09, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.150, d = 0.09, g = 0.584 })
  out = if out then out + n else n
  return out
end)

sound("pickup_skull", function()
  length(0.700)
  local out = nil
  local n = saw(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 392, f1 = 392, a = 0.000, d = 0.11, v = 0.02 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.000, d = 0.11, g = 0.350 })
  out = if out then out + n else n
  local n = saw(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 370, f1 = 370, a = 0.110, d = 0.11, v = 0.02 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.110, d = 0.11, g = 0.350 })
  out = if out then out + n else n
  local n = saw(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 349, f1 = 349, a = 0.220, d = 0.11, v = 0.02 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.220, d = 0.11, g = 0.350 })
  out = if out then out + n else n
  local n = saw(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 311, f1 = 280, a = 0.330, d = 0.32, v = 0.03 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.330, d = 0.32, g = 0.350 })
  out = if out then out + n else n
  return out
end)

sound("lay", function()
  length(0.230)
  local out = nil
  local n = sine(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 300, f1 = 150, a = 0.000, d = 0.09, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.000, d = 0.09, g = 0.234 })
  out = if out then out + n else n
  local n = sine(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 210, f1 = 120, a = 0.110, d = 0.07, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.110, d = 0.07, g = 0.146 })
  out = if out then out + n else n
  return out
end)

sound("detonate", function()
  length(0.130)
  local out = nil
  local n = square(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 1500, f1 = 1500, a = 0.000, d = 0.03, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.000, d = 0.03, g = 0.321 })
  out = if out then out + n else n
  local n = sine(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 220, f1 = 120, a = 0.030, d = 0.05, v = 0 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.030, d = 0.05, g = 0.584 })
  out = if out then out + n else n
  return out
end)

sound("cursed", function()
  length(0.310)
  local out = nil
  local n = saw(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 330, f1 = 330, a = 0.000, d = 0.08, v = 0.02 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.000, d = 0.08, g = 0.350 })
  out = if out then out + n else n
  local n = saw(expr("(f0 + (f1 - f0) * clamp((t - a) / d, 0, 1)) * (1 + v * sin(tau * 7 * t))", { f0 = 294, f1 = 260, a = 0.080, d = 0.18, v = 0.03 })) * expr("clamp((t - a) * 400, 0, 1) * max(1 - (t - a) / d, 0) ^ 1.6 * g", { a = 0.080, d = 0.18, g = 0.350 })
  out = if out then out + n else n
  return out
end)

-- A bug caught in a blast: a low thump (main.gd's "out" blip).
sound("out", function()
  length(0.13)
  return sine(expr("80 * (1 - 0.3 * t / 0.13)")) * expr("min(t * 100, 1) * max(1 - t / 0.13, 0) ^ 3 * 0.45")
end)

-- A kicked bomb sets off sliding.
sound("kick", function()
  length(0.13)
  return sine(expr("220 * (1 - 0.3 * t / 0.13)")) * expr("min(t * 100, 1) * max(1 - t / 0.13, 0) ^ 3 * 0.45")
end)

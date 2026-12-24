-- Hexstead's sounds, all synthesised: wooden dice clattering onto the
-- beach, the pop of goods arriving in a village, a hammer knock for a new
-- building, rolling thunder, fireworks and a short fanfare for the winner.

sound("dice", function()
  length(1.9)
  -- Knocks at the bounces: the throw lands at 0.85 s, hops and settles.
  local out = nil
  for _, at in { 0.86, 0.9, 1.12, 1.18, 1.36, 1.42, 1.55, 1.62 } do
    local k = after(at, modal(noise() * decay(0.004, 1), 620 * rand(0.85, 1.2), 1, { { 1, 0.05, 1 }, { 2.3, 0.03, 0.5 }, { 3.9, 0.02, 0.3 } }))
    out = if out then out + k else k
  end
  return out * 0.5
end)

sound("pop", function()
  length(0.3)
  local f = rand(0.9, 1.15)
  return sine(sweep(500 * f, 1100 * f, 40)) * decay(0.22, 2) * 0.35
end)

sound("build", function()
  length(0.8)
  local out = nil
  for k, at in { 0.0, 0.18, 0.36 } do
    local knock = after(at, modal(noise() * decay(0.006, 1), 180 * rand(0.9, 1.1), 1, { { 1, 0.12, 1 }, { 2.7, 0.06, 0.4 } }))
    out = if out then out + knock else knock
  end
  return out * 0.7
end)

sound("thunder", function()
  length(3.5)
  local crack = highpass(noise(), 1200) * decay(0.25, 3) * 0.8
  local roll = lowpass(noise(), 140) * expr("min(t * 6, 1) * exp(-t * 1.1) * (0.7 + 0.3 * sin(tau * 2.3 * t))", {}) * 3
  return crack + roll
end)

sound("firework", function()
  length(1.6)
  local thump = sine(sweep(160, 50, 30)) * decay(0.3, 2) * 0.6
  local crackle = highpass(noise(), 3000) * expr("max(0, sin(tau * 23 * t)) * exp(-t * 2) * step(0.25, t)", {}) * 0.25
  return thump + crackle
end)

sound("fanfare", function()
  length(2.4)
  local out = nil
  for _, n in { { 0.0, 523, 0.18 }, { 0.2, 659, 0.18 }, { 0.4, 784, 0.18 }, { 0.62, 1047, 1.4 } } do
    local note = after(n[1], (saw(n[2]) * 0.4 + sine(n[2] * 2) * 0.3) * hump(n[3] + 0.1))
    out = if out then out + note else note
  end
  return lowpass(out, 3500) * 0.35
end)

sound("turn", function()
  length(0.5)
  return (sine(784) * after(0, decay(0.2, 2)) + sine(1175) * after(0.12, decay(0.3, 2))) * 0.25
end)

"""Render the original SpaceRacer turbine stems with NumPy. No external samples.
The boost is recorded material: pick-boost.py."""
from pathlib import Path
import wave
import numpy as np

OUT = Path(__file__).resolve().parents[1] / "app" / "sounds"
OUT.mkdir(exist_ok=True)
RATE = 48000
rng = np.random.default_rng(117)
tau = 2*np.pi
t = np.arange(6*RATE)/RATE
freq = np.fft.rfftfreq(len(t), 1/RATE)


def band(center, width):
    """Periodic turbulent pressure around a resonance (unit RMS)."""
    spectrum = np.fft.rfft(rng.normal(size=len(t)))
    spectrum *= np.exp(-0.5*((freq-center)/width)**2)
    spectrum[freq < 29] = 0
    x = np.fft.irfft(spectrum)
    return x / x.std()


def stem(name, x):
    x = np.tanh(x / x.std() * .24)
    with wave.open(str(OUT / (name+".wav")), "wb") as w:
        w.setparams((1, 2, RATE, 0, "NONE", ""))
        w.writeframes((x*31000).astype("<i2").tobytes())


# Two shafts with slightly different blade speeds. Their harmonic clusters
# broaden at high orders, with phase modulation from passing stator vanes.
def rotor(hz, partials):
    drift = .16*np.sin(tau*t*1.5) + .09*np.sin(tau*t*3.5)
    phase = tau*hz*t + drift + .048*np.sin(tau*t*31)
    x = np.zeros_like(t)
    for order, level in partials:
        f = hz*order
        x += level*(np.sin(phase*order + rng.uniform(0,tau))
                    + .45*band(f, 2+f*.009) + .18*band(f, f*.07))
    return x


fan = rotor(82, [(1,.66),(2,.48),(3,.31),(4,.32),(6,.24),(9,.115),(12,.07)])
core = fan + .55*band(87,32) + .35*band(182,61) + .18*band(340,130)
# Beating banks of hot and cold blades, plus a low mechanical growl.
growl = np.tanh(1.7*np.sin(tau*63*t) + .75*np.sin(tau*126*t+.9*np.sin(tau*4*t)))
stem("fan", core * (1+.14*np.sin(tau*7*t)) + .61*growl)
compressor = rotor(191, [(1,.15),(2,.37),(3,.38),(4,.17),(5,.21),(7,.13),(10,.065)])
stem("compressor", compressor + .30*band(520,175) + .13*band(1190,460) + .045*band(3550,1250))

# Hot exhaust rolls with slower pockets of pressure and faster crackle.
buffet = 1+.17*np.sin(tau*t*3.5)+.09*np.sin(tau*t*8)+.065*np.sin(tau*t*13.5)
plume = .85*band(78,39)+.74*band(149,79)+.48*band(335,142)+.28*band(650,330)
jet = np.tanh(plume*.72)*buffet + .106*band(1300,680)+.046*band(3200,1550)
stem("exhaust", jet)

# Blade passage and harmonics from the front compressor stages. Keep the
# lines much narrower than the turbulent bands so they sing through the jet.
def blades(shaft, count, gains):
    phase = tau*shaft*t + .018*np.sin(tau*2*t) + .008*np.sin(tau*5.5*t)
    voice = np.zeros_like(t)
    for k, gain in enumerate(gains, start=1):
        order = count*k
        center = shaft*order
        # The adjacent shaft orders make the characteristic metallic buzz.
        for n, weight in [(0,1),(-1,.29),(1,.31),(-2,.13),(2,.11)]:
            voice += gain*weight*np.sin((order+n)*phase + rng.uniform(0,tau))
        voice += gain*(.37*band(center,12*k)+.21*band(center,55*k))
    return voice


stem("blades", blades(91,13,[.90,.57,.30,.15,.075])
     + blades(97,16,[.57,.29,.15,.07]) + .25*band(2300,850))

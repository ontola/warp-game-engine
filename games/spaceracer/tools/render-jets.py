"""Render the original SpaceRacer turbine stems with NumPy. No external samples."""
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


def stem(name, x, seconds=6, punch=None):
    x = x[:int(RATE*seconds)]
    if seconds < 6:
        x *= np.minimum(1, t[:len(x)]*350)*np.minimum(1, t[:len(x)][::-1]*4)
    x = np.tanh(x / x.std() * .24)
    if punch is not None:
        # Added after the level squeeze above, which would flatten it.
        x = np.tanh(.62*x + punch[:len(x)])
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
stem("afterburner", .88*band(61,23)+.57*band(111,47)+.86*jet
     + .35*rotor(117,[(1,.9),(2,.5),(4,.45),(8,.18)]) + .16*band(2100,980))

# A short compressor intake, then a pressure front and a widening tail.
def sweep(hz):
    return np.sin(tau*np.cumsum(hz)/RATE)


u = np.maximum(0,t-.095)
intake = np.exp(-((t-.072)/.045)**2)
hit = np.minimum(1,u*190)*np.exp(-u*3.8)
shock = sweep(45+121*np.exp(-u*32))
arc = sum(sweep(f*(.57+.43*np.exp(-u*6))+.8*np.sin(tau*7*t)) for f in (410,617,824))
burst = intake*(.24*band(1270,680)+.3*sweep(210+3900*t))
burst += hit*(1.15*shock+.54*band(102,51)+1.4*jet+.135*arc+.23*band(1820,1080))
# Supersonic pressure wave after the intake, followed by a low rumble.
front = np.tanh(2.1*sweep(43+171*np.exp(-u*30))+.58*plume)
wake = np.minimum(1,u*34)*np.exp(-u*2.85)
burst = 1.28*front*hit + .66*burst + wake*(.72*plume+.68*jet+.39*growl)
# Cut the slow start of the intake: the hit lands 45 ms after the button.
# On top of the roar, a kick that drops from 235 Hz to 48 Hz and a short crack.
# Their own noise source keeps the other stems as they were.
burst = np.roll(burst, -int(.05*RATE))
v = np.maximum(0, t-.045)
crack = np.random.default_rng(2012).normal(size=len(t))
crack = np.diff(crack, prepend=0)
punch = 1.25*sweep(48+187*np.exp(-v*36))*np.minimum(1,v*900)*np.exp(-v*10)
punch += .20*crack*np.minimum(1,v*4000)*np.exp(-v*75)
stem("ignition", burst, 1.57, punch)
release = (1-np.exp(-t*45))*np.exp(-t*4.4)
stem("vent", release*(.8*jet+.24*band(1750,700)+.2*sweep(165+420*np.exp(-t*5))
                      +.115*sweep(250+635*np.exp(-t*5))), 1.1)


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

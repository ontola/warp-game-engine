"""SpaceRacer effects. Regenerate on Windows with NumPy and Microsoft Zira Desktop."""
from pathlib import Path
import wave
import numpy as np

OUT = Path(__file__).resolve().parents[1] / "app" / "sounds" / "cues"
OUT.mkdir(exist_ok=True)
SR = 48000
T = np.arange(3 * SR) / SR
rng = np.random.default_rng(815)
freq = np.fft.rfftfreq(len(T), 1 / SR)


def tone(hz):
    return np.sin(2*np.pi*np.cumsum(hz + T*0)/SR)


def noise(center, width):
    x = np.fft.rfft(rng.normal(size=len(T)))
    x *= np.exp(-.5*((freq-center)/width)**2)
    x[freq < 35] = 0
    y = np.fft.irfft(x)
    return y / y.std()


def pulse(decay, attack=.002):
    return np.minimum(T/attack, 1)*np.exp(-T/decay)


def delay(x, seconds):
    n = round(seconds*SR)
    return np.pad(x, (n, 0))[:len(T)]


# A short diffuse hangar response. Keep low frequencies out of the return
# so the next pressure hit retains its shape.
def filtered(x, lo, hi):
    f = np.fft.rfftfreq(len(x),1/SR)
    return np.fft.irfft(np.fft.rfft(x)*(1-np.exp(-(f/lo)**2))*np.exp(-(f/hi)**2),n=len(x))


ir = filtered(rng.normal(size=len(T)),240,4300)*pulse(.194,.036)
ir[:int(.018*SR)] = 0
ir /= np.linalg.norm(ir)


def save(name, seconds, x, room=.21):
    n = len(T)*2
    tail = np.fft.irfft(np.fft.rfft(x,n)*np.fft.rfft(ir,n),n)[:len(T)]
    tail *= np.linalg.norm(x)/max(np.linalg.norm(tail),1e-8)
    x = x + room*tail + .095*delay(filtered(x,350,3800),.081)
    x = x[:round(seconds*SR)]
    x *= np.minimum(T[:len(x)][::-1]/.055, 1)
    x = np.tanh(x*1.52/np.percentile(abs(x),99.93))
    with wave.open(str(OUT / (name+".wav")), "wb") as w:
        w.setparams((1,2,SR,0,"NONE",""))
        w.writeframes((x*29900).astype("<i2").tobytes())


def metal(base, decay):
    return sum(tone(base*r)*pulse(decay/r**.42,.0008)/r**.38
               for r in (1,1.43,2.38,3.91,5.28,7.14))


def mass(base, decay):
    phase = tone(base + 148*np.exp(-T*43)+28*np.exp(-T*8))
    return np.tanh(1.7*phase+.54*noise(base*2,36))*pulse(decay,.003)


def brass(root, length):
    # Detuned, slightly staggered banks of saturated partials.
    x = np.zeros_like(T)
    for shift in (-.009,0,.006):
        phase = np.cumsum(2*np.pi*root*(1+shift-.08*np.exp(-T*18))/SR)
        x += sum(np.sin(phase*k + shift*k*30)*np.exp(-T*k*.12)/k**.75 for k in range(1,13))
    return np.tanh(.55*x)*pulse(length,.065)


snap = noise(2700,1850)*pulse(.016,.0006)
air = noise(850,485)+.48*noise(2400,1130)
roar = noise(107,55)+.65*noise(238,115)+.28*air
latch = snap*.69+metal(331,.085)*.22+mass(89,.064)
# Two contactors, a rising compressor and a staggered pair of ignitions.
shaft = 28+102*(1-np.exp(-np.maximum(T-.14,0)*1.12))
spin = sum(g*tone(k*shaft) for k,g in [(1,.7),(2,.4),(5,.29),(9,.19),(14,.12),(23,.065)])
spin *= np.minimum(1,T/.9)*np.clip((2.96-T)/1.4,0,1)
light = mass(45,.39)+.56*roar*pulse(.38,.035)
save("startup",2.99,.63*latch+delay(.4*latch,.165)+.51*spin+
     delay(light,.59)+delay(.65*light,1.56)+delay(.36*brass(55,.84),.69)
     +.25*air*np.clip((T-2.27)/.65,0,1)**3)

# Windows Zira utterances are rendered once, trimmed to the consonants,
# resampled, saturated and doubled through a narrow radio band.
def voice(word):
    import subprocess
    import tempfile
    with tempfile.TemporaryDirectory() as d:
        path = Path(d)/"word.wav"
        command = f"""Add-Type -AssemblyName System.Speech
$s=[System.Speech.Synthesis.SpeechSynthesizer]::new()
$s.SelectVoice('Microsoft Zira Desktop')
$s.Rate=-2
$s.SetOutputToWaveFile('{str(path).replace("'", "''")}')
$s.Speak('{word}')
$s.Dispose()"""
        subprocess.run(["powershell.exe","-NoProfile","-Command",command],check=True)
        with wave.open(str(path)) as w:
            rate = w.getframerate()
            x = np.frombuffer(w.readframes(w.getnframes()),dtype="<i2").astype(float)
    x /= max(abs(x))
    x = x[max(0,np.where(abs(x)>.008)[0][0]-int(rate*.018)):]
    def layer(speed):
        return np.interp(T*rate*speed,np.arange(len(x)),x,right=0)
    dry = layer(.836)
    radio = filtered(np.tanh(3.4*dry),128,5900)
    return radio*(1+.16*tone(43))+.29*delay(layer(.701),.023)+.13*delay(layer(.99),.011)


for i, word in enumerate(("three","two","one","go")):
    sub = mass(49+i*4,.17)
    key = .11*metal(760+i*115,.096)+.16*snap
    if word=="go":
        save(word,1.18,1.23*voice(word)+.42*key+delay(.78*sub+.23*roar*pulse(.27),.13),.18)
    else:
        save(word,.98,voice(word)+.34*sub+key,.13)

# A rising minor ninth resolving into a broad open fifth.
hit = mass(48,.37)+.19*roar*pulse(.25)+.09*snap
chord = brass(73.42,1.05)+.72*brass(110,1.04)+.54*brass(220,.93)+.37*brass(329.63,.88)
finish = hit+.64*brass(73.42,.28)+delay(.61*brass(130.81,.27),.22)
finish += delay(.73*brass(164.81,.27),.43)+delay(hit+.88*chord,.67)
finish += delay(.16*air*pulse(.57,.15)+.15*metal(880,.78),.72)
save("finish",2.98,finish,.39)
save("lap",.8,.43*brass(146.83,.21)+delay(brass(220,.19),.115)+.19*latch)
save("pickup",.52,.38*latch+.2*metal(586,.13)+delay(.28*metal(878,.18),.072))
save("hit",.25,.84*latch+.26*noise(4100,800)*pulse(.049),.09)
save("land",.64,mass(64,.16)+.31*roar*pulse(.12)+delay(.21*latch,.044))
save("crash",1.58,hit+.49*metal(121,.45)+delay(.68*latch,.068)+delay(.35*metal(347,.37),.19)
     +.38*air*pulse(.45)*np.maximum(0,tone(21-12*np.minimum(T,1))),.32)
save("explosion",1.74,hit+.63*roar*pulse(.37)+delay(.63*mass(53,.52),.084)
     +delay(.19*air*pulse(.43),.13)+delay(.25*latch,.31),.35)

# Separate attack and tail signatures keep overlapping events legible.
save("missile",1.22,.72*latch+delay(.83*mass(58,.21)+(.55*roar+.38*air+
     .27*tone(283+1210*np.exp(-T*4)))*pulse(.33,.041),.099))
save("glidebomb",.93,.48*metal(174,.21)+latch+delay(.61*latch,.073)
     +delay(mass(48,.28)+.34*roar*pulse(.21),.132))
save("rail",1.23,1.2*snap+mass(62,.19)+.65*metal(409,.22)
     +.83*tone(176+4850*np.exp(-T*59))*pulse(.075)
     +delay(.41*noise(1760,140)*pulse(.28),.058),.41)
save("sentry",.67,.56*latch+delay(.45*latch,.135)
     +(.39*noise(510,230)+.47*tone(157+943*T))*pulse(.32,.08))
save("burst",.15,(.56*roar+.29*metal(242,.095)+tone(107+736*np.exp(-T*86)))*pulse(.032)+.54*snap,.085)
save("emp",1.45,mass(53,.41)+.29*snap+(.59*air+tone(82+1040*np.exp(-T*4.8)))*
     pulse(.46)*(.57+.43*np.sign(tone(59*np.exp(-T*2))))+.27*brass(58,.56),.31)
save("warp",1.63,(brass(92,.41)+.45*air*pulse(.38,.25))*.6
     +.44*tone(143+1333*T*T)*pulse(.27,.18)
     +delay(hit+.46*brass(55,.58)+.21*roar*pulse(.42),.43),.49)

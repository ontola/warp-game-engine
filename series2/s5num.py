import numpy as np
from types import SimpleNamespace as N
def map_coordinates(i, c, order=1, cval=0.):
    y, x = c; h, w = i.shape; ok = (x >= 0) & (x < w-1) & (y >= 0) & (y < h-1); x = np.where(ok, x, 0); y = np.where(ok, y, 0); a = x.astype(int); b = y.astype(int); u = x-a; v = y-b
    return np.where(ok, (i[b, a]*(1-u)+i[b, a+1]*u)*(1-v)+(i[b+1, a]*(1-u)+i[b+1, a+1]*u)*v, cval)
def gaussian_filter(i, s):
    r = int(3*s); k = np.exp(-np.arange(-r, r+1)**2/2/s/s); k /= k.sum()
    for ax in (0, 1):
        p = np.pad(i, [(r, r) if a == ax else (0, 0) for a in (0, 1)], mode="edge"); o = 0
        for j, q in enumerate(k): o = o+q*np.take(p, range(j, j+i.shape[ax]), axis=ax)
        i = o
    return i
def minimize(f, x, method=None, options=None):
    S = [np.array(p, float) for p in options["initial_simplex"]]; F = [f(p) for p in S]
    for _ in range(90):
        o = np.argsort(F); S = [S[i] for i in o]; F = [F[i] for i in o]; m = sum(S[:-1])/(len(S)-1); r = 2*m-S[-1]; fr = f(r)
        if fr < F[0]:
            e = 3*m-2*S[-1]; fe = f(e); S[-1], F[-1] = (e, fe) if fe < fr else (r, fr)
        elif fr < F[-2]: S[-1], F[-1] = r, fr
        else:
            c = (m+S[-1])/2; fc = f(c)
            if fc < F[-1]: S[-1], F[-1] = c, fc
            else:
                S = [S[0]]+[(S[0]+p)/2 for p in S[1:]]; F = [F[0]]+[f(p) for p in S[1:]]
    i = int(np.argmin(F)); return N(x=S[i], fun=F[i])

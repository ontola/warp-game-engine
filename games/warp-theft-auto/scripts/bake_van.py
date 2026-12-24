"""The Porter van, built from numbers instead of a scanned mesh: a loft of
rounded cross sections along the chassis, its ends closed by rounded caps,
then cut along straight planes into panels, glass, trim and lamps. Used by
bake_fleet.py, which gives it the fleet's paints and procedural surfaces.

Chassis frame as everywhere in the fleet: x right, y up from the axle line
(the road is at y=-.33), front towards -z.
"""
import math

import numpy as np

from vehicle_body import Coachwork, FRAME, BONNET, LF, RF, LR, RR, BOOT, bounds, norm
from bake_sideways_car import clip

WHEELBASE, TRACK = 2.86, 1.60
HUB = WHEELBASE*.5
FRONT, BACK = -2.30, 2.30          # bumper faces
END = .11                          # radius rounding the nose and tail into their caps
ARCH = .43                         # wheel-arch cut radius around each hub
BELT = .80                         # side glass sill
SILL = -.10
# Shut lines (z): front door, its rear edge, sliding door rear edge.
DOOR_FRONT, DOOR_BACK, SLIDE_BACK = -1.30, -.46, .82
SCREEN_FROM, SCREEN_TO = -1.62, -.80   # windscreen base and header


def smooth_table(points, step=.005, sigma=.035):
    """Piecewise linear profile through (z, value), Gaussian-smoothed, as a lookup."""
    zs = np.arange(FRONT-.2, BACK+.2, step)
    vals = np.interp(zs, [p[0] for p in points], [p[1] for p in points])
    half = int(round(4*sigma/step))
    k = np.arange(-half, half+1)*step
    kernel = np.exp(-.5*(k/sigma)**2)
    kernel /= kernel.sum()
    pad = half
    vals = np.convolve(np.pad(vals, pad, mode="edge"), kernel, mode="valid")
    return lambda z: float(np.interp(z, zs, vals))


# Roof line: low nose, short bonnet, a steep raked windscreen, then a flat roof.
TOP = smooth_table([(FRONT-.2, .36), (FRONT, .38), (-2.02, .50), (SCREEN_FROM, .64),
                    (SCREEN_TO, 1.53), (-.60, 1.60), (BACK-.05, 1.60), (BACK+.2, 1.58)])
WIDTH = smooth_table([(FRONT-.2, .82), (FRONT, .82), (-1.95, .925), (-1.2, .935), (1.8, .935), (BACK+.2, .925)],
                     sigma=.08)
BOTTOM = smooth_table([(FRONT-.2, -.16), (-2.05, -.16), (-1.9, SILL), (1.9, SILL), (2.05, -.16), (BACK+.2, -.16)],
                      sigma=.04)
ROOF_R = smooth_table([(FRONT-.2, .07), (SCREEN_FROM, .07), (SCREEN_TO, .13), (BACK+.2, .13)])
TUMBLE = smooth_table([(FRONT-.2, .03), (SCREEN_FROM, .04), (SCREEN_TO, .085), (BACK+.2, .085)])
BOTTOM_R = .06
RING = 27                          # samples on each half ring


def half_ring(z, inset=0.0):
    """Points of the right half of the section at z, bottom centre to top centre,
    shrunk by `inset` (the end caps), sampled uniformly by length."""
    w, top, bottom = WIDTH(z)-inset, TOP(z)-inset, BOTTOM(z)+inset
    rt, rb = max(ROOF_R(z)-inset*.5, .01), max(BOTTOM_R-inset*.5, .01)
    wt = w-TUMBLE(z)*min(1.0, max(0.0, (top-BELT)/.6))
    belt = min(max(BELT, bottom+rb+.01), top-rt-.01)
    path = [(0.0, bottom)]
    path += [(w-rb+rb*math.sin(a), bottom+rb-rb*math.cos(a)) for a in np.linspace(0, math.pi/2, 6)]
    # A slight bulge on the flat side, so it catches the light like a pressed panel.
    for t in np.linspace(0, 1, 6)[1:]:
        y = bottom+rb+(belt-bottom-rb)*t
        path.append((w+.012*math.sin(math.pi*t), y))
    path.append((wt, belt+(top-rt-belt)*.5))
    lean = math.atan2(w-wt, top-rt-belt) if top-rt > belt else 0.0
    for a in np.linspace(lean, math.pi/2, 7):
        path.append((wt-rt+rt*math.cos(a), top-rt+rt*math.sin(a)))
    # Roof camber.
    for t in np.linspace(0, 1, 5)[1:]:
        x = (wt-rt)*(1-t)
        path.append((x, top+.025*(1-(x/max(wt-rt, .01))**2)*min(1, max(0, (z-SCREEN_TO)/.3+1))))
    p = np.array(path)
    seg = np.r_[0, np.cumsum(np.hypot(*np.diff(p, axis=0).T))]
    s = np.linspace(0, seg[-1], RING)
    return np.c_[np.interp(s, seg, p[:, 0]), np.interp(s, seg, p[:, 1])]


def lattice():
    """Grid of points [row][col] from the nose cap centre to the tail cap centre."""
    rows = []
    cap = 9
    def deepest(z): return min(WIDTH(z), (TOP(z)-BOTTOM(z))/2)
    for k in range(cap, 0, -1):                       # front cap, centre outwards
        rows.append((FRONT, END+(deepest(FRONT)-END)*(k/cap)**1.6))
    for a in np.linspace(0, math.pi/2, 7):            # nose rounding
        rows.append((FRONT+END*(1-math.cos(a)), END*(1-math.sin(a))))
    zs = sorted(set(np.round(np.r_[np.linspace(FRONT+END, BACK-END, 84),
                                   [DOOR_FRONT, DOOR_BACK, SLIDE_BACK, SCREEN_FROM, SCREEN_TO]], 4)))
    rows += [(z, 0.0) for z in zs[1:-1]]
    for a in np.linspace(math.pi/2, 0, 7):            # tail rounding
        rows.append((BACK-END*(1-math.cos(a)), END*(1-math.sin(a))))
    for k in range(1, cap+1):
        rows.append((BACK, END+(deepest(BACK)-END)*(k/cap)**1.6))
    grid = []
    for z, inset in rows:
        h = half_ring(z, inset)
        ring = np.r_[np.c_[-h[::-1, 0], h[::-1, 1]], np.c_[h[1:, 0], h[1:, 1]]]
        grid.append(np.c_[ring[:, 0], ring[:, 1], np.full(len(ring), z)])
    return np.array(grid)


def normals(grid):
    """Smooth vertex normals of the closed lattice (rows run front to back, rings
    run from the bottom centre round the left, over the roof, down the right)."""
    du = np.gradient(grid, axis=1)
    dv = np.gradient(grid, axis=0)
    n = np.cross(dv, du)
    n /= np.linalg.norm(n, axis=2, keepdims=True)+1e-12
    # One winding for the whole lattice: orient by a roof vertex mid-body.
    i, j = grid.shape[0]//2, 0
    if n[i, j, 1] < 0: n = -n
    # The flat caps face straight ahead and back (their centre row is a line).
    n[np.abs(grid[..., 2]-FRONT) < 1e-6] = (0, 0, -1)
    n[np.abs(grid[..., 2]-BACK) < 1e-6] = (0, 0, 1)
    return n


# Every window: (side or end, z0, z1, y0, y1), on the left and right flanks or the ends.
SIDE_GLASS = [(-1.24, DOOR_BACK-.06), (DOOR_BACK+.08, SLIDE_BACK-.08), (SLIDE_BACK+.10, 1.98)]
GLASS_TOP = 1.44
REAR_GLASS = (.86, 1.40, .80)       # y0, y1, half width
TRIM = .022
GAP = .004                         # half width of a shut line
PILLAR, BONNET_EDGE = .81, .86


def classify(c, n):
    x, y, z = c
    ax = abs(x)
    side = abs(n[0]) > .55
    w = WIDTH(z)
    top = TOP(z)
    front_end, rear_end = z < FRONT+.06 and n[2] < -.5, z > BACK-.06 and n[2] > .5
    # Lamps, grille and plates on the ends.
    if front_end or (z < FRONT+END and n[2] < -.3):
        if y < .06: return FRAME, ("plate" if ax < .26 and y > -.07 and front_end else "rubber")
        if .20 < y < .40 and .50 < ax < .80: return FRAME, "headlight"
        if .20 < y < .40 and .80 <= ax: return FRAME, "amber"
        if .16 < y < .42 and ax < .46: return FRAME, ("chrome" if not (.19 < y < .39 and ax < .43) else "rubber")
        return FRAME, "paint"
    if rear_end or (z > BACK-END and n[2] > .3):
        if y < -.02: return FRAME, "rubber"
        if .74 < ax and .06 < y < .80: return FRAME, ("amber" if y < .20 else "tail")
        g0, g1, gw = REAR_GLASS
        if g0 < y < g1 and ax < gw: return BOOT, "glass"
        if g0-TRIM < y < g1+TRIM and ax < gw+TRIM: return BOOT, "rubber"
        if ax < GAP and -.02 < y < top-.10: return BOOT, "rubber"
        if ax < .26 and .20 < y < .34: return BOOT, "plate"
        if y > -.02 and ax < .90 and y < top-.06: return BOOT, "paint"
        return FRAME, "paint"
    # Windscreen and bonnet on top.
    if not side and n[1] > .2 and SCREEN_FROM+.04 < z < SCREEN_TO-.04 and ax < PILLAR:
        return FRAME, "glass"
    if not side and n[1] > .2 and SCREEN_FROM+.04-TRIM < z < SCREEN_TO-.04+TRIM and ax < PILLAR+TRIM:
        return FRAME, "rubber"
    if not side and n[1] > .3 and z < SCREEN_FROM and ax < BONNET_EDGE and y > .36:
        return BONNET, "paint"
    if side:
        if .18 < y < .26 and z > FRONT+END: return FRAME, "rubber"   # rubbing strip
        if y > SILL and any(abs(z-q) < GAP for q in (DOOR_FRONT, DOOR_BACK, SLIDE_BACK)): return FRAME, "rubber"
        part = FRAME
        if DOOR_FRONT < z < DOOR_BACK and y > SILL+.01: part = LF if x < 0 else RF
        elif DOOR_BACK < z < SLIDE_BACK and y > SILL+.01: part = LR if x < 0 else RR
        for z0, z1 in SIDE_GLASS:
            if z0 < z < z1 and BELT < y < GLASS_TOP: return part, "glass"
            if z0-TRIM < z < z1+TRIM and BELT-TRIM < y < GLASS_TOP+TRIM: return part, "rubber"
        return part, "paint"
    return FRAME, "paint"


CUTS_Z = ([(2, z+d) for z in (DOOR_FRONT, DOOR_BACK, SLIDE_BACK) for d in (-GAP, GAP)]
          + [(2, z) for z in (DOOR_FRONT, DOOR_BACK, SLIDE_BACK, SCREEN_FROM+.04, SCREEN_TO-.04,
                         SCREEN_FROM+.04-TRIM, SCREEN_TO-.04+TRIM, SCREEN_FROM)]
        + [(2, z) for a, b in SIDE_GLASS for z in (a, b, a-TRIM, b+TRIM)])
CUTS_SIDE_Y = [(1, y) for y in (BELT, GLASS_TOP, BELT-TRIM, GLASS_TOP+TRIM, .18, .26, SILL+.01)]
CUTS_END_Y = [(1, y) for y in (.06, .20, .40, .16, .42, .19, .39, -.02, -.07, .80, .34, REAR_GLASS[0],
                               REAR_GLASS[1], REAR_GLASS[0]-TRIM, REAR_GLASS[1]+TRIM)]
CUTS_X = ([(0, s*x) for s in (-1, 1) for x in (GAP, .26, .43, .46, .50, .74, .80, .90, REAR_GLASS[2],
                                                REAR_GLASS[2]+TRIM)])


def box(body, part, mat, lo, hi):
    (x0, y0, z0), (x1, y1, z1) = lo, hi
    corners = [(x, y, z) for x in (x0, x1) for y in (y0, y1) for z in (z0, z1)]
    faces = ((0, 1, 3, 2, (-1, 0, 0)), (4, 6, 7, 5, (1, 0, 0)), (0, 4, 5, 1, (0, -1, 0)),
             (2, 3, 7, 6, (0, 1, 0)), (0, 2, 6, 4, (0, 0, -1)), (1, 5, 7, 3, (0, 0, 1)))
    for a, b, c, d, n in faces:
        p = [corners[i] for i in (a, b, c, d)]
        body.triangle(part, mat, [p[0], p[1], p[2]], [n]*3)
        body.triangle(part, mat, [p[0], p[2], p[3]], [n]*3)


def cook():
    grid = lattice()
    nrm = normals(grid)
    body = Coachwork()
    rows, cols = grid.shape[:2]
    envelope = []
    for i in range(rows-1):
        for j in range(cols-1):
            q = [(i, j), (i+1, j), (i+1, j+1), (i, j+1)]
            corners = [(tuple(round(float(v), 6) for v in grid[a, b]), tuple(float(v) for v in nrm[a, b]), (0.0, 0.0))
                       for a, b in q]
            for tri in ((corners[0], corners[1], corners[2]), (corners[0], corners[2], corners[3])):
                polys = [tri]
                tn = [sum(p[1][a] for p in tri) for a in range(3)]
                ends = abs(tn[2]) > .3*math.sqrt(sum(v*v for v in tn))
                zc = sum(p[0][2] for p in tri)/3
                cuts = (CUTS_END_Y+CUTS_X if ends else CUTS_SIDE_Y)+([] if ends and abs(zc) > BACK-END-.02 else CUTS_Z)
                if not ends and tn[1] > .2*math.sqrt(sum(v*v for v in tn)) and SCREEN_FROM-.1 < zc < SCREEN_TO+.1:
                    cuts = cuts+[(0, s*x) for s in (-1, 1) for x in (PILLAR, PILLAR+TRIM, BONNET_EDGE)]
                for axis, value in cuts:
                    polys = [h for p in polys for h in clip(p, axis, value)]
                for poly in polys:
                    for k in range(1, len(poly)-1):
                        cs = (poly[0], poly[k], poly[k+1])
                        c = [sum(p[0][a] for p in cs)/3 for a in range(3)]
                        n = norm(tuple(sum(p[1][a] for p in cs) for a in range(3)))
                        # Wheel arches: the flank is open around each tyre.
                        if abs(n[0]) > .3 and min(math.hypot(c[1], c[2]-h) for h in (-HUB, HUB)) < ARCH:
                            continue
                        part, mat = classify(c, n)
                        body.triangle(part, mat, [p[0] for p in cs], [p[1] for p in cs])
                        envelope.extend(p[0] for p in cs)
    # Arch liners and a black flare lip around each opening.
    for h in (-HUB, HUB):
        for s in (-1, 1):
            w = WIDTH(h)+.012
            steps = 28
            angles = np.linspace(-.16, math.pi+.16, steps)
            for a0, a1 in zip(angles[:-1], angles[1:]):
                def at(r, a, x): return (s*x, r*math.sin(a), h+r*math.cos(a))
                inner = [at(ARCH, a0, w-.30), at(ARCH, a0, w), at(ARCH, a1, w), at(ARCH, a1, w-.30)]
                n0 = (0.0, -math.sin(a0), -math.cos(a0))
                n1 = (0.0, -math.sin(a1), -math.cos(a1))
                tri_n = [n0, n0, n1]
                body.triangle(FRAME, "rubber", [inner[0], inner[1], inner[2]], [n0, n0, n1])
                body.triangle(FRAME, "rubber", [inner[0], inner[2], inner[3]], [n0, n1, n1])
                lip = [at(ARCH, a0, w+.006), at(ARCH+.055, a0, w-.006), at(ARCH+.055, a1, w-.006), at(ARCH, a1, w+.006)]
                out = (float(s), 0.0, 0.0)
                pts = [lip[0], lip[1], lip[2]] if s > 0 else [lip[0], lip[2], lip[1]]
                body.triangle(FRAME, "rubber", pts, [out]*3)
                pts = [lip[0], lip[2], lip[3]] if s > 0 else [lip[0], lip[3], lip[2]]
                body.triangle(FRAME, "rubber", pts, [out]*3)
                del tri_n
    # Cabin: seats, dashboard, a bulkhead behind the seats, the cargo bay lining.
    for s in (-1, 1):
        box(body, FRAME, "seat", (s*.18 if s > 0 else -.72, .02, -1.00), (.72 if s > 0 else -.18, .20, -.58))
        box(body, FRAME, "seat", (s*.18 if s > 0 else -.72, .20, -.66), (.72 if s > 0 else -.18, .98, -.52))
        box(body, FRAME, "seat", (s*.30 if s > 0 else -.60, .98, -.64), (.60 if s > 0 else -.30, 1.16, -.56))
    box(body, FRAME, "seat", (-.84, .34, -1.58), (.84, .66, -1.24))
    box(body, FRAME, "rubber", (.30, .62, -1.30), (.56, .86, -1.26))
    box(body, FRAME, "seat", (-.86, .00, -.46), (.86, 1.52, -.42))
    box(body, FRAME, "seat", (-.86, -.04, -.42), (.86, .00, 2.20))
    box(body, FRAME, "rubber", (-.90, .02, 2.18), (.90, 1.50, 2.20))
    # Mirrors on stalks ahead of the front doors.
    for s in (-1, 1):
        x0, x1 = sorted((s*(WIDTH(-1.25)+.02), s*(WIDTH(-1.25)+.22)))
        box(body, LF if s < 0 else RF, "rubber", (x0, .82, -1.28), (x1, 1.04, -1.20))
    windows = []
    for z0, z1 in SIDE_GLASS:
        for s in (-1, 1):
            x = s*(WIDTH((z0+z1)/2)-TUMBLE((z0+z1)/2)*.5)
            windows.append([(x, BELT, z0), (x, BELT, z1), (x, GLASS_TOP, z1), (x, GLASS_TOP, z0)])
    windows.append([(-(WIDTH(SCREEN_FROM)-.12), TOP(SCREEN_FROM+.04), SCREEN_FROM+.04),
                    ((WIDTH(SCREEN_FROM)-.12), TOP(SCREEN_FROM+.04), SCREEN_FROM+.04),
                    ((WIDTH(SCREEN_TO)-.12), TOP(SCREEN_TO-.04), SCREEN_TO-.04),
                    (-(WIDTH(SCREEN_TO)-.12), TOP(SCREEN_TO-.04), SCREEN_TO-.04)])
    g0, g1, gw = REAR_GLASS
    windows.append([(-gw, g0, BACK), (gw, g0, BACK), (gw, g1, BACK), (-gw, g1, BACK)])
    windows = [[tuple(round(v, 4) for v in p) for p in ring] for ring in windows]
    ext = bounds(envelope)
    front, back = ext[2]
    sections = []
    pts = np.array(envelope)
    for i in range(18):
        z = front+(back-front)*i/17
        near = pts[np.abs(pts[:, 2]-z) < (back-front)/30]
        if not len(near): continue
        high = near[:, 1].max()
        w = np.abs(near[:, 0]).max()
        roof = np.abs(near[near[:, 1] >= high-.09][:, 0]).max()
        sections.append((float(z), float(2*w), float(2*max(w*.64, roof)), float(high)))
    gl, packed, halves = body.pack()
    seat = (.44, .12, -.80)
    info = (ext[1], DOOR_FRONT, DOOR_BACK, SLIDE_BACK, BELT, seat, sections, windows)
    return gl, packed, halves, info, [], {}

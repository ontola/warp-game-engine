"""A posed human body for the statues, as plain arrays.

The mesh, its shape targets, rig and weights are MakeHuman's hm08 (CC0), read
from the `anny` package on PyPI, which ships them unchanged. Set ANNY_DATA to
its `anny/data/mpfb2` folder. Space: metres, Z up, the figure faces +Y (its
left hand is at -X), feet at z = 0. Exported as glTF that is -Z forward."""
import gzip, json, math, os
import numpy as np

DATA = os.environ.get('ANNY_DATA', '/tmp/anny/x/anny/data/mpfb2')
AXES = np.array([[-1, 0, 0], [0, 0, 1], [0, 1, 0]], float)  # hm08 (y up, +z front) to ours


def unit(v):
    v = np.asarray(v, float)
    return v / max(np.linalg.norm(v), 1e-9)


def rot(axis, deg):
    a = unit(axis); t = math.radians(deg); c, s = math.cos(t), math.sin(t)
    K = np.array([[0, -a[2], a[1]], [a[2], 0, -a[0]], [-a[1], a[0], 0]])
    return np.eye(3) + s * K + (1 - c) * K @ K


def frame(u, n):
    u = unit(u); n = unit(np.asarray(n) - np.dot(n, u) * u)
    return np.column_stack([u, n, np.cross(u, n)])


def _swing(a, b):
    a, b = unit(a), unit(b)
    ax = np.cross(a, b)
    if np.linalg.norm(ax) < 1e-8: return np.eye(3)
    return rot(ax, math.degrees(math.atan2(np.linalg.norm(ax), np.dot(a, b))))


def _part(R, k):
    """The share k of a rotation."""
    ang = math.degrees(math.acos(max(-1, min(1, (np.trace(R) - 1) / 2))))
    ax = np.array([R[2, 1] - R[1, 2], R[0, 2] - R[2, 0], R[1, 0] - R[0, 1]])
    return np.eye(3) if np.linalg.norm(ax) < 1e-8 else rot(ax, ang * k)


def _twist(R, axis, k):
    """The share k of a rotation's turn about `axis`."""
    a = unit(axis)
    q = np.array([R[2, 1] - R[1, 2], R[0, 2] - R[2, 0], R[1, 0] - R[0, 1]])
    w = 1 + np.trace(R)
    return rot(a, math.degrees(2 * math.atan2(np.dot(q, a), w)) * k)


_cache = {}


def _source():
    if _cache:
        return _cache
    verts, faces, group = [], [], ''
    for line in open(f'{DATA}/3dobjs/base.obj'):
        w = line.split()
        if not w: continue
        if w[0] == 'v': verts.append([float(x) for x in w[1:4]])
        elif w[0] == 'g': group = w[1]
        elif w[0] == 'f': faces.append((group, [int(x.split('/')[0]) - 1 for x in w[1:]]))
    _cache['v'] = np.array(verts)
    _cache['f'] = faces
    _cache['rig'] = json.load(open(f'{DATA}/rigs/standard/rig.default.json'))
    _cache['w'] = json.load(open(f'{DATA}/rigs/standard/weights.default.json'))['weights']
    _cache['g'] = json.load(open(f'{DATA}/mesh_metadata/basemesh_vertex_groups.json'))
    return _cache


def target(v, path, k):
    rows = np.loadtxt(gzip.open(f'{DATA}/targets/{path}.target.gz'), ndmin=2)
    if not rows.size: return
    v[rows[:, 0].astype(int)] += k * rows[:, 1:4]


class Body:
    def __init__(self, sex='male', muscle=0.8, weight=0.5, old=0.0, extra=()):
        s = _source()
        v = s['v'].copy()
        m = [('averagemuscle', 1 - max(0, muscle * 2 - 1)), ('maxmuscle', max(0, muscle * 2 - 1))]
        w = [('averageweight', 1 - abs(weight * 2 - 1)), ('maxweight', max(0, weight * 2 - 1)), ('minweight', max(0, 1 - weight * 2))]
        for age, ka in (('young', 1 - old), ('old', old)):
            if ka <= 0: continue
            target(v, f'macrodetails/caucasian-{sex}-{age}', ka)
            for mn, km in m:
                for wn, kw in w:
                    if km * kw * ka > 0:
                        target(v, f'macrodetails/universal-{sex}-{age}-{mn}-{wn}', km * kw * ka)
        for path, k in extra:
            target(v, path, k)
        v = v @ AXES.T * 0.1
        self.rest = v
        body = [i for g, f in s['f'] if g == 'body' for i in f]
        self.rest[:, 2] -= v[body, 2].min()
        groups = {}
        for name, runs in s['g'].items():
            groups[name] = np.concatenate([np.arange(a, b + 1) for a, b in runs])
        self.groups = groups
        rig = s['rig'].get('bones', s['rig'])
        self.parent = {b: (rig[b].get('parent') or None) for b in rig}

        def place(j):
            if j['strategy'] == 'CUBE': return v[groups[j['cube_name']]].mean(0)
            if j['strategy'] == 'VERTEX': return v[j['vertex_index']]
            return v[j['vertex_indices']].mean(0)
        self.head = {b: place(rig[b]['head']) for b in rig}
        self.tail = {b: place(rig[b]['tail']) for b in rig}
        order, seen = [], set()
        def visit(b):
            if b in seen: return
            if self.parent[b]: visit(self.parent[b])
            seen.add(b); order.append(b)
        for b in rig: visit(b)
        self.order = order
        n = len(v)
        W = np.zeros((n, len(order)), np.float32)
        for k, b in enumerate(order):
            for i, x in s['w'].get(b, []): W[i, k] = x
        t = W.sum(1); W[t < 1e-6, 0] = 1; W /= W.sum(1)[:, None]
        self.W = W
        self.local = {}   # extra turn of a bone about its head, in the parent's posed space
        self.fixed = {}   # absolute posed rotation of a bone
        self.shift = np.zeros(3)
        self.grips = {}
        self.solve()

    # ---- posing
    def solve(self):
        self.R, self.T = {}, {}
        for b in self.order:
            p = self.parent[b]
            Rp = self.R[p] if p else np.eye(3)
            at = Rp @ self.head[b] + self.T[p] if p else self.head[b] + self.shift
            R = self.fixed[b] if b in self.fixed else Rp @ self.local.get(b, np.eye(3))
            self.R[b] = R
            self.T[b] = at - R @ self.head[b]

    def turn(self, bone, axis, deg):
        """Turn a bone about its head (axis in rest space: x right, y front, z up)."""
        self.local[bone] = rot(axis, deg) @ self.local.get(bone, np.eye(3)); self.solve()

    def at(self, bone, tail=False):
        p = self.tail[bone] if tail else self.head[bone]
        return self.R[bone] @ p + self.T[bone]

    def _limb(self, a, b, c, target, pole, hinge):
        """Two-bone reach: a (upper), b (lower), c (end) bone names' heads."""
        A, B, C = (self.head[x] for x in (a[0], b[0], c))
        u0, l0 = B - A, C - B
        Lu, Ll = np.linalg.norm(u0), np.linalg.norm(l0)
        n0 = np.asarray(hinge, float)
        start = self.at(a[0])
        d = np.asarray(target, float) - start
        dist = min(np.linalg.norm(d), (Lu + Ll) * 0.999)
        d = unit(d)
        x = (Lu ** 2 - Ll ** 2 + dist ** 2) / (2 * dist)
        h = math.sqrt(max(Lu ** 2 - x ** 2, 0))
        p = np.asarray(pole, float); p = unit(p - np.dot(p, d) * d)
        elbow = start + d * x + p * h
        end = start + d * dist
        u1, l1 = elbow - start, end - elbow
        n1 = np.cross(u1, l1)
        if np.linalg.norm(n1) < 1e-6: n1 = np.cross(d, p)
        full = frame(u1, n1) @ frame(u0, n0).T
        # The upper half of the upper limb only swings; the twist about its
        # length comes in further down, or the shoulder wrings like a cloth.
        Rp = self.R[self.parent[a[0]]]
        swing = _swing(Rp @ u0, u1) @ Rp
        self.fixed[a[0]] = _part(full @ swing.T, 0.35) @ swing
        for x in a[1:]: self.fixed[x] = full
        for x in b: self.fixed[x] = frame(l1, n1) @ frame(l0, n0).T
        self.solve()
        return unit(l1)

    def leg(self, s, ankle, knee=(0, 1, 0), toe=(0, 1, 0), pitch=0.0):
        """Foot `s` ('L'/'R') with its ankle joint at `ankle`; toe direction on the ground."""
        self._limb([f'upperleg01.{s}', f'upperleg02.{s}'], [f'lowerleg01.{s}', f'lowerleg02.{s}'], f'foot.{s}', ankle, knee, (-1, 0, 0))
        f0 = self.tail[f'foot.{s}'] - self.head[f'foot.{s}']; f0[2] = 0
        t = np.array([toe[0], toe[1], 0.0])
        self.fixed[f'foot.{s}'] = rot(np.cross(unit(t), (0, 0, 1)), pitch) @ frame(t, (0, 0, 1)) @ frame(f0, (0, 0, 1)).T
        self.solve()

    def arm(self, s, wrist, elbow=(0, -1, -0.4), grip=None, curl=(62, 85, 55), hand=None, thumb=(35, 30, 25)):
        """Hand `s` with its wrist at `wrist`. `grip` is the direction a held
        shaft points on the thumb side; the fist closes round it."""
        A, B, C = self.head[f'upperarm01.{s}'], self.head[f'lowerarm01.{s}'], self.head[f'wrist.{s}']
        l1 = self._limb([f'upperarm01.{s}', f'upperarm02.{s}'], [f'lowerarm01.{s}', f'lowerarm02.{s}'], f'wrist.{s}', wrist, elbow, np.cross(B - A, C - B))
        idx, pin, mid = (self.head[f'finger{k}-1.{s}'] for k in (2, 5, 3))
        h0 = unit((idx + pin) / 2 - C); g0 = unit(idx - pin)
        side = 1 if s == 'L' else -1
        p0 = unit(np.cross(g0, h0)) * side   # out of the palm
        if grip is not None:
            g1 = unit(grip)
            along = unit(hand) if hand is not None else l1
            h1 = unit(along - np.dot(along, g1) * g1)
            self.fixed[f'wrist.{s}'] = frame(g1, h1) @ frame(g0, h0).T
        elif hand is not None:
            self.fixed[f'wrist.{s}'] = frame(hand, self.R[f'lowerarm02.{s}'] @ g0) @ frame(h0, g0).T
        if f'wrist.{s}' in self.fixed:
            low = self.fixed[f'lowerarm02.{s}']
            self.fixed[f'lowerarm02.{s}'] = _twist(self.fixed[f'wrist.{s}'] @ low.T, l1, 0.5) @ low
        self.solve()
        ax = np.cross(h0, p0)  # curling turns the fingers towards the palm
        for f in (2, 3, 4, 5):
            for j in (1, 2, 3): self.local[f'finger{f}-{j}.{s}'] = rot(ax, curl[j - 1])
        for j in (1, 2, 3): self.local[f'finger1-{j}.{s}'] = rot(unit(g0 * -1 * side + 0 * p0), 0) @ rot(np.cross(unit(self.tail[f'finger1-3.{s}'] - self.head[f'finger1-1.{s}']), unit(p0 * 0.8 - g0 * 0.2 + h0 * 0.3)), thumb[j - 1])
        self.solve()
        W = f'wrist.{s}'
        centre = (idx + pin) / 2 * 0.72 + C * 0.28 + p0 * 0.034
        self.grips[s] = (self.R[W] @ centre + self.T[W], self.R[W] @ g0, self.R[W] @ h0, self.R[W] @ p0)
        return self.grips[s]

    def look(self, yaw=0, pitch=0, roll=0):
        for b in ('neck02', 'head'):
            self.local[b] = rot((0, 0, 1), yaw / 2) @ rot((1, 0, 0), pitch / 2) @ rot((0, 1, 0), roll / 2)
        self.solve()

    # ---- results
    def verts(self):
        out = np.zeros_like(self.rest)
        for k, b in enumerate(self.order):
            w = self.W[:, k:k + 1]
            if w.any(): out += w * (self.rest @ self.R[b].T + self.T[b])
        return out

    def faces(self, *names):
        return [f for g, f in _source()['f'] if g in names]

    def region(self, *prefixes, least=0.5):
        """Per-vertex mask: weight on bones whose names start with a prefix."""
        cols = [k for k, b in enumerate(self.order) if b.startswith(prefixes)]
        return self.W[:, cols].sum(1) > least

    def mass(self, *prefixes):
        cols = [k for k, b in enumerate(self.order) if b.startswith(prefixes)]
        return self.W[:, cols].sum(1)

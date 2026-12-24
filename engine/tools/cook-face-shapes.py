#!/usr/bin/env python3
"""Cook MakeHuman's sculpted face targets (CC0) for Warp Humans' body.

python cook-face-shapes.py base.obj targets/ engine/assets/humans/

Needs numpy, the hm08 base.obj and its targets directory (`*.target`, plain or
gzipped). Reads person.bin from the destination and writes face-shapes.bin.
"""
import argparse, gzip, struct
from pathlib import Path
import numpy as np

# (Left out where the engine has its own: the bridge, the tip, the nostrils'
# width, the cheeks. The lids' opening and fold too: a shut eye tore.) name: target at -1, target at 1. `*` stands for l and r. A missing end
# mirrors the other one.
SHAPES = {
    # The whole head.
    "head_length": ("head/head-scale-vert-decr", "head/head-scale-vert-incr"),
    "head_depth": ("head/head-scale-depth-decr", "head/head-scale-depth-incr"),
    "head_back": ("head/head-back-scale-depth-decr", "head/head-back-scale-depth-incr"),
    "face_fat": ("head/head-fat-decr", "head/head-fat-incr"),
    "face_round": ("head/head-square", "head/head-round"),
    "face_taper": ("head/head-triangular", "head/head-invertedtriangular"),
    "face_diamond": ("head/head-rectangular", "head/head-diamond"),
    "face_oval": (None, "head/head-oval"),
    # Forehead and brows.
    "forehead_height": ("forehead/forehead-scale-vert-decr", "forehead/forehead-scale-vert-incr"),
    "forehead_bulge": ("forehead/forehead-nubian-decr", "forehead/forehead-nubian-incr"),
    "temples": ("forehead/forehead-temple-decr", "forehead/forehead-temple-incr"),
    "brow_angle": ("eyebrows/eyebrows-angle-down", "eyebrows/eyebrows-angle-up"),
    "brow_depth": ("eyebrows/eyebrows-trans-backward", "eyebrows/eyebrows-trans-forward"),
    # Eyes.
    "eye_inner": ("eyes/*-eye-corner1-down", "eyes/*-eye-corner1-up"),
    "eye_outer": ("eyes/*-eye-corner2-down", "eyes/*-eye-corner2-up"),
    "epicanthus": ("eyes/*-eye-epicanthus-out", "eyes/*-eye-epicanthus-in"),
    "eye_bags": ("eyes/*-eye-bag-decr", "eyes/*-eye-bag-incr"),
    "eye_bag_height": ("eyes/*-eye-bag-height-decr", "eyes/*-eye-bag-height-incr"),
    # Nose.
    "nose_root": ("nose/nose-greek-decr", "nose/nose-greek-incr"),
    "nose_root_width": ("nose/nose-width1-decr", "nose/nose-width1-incr"),
    "nose_middle_width": ("nose/nose-width2-decr", "nose/nose-width2-incr"),
    "nose_curve": ("nose/nose-curve-concave", "nose/nose-curve-convex"),
    "nose_tip_width": ("nose/nose-point-width-decr", "nose/nose-point-width-incr"),
    "nose_base": ("nose/nose-base-down", "nose/nose-base-up"),
    "nose_septum": ("nose/nose-septumangle-decr", "nose/nose-septumangle-incr"),
    "nose_volume": ("nose/nose-volume-decr", "nose/nose-volume-incr"),
    "nose_flat": ("nose/nose-compression-uncompress", "nose/nose-compression-compress"),
    "nostril_angle": ("nose/nose-nostrils-angle-down", "nose/nose-nostrils-angle-up"),
    # Cheeks.
    "cheek_height": ("cheek/*-cheek-trans-down", "cheek/*-cheek-trans-up"),
    "cheek_inner": ("cheek/*-cheek-inner-decr", "cheek/*-cheek-inner-incr"),
    # Mouth.
    "mouth_height": ("mouth/mouth-trans-down", "mouth/mouth-trans-up"),
    "mouth_depth": ("mouth/mouth-trans-backward", "mouth/mouth-trans-forward"),
    "philtrum": ("mouth/mouth-philtrum-volume-decr", "mouth/mouth-philtrum-volume-incr"),
    "cupids_bow": ("mouth/mouth-cupidsbow-decr", "mouth/mouth-cupidsbow-incr"),
    "cupids_bow_width": ("mouth/mouth-cupidsbow-width-decr", "mouth/mouth-cupidsbow-width-incr"),
    "upper_lip_height": ("mouth/mouth-upperlip-height-decr", "mouth/mouth-upperlip-height-incr"),
    "upper_lip_width": ("mouth/mouth-upperlip-width-decr", "mouth/mouth-upperlip-width-incr"),
    "lower_lip_height": ("mouth/mouth-lowerlip-height-decr", "mouth/mouth-lowerlip-height-incr"),
    "lower_lip_width": ("mouth/mouth-lowerlip-width-decr", "mouth/mouth-lowerlip-width-incr"),
    "dimples": ("mouth/mouth-dimples-out", "mouth/mouth-dimples-in"),
    "laugh_lines": ("mouth/mouth-laugh-lines-in", "mouth/mouth-laugh-lines-out"),
    # Chin and jaw.
    "jaw_angle": ("chin/chin-bones-decr", "chin/chin-bones-incr"),
    "jaw_drop": ("chin/chin-jaw-drop-decr", "chin/chin-jaw-drop-incr"),
    "underbite": ("chin/chin-prognathism-decr", "chin/chin-prognathism-incr"),
    "chin_cleft": ("chin/chin-cleft-decr", "chin/chin-cleft-incr"),
    "chin_point": (None, "chin/chin-triangle"),
    "double_chin": ("neck/neck-double-decr", "neck/neck-double-incr"),
    # Ears.
    "ear_height": ("ears/*-ear-trans-down", "ears/*-ear-trans-up"),
    "ear_length": ("ears/*-ear-scale-vert-decr", "ears/*-ear-scale-vert-incr"),
    "ear_tilt": ("ears/*-ear-rot-forward", "ears/*-ear-rot-backward"),
    "ear_lobes": ("ears/*-ear-lobe-decr", "ears/*-ear-lobe-incr"),
    "ear_flap": ("ears/*-ear-flap-decr", "ears/*-ear-flap-incr"),
    "ear_pointed": ("ears/*-ear-shape-round", "ears/*-ear-shape-pointed"),
}
# Ends that go too far for a face, and what is left of them.
REACH = {
    "head/head-scale-vert-decr": .7, "head/head-scale-vert-incr": .8,
    "forehead/forehead-nubian-decr": .6, "forehead/forehead-nubian-incr": .5, "forehead/forehead-scale-vert-incr": .7,
    "eyebrows/eyebrows-trans-forward": .3, "eyebrows/eyebrows-angle-down": .6,
    "eyes/*-eye-epicanthus-out": .35,
    "nose/nose-volume-decr": .5, "nose/nose-volume-incr": .7, "nose/nose-base-down": .7, "nose/nose-base-up": .7,
    "nose/nose-septumangle-decr": .7, "nose/nose-septumangle-incr": .7, "nose/nose-curve-convex": .8,
    "mouth/mouth-trans-backward": .6, "mouth/mouth-trans-forward": .5, "mouth/mouth-trans-down": .6, "mouth/mouth-trans-up": .6,
    "mouth/mouth-lowerlip-height-incr": .6, "chin/chin-bones-incr": .8,
    "ears/*-ear-trans-down": .35, "ears/*-ear-trans-up": .35, "ears/*-ear-lobe-incr": .6,
}
# One side against the other; only the seed and `asymmetry` use these.
UNEVEN = {
    "uneven_" + part + str(k): (f"asym/asym-{part}-{k}-l", f"asym/asym-{part}-{k}-r")
    for part, ks in {"brown": (1, 2), "cheek": (1, 2), "eye": (1, 3, 5), "jaw": (1, 2, 3), "mouth": (1, 2),
                     "nose": (1, 2, 3, 4), "temple": (1, 2), "ear": (1, 3)}.items() for k in ks
}


def cook(obj, targets, dest):
    pos, used, eyes, group = [], set(), set(), ""
    for line in obj.read_text().splitlines():
        w = line.split()
        if not w: continue
        if w[0] == "v": pos.append([float(x) for x in w[1:4]])
        elif w[0] == "g": group = w[1]
        elif w[0] == "f" and group in ("body", "helper-l-eye", "helper-r-eye"):
            ids = [int(c.split("/")[0]) - 1 for c in w[1:]]
            used.update(ids)
            if group != "body": eyes.update(ids)
    base, used, eyes = np.array(pos), np.array(sorted(used)), np.array(sorted(eyes))

    def load(name):
        out = np.zeros_like(base)
        for side in ("l", "r") if "*" in name else ("",):
            path = targets / (name.replace("*", side) + ".target")
            text = path.read_text() if path.exists() else gzip.open(str(path) + ".gz", "rt").read()
            rows = np.loadtxt(text.splitlines(), comments="#", ndmin=2)
            out[rows[:, 0].astype(int)] += rows[:, 1:4]
        return out

    # The neutral body of cook-humans.py, to find each hm08 vertex's copies.
    neutral = base.copy()
    for k in (1, 2, 3):
        neutral += 0.85 * load(f"eyes/*-eye-height{k}-decr")
    neck = np.clip((neutral[:, 1] - 5.45) / .66, 0., 1.)
    neck = (neck * neck * (3. - 2. * neck))[:, None]
    anchored = lambda d: (d - d[eyes].mean(axis=0)) * neck
    heads = [anchored(load(f"macrodetails/{n}-young")) for n in ("caucasian-male", "asian-male", "caucasian-female", "african-female")]
    neutral += np.mean(heads, axis=0)
    raw = (dest / "person.bin").read_bytes()
    count = struct.unpack_from("<I", raw, 4)[0]
    v = np.frombuffer(raw, dtype=np.dtype([("p", "<i2", 3), ("rest", "u1", 14), ("material", "u1"), ("head", "u1")]), count=count, offset=32)
    skin = np.flatnonzero(np.isin(v["material"] & 31, (4, 6, 11)) & (v["p"][:, 1] / 32767 * 1.2 > .78))
    at = v["p"][skin] / 32767 * 1.2
    here = neutral[used] * .06 + [0, .49, -.021]
    source = np.empty(len(skin), int)
    for i, p in enumerate(at):
        d = ((here - p) ** 2).sum(axis=1)
        source[i] = used[d.argmin()]
        assert d.min() < 1e-8, "person.bin was not cooked from this mesh"

    known = {end for ends in SHAPES.values() for end in ends}
    assert known.issuperset(REACH), set(REACH) - known
    out = bytearray(struct.pack("<4sI", b"WF01", len(SHAPES) + len(UNEVEN)))
    for name, ends in {**SHAPES, **UNEVEN}.items():
        out += struct.pack("<B", len(name)) + name.encode()
        size = []
        for end in ends:
            if end is None:
                out += struct.pack("<fH", 0., 0); size.append(0); continue
            d = load(end)
            # A whole head changes round its eyes, and leaves the body alone.
            if end.startswith(("head/", "neck/")): d = d - d[eyes].mean(axis=0)
            d = (d * neck * .06 * REACH.get(end, 1.))[source]
            reach = np.abs(d).max()
            q = np.round(d / reach * 127).astype(int)
            keep = np.flatnonzero(np.abs(q).max(axis=1) > 1)
            out += struct.pack("<fH", reach, len(keep))
            for i in keep: out += struct.pack("<H3b", skin[i], *q[i])
            size.append(np.linalg.norm(d, axis=1).max() * 1750)
        print(f"{name:20} {size[0]:5.1f} {size[1]:5.1f} mm")
    (dest / "face-shapes.bin").write_bytes(out)
    print(len(out), "bytes")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for arg in ("base", "targets", "destination"): p.add_argument(arg, type=Path)
    a = p.parse_args(); cook(a.base, a.targets, a.destination)

"""Cardboard shipping box, 50 x 40 x 36 cm, flaps taped shut. Level 0 has the flap seam
and the tape strips as geometry; levels 1 and 2 bake them.
python3 box.py OUTDIR"""
import os, sys
import bpy
sys.path.insert(0, os.path.dirname(__file__))
import propkit as K

W, D, H = 0.50, 0.40, 0.36

def build(d, mats):
    parts = [(K.rounded_box('box', (W, D, H), (0, 0, H / 2), 0.006, d, (2, 1, 0)), 'card')]
    if d == 0:
        # Tape over the flap seam and 12 cm down each end.
        parts.append((K.box_mesh('tape', (W + 0.003, 0.05, 0.0015), (0, 0, H + 0.0008)), 'tape'))
        for sx in (-1, 1):
            parts.append((K.box_mesh('tape', (0.0015, 0.05, 0.12), (sx * (W / 2 + 0.0008), 0, H - 0.06)), 'tape'))
        # The seam between the two top flaps.
        parts.append((K.box_mesh('seam', (W - 0.01, 0.004, 0.0012), (0, 0.03, H + 0.0006)), 'dark'))
    if mats:
        for ob, key in parts: K.paint([ob], mats[key])
    return K.join([o for o, _ in parts], 'box')

def main(outdir):
    K.reset()
    mats = {
        'card': K.flat_material('box_card', (0.36, 0.22, 0.11, 1), 0.88, 0.0, 0.18),
        'tape': K.flat_material('box_tape', (0.55, 0.40, 0.22, 1), 0.35, 0.0, 0.04),
        'dark': K.flat_material('box_seam', (0.12, 0.07, 0.035, 1), 0.9),
    }
    K.bake_levels('box', lambda d, src: build(d, mats if src else None), outdir, (512, 256, 128))

if __name__ == '__main__':
    main(sys.argv[1])

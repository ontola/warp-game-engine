"""Write model weights as the little-endian f32 file render::neural_taa reads."""
import sys, pickle, numpy as np
p = pickle.load(open(sys.argv[1], 'rb'))
parts = [p[k] for k in ('w1', 'b1', 'w2', 'b2', 'w3', 'b3')]
assert p['w1'].shape[:3] == (3, 3, 25) and p['w3'].shape[1] == 13 and p['w1'].shape[3] in (4, 8, 12), 'kpn model (13 outputs), 4/8/12 channels'
np.concatenate([np.asarray(x, np.float32).ravel() for x in parts]).astype('<f4').tofile(sys.argv[2])

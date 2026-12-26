"""Renders one keepsake inside Blender (make.sh runs this):
    Blender -b -P render.py -- <piece> <mode> [px] [samples]
mode `look`: four quick pictures to judge it by (at rest, done, two sides). `full`: every frame.
Frames: m00..mNN is its moment seen from the front, t00..tNN one whole turn afterwards (t00 is the last moment frame's view)."""
import importlib.util, json, os, sys
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
from kit import Kit, R
a = sys.argv[sys.argv.index('--') + 1:]
name, mode = a[0], a[1]
px = int(a[2]) if len(a) > 2 else (640 if mode == 'full' else 560)
samples = int(a[3]) if len(a) > 3 else (96 if mode == 'full' else 40)
spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, 'pieces', name + '.py'))
piece = importlib.util.module_from_spec(spec); spec.loader.exec_module(piece)
k = Kit(); piece.build(k); k.ground(); k.setup(px, samples)
out = os.path.join(HERE, 'out', name, mode); os.makedirs(out, exist_ok=True)
MOMENT, TURN = piece.META.get('moment', 20), piece.META.get('turn', 48)
def frame(file, t, angle):
    k.spin.rotation_euler.z = R(piece.META.get('front', 0) + angle)
    piece.pose(k, t); k.shot(os.path.join(out, file + '.png'))
if mode == 'look':
    for f, t, d in (('a-rest', 0, 0), ('b-done', 1, 0), ('c-side', 1, 120), ('d-back', 1, 240)): frame(f, t, d)
else:
    # ONLY=m or ONLY=t does just the moment or just the turn again, after a change that touches only that
    only = os.environ.get('ONLY', 'mt')
    for i in range(MOMENT if 'm' in only else 0): frame(f'm{i:02d}', i / (MOMENT - 1), 0)
    for i in range(TURN if 't' in only else 0): frame(f't{i:02d}', 1, 360 * i / TURN)

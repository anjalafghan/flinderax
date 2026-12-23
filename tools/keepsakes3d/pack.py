"""Turns rendered frames into what the app downloads: python3 -I pack.py <piece>  →  out/<piece>/put/
still.webp   the object at rest, sharp (all a page loads until it is touched)
frames.pack  every frame, in the order a slow line needs them: the moment first, then the turn from coarse to fine
meta.json    what `joy keepsake` checks and stores"""
import ast, concurrent.futures as cf, json, os, re, struct, subprocess, sys, tempfile
HERE = os.path.dirname(os.path.abspath(__file__))
name = sys.argv[1]
SIDE, Q = int(os.environ.get('SIDE', 560)), os.environ.get('Q', '55')
AQ = os.environ.get('AQ', '80')
src, put = os.path.join(HERE, 'out', name, 'full'), os.path.join(HERE, 'out', name, 'put')
os.makedirs(put, exist_ok=True)
run = lambda *a: subprocess.run(a, check=True, capture_output=True, text=True).stdout

names = sorted(os.listdir(src))
m, t = [f for f in names if f[0] == 'm'], [f for f in names if f[0] == 't']
frames = m + t
call = re.search(r'META = dict\((.*?)\)\n', open(os.path.join(HERE, 'pieces', name + '.py')).read(), re.S).group(1)
meta = {k.arg: ast.literal_eval(k.value) for k in ast.parse(f'dict({call})').body[0].value.keywords}
px = int(run('magick', 'identify', '-format', '%w', os.path.join(src, frames[0])))
with tempfile.TemporaryDirectory() as tmp:
    def box_of(f):
        os.symlink(os.path.join(src, f), os.path.join(tmp, f))
        return run('magick', os.path.join(src, f), '-alpha', 'extract', '-threshold', '2%', '-format', '%@', 'info:')
    with cf.ThreadPoolExecutor(6) as pool: boxes = [tuple(map(int, re.match(r'(\d+)x(\d+)\+(\d+)\+(\d+)', b).groups())) for b in pool.map(box_of, frames)]
    x0, y0 = min(b[2] for b in boxes), min(b[3] for b in boxes)
    w, h = max(b[0] + b[2] for b in boxes) - x0, max(b[1] + b[3] for b in boxes) - y0
    if x0 <= 1 or y0 <= 1 or x0 + w >= px - 1 or y0 + h >= px - 1: sys.exit(f'{name} touches the edge of the picture: widen its camera')
    k = min(1, SIDE / max(w, h))
    def webp(f, scale, q):
        out = os.path.join(tmp, f + f'{scale:.3f}.webp')
        run('cwebp', '-quiet', '-m', '6', '-q', q, '-alpha_q', AQ, '-crop', str(x0), str(y0), str(w), str(h), '-resize', str(round(w * scale)), str(round(h * scale)), os.path.join(tmp, f), '-o', out)
        return open(out, 'rb').read()
    open(os.path.join(put, 'still.webp'), 'wb').write(webp(frames[0], 1, '80'))
    with cf.ThreadPoolExecutor(6) as pool: data = list(pool.map(lambda f: webp(f, k, Q), frames))
def coarse(n):
    """0..n-1 so that any first part is spread evenly."""
    seen, step = [], 1
    while step < n: step *= 2
    while step >= 1:
        seen += [i for i in range(0, n, step) if i not in seen]; step //= 2
    return seen
order = [i for i in coarse(len(m))] + [len(m) + i for i in coarse(len(t))]
with open(os.path.join(put, 'frames.pack'), 'wb') as f:
    f.write(b'KSP1' + struct.pack('<I', len(order)))
    for i in order: f.write(struct.pack('<II', i, len(data[i])))
    for i in order: f.write(data[i])
json.dump(dict(name=meta['name'], open=meta['open'], close=meta['close'], width=w, height=h, moment=len(m), turn=len(t)), open(os.path.join(put, 'meta.json'), 'w'), indent=1, ensure_ascii=False)
print(f'{name}: {w}x{h}, still {os.path.getsize(os.path.join(put, "still.webp")) // 1024} KB, {len(order)} frames {os.path.getsize(os.path.join(put, "frames.pack")) // 1024} KB')

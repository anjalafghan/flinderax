"""The 3D keepsake kit: materials, shapes, light and the render loop, run inside Blender.

A keepsake is one file, pieces/<name>.py, with:
    META  = dict(name=..., open=..., close=...)     what it is (for a screen reader), and what touching it does
    build(k)                                        makes the object; everything stands on z=0, about 3 units wide
    pose(k, t)                                      its moment, t from 0 (at rest) to 1 (done); only moves things
Things made by the kit hang from k.spin (they turn with the object). Give parent=k.root to stay still.
"""
import math, os, random
import bpy, bmesh
from mathutils import Vector, noise

HERE = os.path.dirname(os.path.abspath(__file__))
R = math.radians


def smooth(t, a=0.0, b=1.0):
    t = max(0.0, min(1.0, (t - a) / (b - a)))
    return t * t * (3 - 2 * t)


def rgb(h):
    """'#aabbcc' as the linear colour Blender wants."""
    f = lambda c: c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    h = h.lstrip('#')
    return tuple(f(int(h[i:i + 2], 16) / 255) for i in (0, 2, 4)) + (1.0,)


class Kit:
    def __init__(self, seed=1):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        self.rng = random.Random(seed)
        self.scene = bpy.context.scene
        self.root = self.empty('root', None)
        self.spin = self.empty('spin', self.root)
        self.mats = {}
        self.lights = {}

    # ── objects ──
    def empty(self, name, parent):
        o = bpy.data.objects.new(name, None)
        self.scene.collection.objects.link(o)
        o.parent = parent
        return o

    def group(self, name, at=(0, 0, 0), rot=(0, 0, 0), parent=None):
        o = self.empty(name, parent or self.spin)
        o.location, o.rotation_euler = at, [R(a) for a in rot]
        return o

    def _own(self, o, mat, at, rot, parent, soft, bevel, sub):
        o.location, o.rotation_euler = at, [R(a) for a in rot]
        o.parent = parent or self.spin
        if mat:
            o.data.materials.append(mat)
        if bevel:
            b = o.modifiers.new('b', 'BEVEL')
            b.width, b.segments, b.limit_method, b.angle_limit = bevel, 4, 'ANGLE', R(40)
        if sub:
            s = o.modifiers.new('s', 'SUBSURF')
            s.levels = s.render_levels = sub
        if soft:
            for p in o.data.polygons:
                p.use_smooth = True
            if bevel and not sub:
                o.modifiers.new('w', 'WEIGHTED_NORMAL')
        return o

    def mesh(self, name, verts, faces, mat=None, at=(0, 0, 0), rot=(0, 0, 0), parent=None, soft=True, bevel=0, sub=0):
        m = bpy.data.meshes.new(name)
        m.from_pydata(verts, [], faces)
        m.update()
        bm = bmesh.new(); bm.from_mesh(m); bmesh.ops.recalc_face_normals(bm, faces=bm.faces); bm.to_mesh(m); bm.free()
        o = bpy.data.objects.new(name, m)
        self.scene.collection.objects.link(o)
        return self._own(o, mat, at, rot, parent, soft, bevel, sub)

    def box(self, size, mat, at=(0, 0, 0), rot=(0, 0, 0), bevel=0.02, parent=None):
        """`at` is the middle of its bottom."""
        x, y, z = size[0] / 2, size[1] / 2, size[2]
        v = [(-x, -y, 0), (x, -y, 0), (x, y, 0), (-x, y, 0), (-x, -y, z), (x, -y, z), (x, y, z), (-x, y, z)]
        return self.mesh('box', v, [(0, 3, 2, 1), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)], mat, at, rot, parent, True, bevel)

    def lathe(self, profile, mat, at=(0, 0, 0), rot=(0, 0, 0), n=96, squash=(1, 1), wobble=None, parent=None, bevel=0, sub=0):
        """Turned on a wheel: profile is [(radius, height), ...]; radius 0 closes an end."""
        v, f, rings = [], [], []
        for r, z in profile:
            if r <= 1e-6:
                rings.append([len(v)]); v.append((0, 0, z)); continue
            ring = []
            for i in range(n):
                a = 2 * math.pi * i / n
                rr = r * (wobble(a, z) if wobble else 1)
                ring.append(len(v)); v.append((rr * math.cos(a) * squash[0], rr * math.sin(a) * squash[1], z))
            rings.append(ring)
        for a, b in zip(rings, rings[1:]):
            if len(a) == 1 and len(b) == 1: continue
            for i in range(n):
                j = (i + 1) % n
                if len(a) == 1: f.append((a[0], b[i], b[j]))
                elif len(b) == 1: f.append((a[i], a[j], b[0]))
                else: f.append((a[i], a[j], b[j], b[i]))
        return self.mesh('lathe', v, f, mat, at, rot, parent, True, bevel, sub)

    def cyl(self, r, h, mat, at=(0, 0, 0), rot=(0, 0, 0), n=64, bevel=0.015, top=None, parent=None):
        t = r if top is None else top
        return self.lathe([(0, 0), (r, 0), (t, h), (0, h)], mat, at, rot, n, parent=parent, bevel=bevel)

    def ball(self, r, mat, at=(0, 0, 0), scale=(1, 1, 1), lump=0.0, freq=2.0, seed=0, rot=(0, 0, 0), parent=None, detail=4):
        bm = bmesh.new()
        bmesh.ops.create_icosphere(bm, subdivisions=detail, radius=1)
        for v in bm.verts:
            d = 1 + (lump * noise.fractal(v.co * freq + Vector((seed * 7.3, seed * 3.1, seed)), 1.0, 2.0, 4) if lump else 0)
            v.co = Vector((v.co.x * scale[0], v.co.y * scale[1], v.co.z * scale[2])) * (d * r)
        m = bpy.data.meshes.new('ball'); bm.to_mesh(m); bm.free()
        o = bpy.data.objects.new('ball', m); self.scene.collection.objects.link(o)
        return self._own(o, mat, at, rot, parent, True, 0, 0)

    def tube(self, pts, r, mat, at=(0, 0, 0), rot=(0, 0, 0), closed=False, taper=None, parent=None, res=12):
        c = bpy.data.curves.new('tube', 'CURVE')
        c.dimensions, c.bevel_depth, c.bevel_resolution, c.resolution_u, c.use_fill_caps = '3D', r, 6, res, True
        s = c.splines.new('BEZIER'); s.bezier_points.add(len(pts) - 1); s.use_cyclic_u = closed
        for i, (b, p) in enumerate(zip(s.bezier_points, pts)):
            b.co, b.handle_left_type, b.handle_right_type = p, 'AUTO', 'AUTO'
            if taper: b.radius = taper[i]
        o = bpy.data.objects.new('tube', c); self.scene.collection.objects.link(o)
        o.data.materials.append(mat)
        o.location, o.rotation_euler, o.parent = at, [R(a) for a in rot], parent or self.spin
        return o

    def plate(self, outline, h, mat, at=(0, 0, 0), rot=(0, 0, 0), bevel=0.01, parent=None, soft=True):
        """A flat shape with a thickness: outline is [(x, y), ...]."""
        n = len(outline)
        v = [(x, y, 0) for x, y in outline] + [(x, y, h) for x, y in outline]
        f = [tuple(range(n))[::-1], tuple(range(n, 2 * n))] + [(i, (i + 1) % n, (i + 1) % n + n, i + n) for i in range(n)]
        return self.mesh('plate', v, f, mat, at, rot, parent, soft, bevel)

    def sheet(self, w, h, mat, bend=lambda u, v: 0.0, at=(0, 0, 0), rot=(0, 0, 0), nx=40, ny=60, thick=0.004, parent=None):
        """Paper lying down: w wide (x), h long (y), lifted by bend(u, v); carries a picture right way up from above."""
        vs, fs = [], []
        for j in range(ny + 1):
            for i in range(nx + 1):
                u, t = i / nx, j / ny
                vs.append(((u - .5) * w, (t - .5) * h, bend(u, t)))
        for j in range(ny):
            for i in range(nx):
                a = j * (nx + 1) + i
                fs.append((a, a + 1, a + nx + 2, a + nx + 1))
        o = self.mesh('sheet', vs, fs, mat, at, rot, parent)
        uv = o.data.uv_layers.new(name='UVMap')
        for l in o.data.loops:
            i = l.vertex_index
            uv.data[l.index].uv = ((i % (nx + 1)) / nx, (i // (nx + 1)) / ny)
        if thick:
            s = o.modifiers.new('t', 'SOLIDIFY'); s.thickness, s.offset = thick, -1
        return o

    def words(self, text, size, mat, at=(0, 0, 0), rot=(90, 0, 0), depth=0.01, font=None, align='CENTER', parent=None):
        c = bpy.data.curves.new('words', 'FONT')
        c.body, c.size, c.extrude, c.align_x, c.align_y = text, size, depth, align, 'CENTER'
        if font: c.font = bpy.data.fonts.load(font)
        o = bpy.data.objects.new('words', c); self.scene.collection.objects.link(o)
        o.data.materials.append(mat)
        o.location, o.rotation_euler, o.parent = at, [R(a) for a in rot], parent or self.spin
        return o

    # ── a bank card ──
    def card(self, front, back, edge, clear=None, width=3.2, thick=.034, at=(0, 0, 1.2), rough=.34, coat=.35):
        """A card standing up, facing the camera: front and back are pictures (their alpha is really see-through).
        `clear`: (left, right, top), the see-through corner in card widths and heights seen from the front: its edge is clear too."""
        h, r = width * 54 / 85.6, width * 3.18 / 85.6
        g = self.group('card', at)
        pts = []
        for cx, cz, a0 in ((width / 2 - r, h / 2 - r, 0), (-width / 2 + r, h / 2 - r, 90), (-width / 2 + r, -h / 2 + r, 180), (width / 2 - r, -h / 2 + r, 270)):
            pts += [(cx + r * math.cos(R(a0 + i * 9)), cz + r * math.sin(R(a0 + i * 9))) for i in range(11)]
        n = len(pts)
        for side, picture in ((-1, front), (1, back)):
            o = self.mesh('face', [(x, side * thick / 2, z) for x, z in pts], [tuple(range(n))], self.printed(picture, rough, coat), parent=g, soft=False)
            uv = o.data.uv_layers.new(name='UVMap')
            for l in o.data.loops:
                x, z = pts[l.vertex_index]
                uv.data[l.index].uv = (.5 - side * x / width, .5 + z / h)
        rim = [(x, y * thick / 2, z) for y in (-1, 1) for x, z in pts]
        faces = [(i, (i + 1) % n, (i + 1) % n + n, i + n) for i in range(n)]
        def is_clear(i):
            x, z = (pts[i][0] + pts[(i + 1) % n][0]) / 2 / width + .5, .5 - (pts[i][1] + pts[(i + 1) % n][1]) / 2 / h
            return clear and clear[0] <= x <= clear[1] and z >= clear[2]
        self.mesh('rim', rim, [f for i, f in enumerate(faces) if not is_clear(i)], edge, parent=g)
        if clear:
            self.mesh('clear rim', rim, [f for i, f in enumerate(faces) if is_clear(i)], self.mat('clear edge', '#8f8780', .12, coat=1, alpha=.55), parent=g)
        self.card_size = (width, h, thick)
        return g

    def chip(self, parent, u, v, w=.41, h=.33):
        """The gold contact plate; (u, v) is its middle, in card widths and heights from the top left of the front."""
        W, H, T = self.card_size
        g = self.group('chip', ((u - .5) * W, -T / 2, (.5 - v) * H), (90, 0, 0), parent)
        gold = self.mat('chip gold', '#f0bd58', .3, .55, coat=.6, bump=.05, bump_scale=80)
        cut = self.mat('chip cut', '#5e4212', .5, .6)
        c = .05
        self.plate([(sx * (w / 2 - c) + c * math.cos(R(d + i * 15)), sy * (h / 2 - c) + c * math.sin(R(d + i * 15)))
                    for sx, sy, d in ((1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270)) for i in range(7)], .008, gold, bevel=.002, parent=g)
        a, b, y = w * .17, w / 2, h / 6
        for line in ([(-a, h / 2), (-a, y * 1.5), (-a * 1.25, y), (-a * 1.25, -y), (-a, -y * 1.5), (-a, -h / 2)], [(a, h / 2), (a, y * 1.5), (a * 1.25, y), (a * 1.25, -y), (a, -y * 1.5), (a, -h / 2)],
                     [(-b, y), (-a * 1.25, y)], [(-b, -y), (-a * 1.25, -y)], [(a * 1.25, y), (b, y)], [(a * 1.25, -y), (b, -y)]):
            for (x0, y0), (x1, y1) in zip(line, line[1:]):
                d = math.hypot(x1 - x0, y1 - y0)
                self.box((d + .004, .006, .0015), cut, ((x0 + x1) / 2, (y0 + y1) / 2, .0078), (0, 0, math.degrees(math.atan2(y1 - y0, x1 - x0))), 0, g)
        return g

    # ── materials ──
    def mat(self, key, colour='#888888', rough=.5, metal=0, coat=0, sss=0, sss_colour=None, trans=0, ior=1.45, emit=None, power=0,
            vary=None, scale=4.0, bump=0.0, bump_scale=30.0, stretch=(1, 1, 1), image=None, alpha=1, sheen=0):
        """vary: a second colour blended in by noise; stretch pulls that noise into grain (wood, brushed metal)."""
        if key in self.mats: return self.mats[key]
        m = bpy.data.materials.new(key); m.use_nodes = True
        nt = m.node_tree; N, L = nt.nodes, nt.links
        p = next(n for n in N if n.type == 'BSDF_PRINCIPLED') if any(n.type == 'BSDF_PRINCIPLED' for n in N) else N.new('ShaderNodeBsdfPrincipled')
        if not p.outputs[0].is_linked:
            out = next((n for n in N if n.type == 'OUTPUT_MATERIAL'), None) or N.new('ShaderNodeOutputMaterial')
            L.new(p.outputs[0], out.inputs[0])
        I = p.inputs
        I['Base Color'].default_value = rgb(colour)
        I['Roughness'].default_value, I['Metallic'].default_value, I['IOR'].default_value = rough, metal, ior
        I['Coat Weight'].default_value, I['Coat Roughness'].default_value = coat, .06
        I['Subsurface Weight'].default_value, I['Subsurface Scale'].default_value = sss, .08
        I['Transmission Weight'].default_value, I['Alpha'].default_value, I['Sheen Weight'].default_value = trans, alpha, sheen
        if emit:
            I['Emission Color'].default_value, I['Emission Strength'].default_value = rgb(emit), power
        if vary or bump:
            tc, mp = N.new('ShaderNodeTexCoord'), N.new('ShaderNodeMapping')
            mp.inputs['Scale'].default_value = stretch
            L.new(tc.outputs['Object'], mp.inputs[0])
        if vary:
            n, r = N.new('ShaderNodeTexNoise'), N.new('ShaderNodeValToRGB')
            n.inputs['Scale'].default_value, n.inputs['Detail'].default_value, n.inputs['Roughness'].default_value = scale, 8, .62
            r.color_ramp.elements[0].position, r.color_ramp.elements[1].position = .34, .68
            r.color_ramp.elements[0].color, r.color_ramp.elements[1].color = rgb(colour), rgb(vary)
            L.new(mp.outputs[0], n.inputs['Vector']); L.new(n.outputs[0], r.inputs[0]); L.new(r.outputs[0], I['Base Color'])
        if image:
            t = N.new('ShaderNodeTexImage'); t.image = bpy.data.images.load(image); t.interpolation = 'Cubic'
            L.new(t.outputs['Color'], I['Base Color'])
        if bump:
            n, b = N.new('ShaderNodeTexNoise'), N.new('ShaderNodeBump')
            n.inputs['Scale'].default_value, n.inputs['Detail'].default_value = bump_scale, 6
            b.inputs['Strength'].default_value, b.inputs['Distance'].default_value = bump, .02
            L.new(mp.outputs[0], n.inputs['Vector']); L.new(n.outputs[0], b.inputs['Height']); L.new(b.outputs[0], I['Normal'])
        self.mats[key] = m
        return m

    def printed(self, picture, rough=.4, coat=.3):
        """Ink on plastic: the picture's colours, clear where the picture is clear."""
        m = self.mat('print ' + os.path.basename(picture), '#ffffff', rough, coat=coat, image=picture)
        t = next(n for n in m.node_tree.nodes if n.type == 'TEX_IMAGE')
        p = next(n for n in m.node_tree.nodes if n.type == 'BSDF_PRINCIPLED')
        m.node_tree.links.new(t.outputs['Alpha'], p.inputs['Alpha'])
        return m

    def glow(self, mat, power):
        next(n for n in mat.node_tree.nodes if n.type == 'BSDF_PRINCIPLED').inputs['Emission Strength'].default_value = power

    def label(self, name):
        return os.path.join(HERE, 'out', 'labels', name + '.png')

    # ── light ──
    def light(self, name, kind, at, power, colour='#ffffff', size=1.0, to=(0, 0, .5), parent=None, blend=.6, angle=60):
        d = bpy.data.lights.new(name, kind); d.energy, d.color = power, rgb(colour)[:3]
        if kind == 'AREA': d.size = size
        elif kind == 'SPOT': d.spot_size, d.spot_blend, d.shadow_soft_size = R(angle), blend, size
        else: d.shadow_soft_size = size
        o = bpy.data.objects.new(name, d); self.scene.collection.objects.link(o)
        o.parent, o.location = parent or self.root, at
        o.rotation_euler = (Vector(to) - Vector(at)).to_track_quat('-Z', 'Y').to_euler()
        self.lights[name] = o
        return o

    def studio(self, key=420, fill=130, rim=300, world=.35, tint='#fff1dc'):
        """A big soft window on the left, a weak one on the right, a rim behind: reads well on light and dark pages."""
        self.light('key', 'AREA', (-4, -4.2, 6), key, tint, 3.2)
        self.light('fill', 'AREA', (5, -3, 3), fill, '#dfe9ff', 4)
        self.light('rim', 'AREA', (1.5, 5, 4.5), rim, '#ffffff', 2.4)
        w = bpy.data.worlds.new('w'); self.scene.world = w; w.use_nodes = True
        bg = next((n for n in w.node_tree.nodes if n.type == 'BACKGROUND'), None)
        bg.inputs[0].default_value, bg.inputs[1].default_value = rgb('#cfd6e4'), world

    def camera(self, height=25, dist=11, look=(0, 0, .75), width=3.9, lens=70):
        """`width`: how many units fit across the picture at the object."""
        c = bpy.data.cameras.new('cam'); o = bpy.data.objects.new('cam', c); self.scene.collection.objects.link(o)
        a = R(height)
        o.location = (0, look[1] - dist * math.cos(a), look[2] + dist * math.sin(a))
        o.rotation_euler = (Vector(look) - o.location).to_track_quat('-Z', 'Y').to_euler()
        c.sensor_width = 36; c.lens = 36 * dist / width
        self.scene.camera = o

    def ground(self):
        """Light bouncing up from a table nobody sees. The shadow under the round base never changes as it turns,
        so the page draws that itself (.ksm in keepsake-scenes.css): the pictures stay clean and small."""
        o = self.mesh('ground', [(-9, -9, 0), (9, -9, 0), (9, 9, 0), (-9, 9, 0)], [(0, 1, 2, 3)], self.mat('groundm', '#cfc6b8', .9), parent=self.root)
        o.visible_camera = False
        o.location.z = -.002

    # ── render ──
    def setup(self, px, samples):
        s = self.scene
        s.render.engine = 'CYCLES'
        prefs = bpy.context.preferences.addons['cycles'].preferences
        prefs.compute_device_type = 'METAL'; prefs.get_devices()
        for d in prefs.devices: d.use = d.type == 'METAL'
        c = s.cycles
        c.device, c.samples, c.use_denoising, c.denoiser = 'GPU', samples, True, 'OPENIMAGEDENOISE'
        c.use_adaptive_sampling, c.adaptive_threshold, c.max_bounces, c.transparent_max_bounces = True, .02, 8, 16
        c.sample_clamp_indirect = 4
        c.film_transparent_glass = False
        r = s.render
        r.film_transparent, r.resolution_x, r.resolution_y, r.resolution_percentage = True, px, px, 100
        r.image_settings.file_format, r.image_settings.color_mode = 'PNG', 'RGBA'
        r.use_persistent_data = True
        s.view_settings.view_transform = 'AgX'
        s.view_settings.look = 'AgX - Medium High Contrast'

    def shot(self, path):
        self.scene.render.filepath = path
        bpy.ops.render.render(write_still=True)

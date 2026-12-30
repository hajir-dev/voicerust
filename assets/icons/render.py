"""Models and renders the voice icons. Everything is built here from basic shapes.
blender -b --factory-startup -P assets/icons/render.py -- OUT_FOLDER [size] [samples] [names...]"""
import bpy, bmesh, math, os, random, sys
from mathutils import Vector, Euler, Matrix, noise
args = sys.argv[sys.argv.index("--") + 1:]
OUT, SIZE, SAMPLES = args[0], int((args + [0, 256])[1] if len(args) > 1 else 256), int(args[2]) if len(args) > 2 else 96
ONLY = args[3:]
D = bpy.data
def srgb(h):
    h = h.lstrip("#")
    return tuple(((int(h[i:i + 2], 16) / 255 + 0.055) / 1.055) ** 2.4 if int(h[i:i + 2], 16) > 10 else int(h[i:i + 2], 16) / 255 / 12.92 for i in (0, 2, 4)) + (1,)
def mat(color, metal=0, rough=0.4, coat=0, glow=0, glass=0, skin=0, bump=0, scale=8, color2=None, detail=6, brushed=False, sheen=0):
    m = D.materials.new("m"); m.use_nodes = True
    n, l = m.node_tree.nodes, m.node_tree.links
    p = n["Principled BSDF"]
    c = srgb(color)
    for k, v in {"Base Color": c, "Metallic": metal, "Roughness": rough, "Coat Weight": coat, "Coat Roughness": 0.05, "Transmission Weight": glass, "Subsurface Weight": skin, "Subsurface Scale": 0.12, "Sheen Weight": sheen}.items():
        if k in p.inputs: p.inputs[k].default_value = v
    if glow:
        p.inputs["Emission Color"].default_value = c; p.inputs["Emission Strength"].default_value = glow
    if bump or color2:
        co = n.new("ShaderNodeTexCoord"); t = n.new("ShaderNodeTexNoise")
        t.inputs["Scale"].default_value = scale; t.inputs["Detail"].default_value = detail
        src = co.outputs["Object"]
        if brushed:
            mp = n.new("ShaderNodeMapping"); mp.inputs["Scale"].default_value = (0.4, 6, 30); l.new(src, mp.inputs[0]); src = mp.outputs[0]
        l.new(src, t.inputs["Vector"])
        if color2:
            r = n.new("ShaderNodeValToRGB"); r.color_ramp.elements[0].position = 0.36; r.color_ramp.elements[1].position = 0.64
            r.color_ramp.elements[0].color = c; r.color_ramp.elements[1].color = srgb(color2)
            l.new(t.outputs[0], r.inputs[0]); l.new(r.outputs[0], p.inputs["Base Color"])
        if bump:
            b = n.new("ShaderNodeBump"); b.inputs["Strength"].default_value = bump; b.inputs["Distance"].default_value = 0.05
            l.new(t.outputs[0], b.inputs["Height"]); l.new(b.outputs[0], p.inputs["Normal"])
    return m
def done(o, m, smooth=True, bevel=0, sub=0):
    if m: o.data.materials.append(m)
    if bevel:
        b = o.modifiers.new("b", "BEVEL"); b.width = bevel; b.segments = 5; b.limit_method = "ANGLE"
    if sub:
        s = o.modifiers.new("s", "SUBSURF"); s.levels = s.render_levels = sub
    if smooth:
        for f in o.data.polygons: f.use_smooth = True
        if bevel: o.modifiers.new("w", "WEIGHTED_NORMAL")
    return o
def put(kind, loc, rot, **k):
    getattr(bpy.ops.mesh, "primitive_" + kind + "_add")(location=loc, rotation=[math.radians(a) for a in rot], **k)
    return bpy.context.object
def ball(loc, r, m, scale=(1, 1, 1), rot=(0, 0, 0), seg=64):
    o = put("uv_sphere", loc, rot, radius=r, segments=seg, ring_count=seg // 2); o.scale = scale; return done(o, m)
def box(loc, size, m, bevel=0.05, rot=(0, 0, 0)):
    o = put("cube", loc, rot, size=1); o.scale = size; bpy.ops.object.transform_apply(location=False, rotation=False); return done(o, m, bevel=bevel)
# Cylinders point at the camera unless rotated.
def tube(loc, r, h, m, bevel=0.03, rot=(90, 0, 0), r2=None, seg=96):
    o = put("cone", loc, rot, radius1=r, radius2=r if r2 is None else r2, depth=h, vertices=seg); return done(o, m, bevel=bevel)
def ring(loc, r, t, m, rot=(90, 0, 0), scale=(1, 1, 1)):
    o = put("torus", loc, rot, major_radius=r, minor_radius=t, major_segments=128, minor_segments=32); o.scale = scale; return done(o, m)
def mesh(verts, faces, m, sub=0, smooth=True):
    me = D.meshes.new("x"); me.from_pydata(verts, [], faces); me.update()
    o = D.objects.new("x", me); bpy.context.collection.objects.link(o)
    b = bmesh.new(); b.from_mesh(me); bmesh.ops.recalc_face_normals(b, faces=b.faces); b.to_mesh(me); b.free()
    return done(o, m, smooth=smooth, sub=sub)
def lathe(profile, m, loc=(0, 0, 0), rot=(0, 0, 0), seg=128):
    v, f, n = [], [], len(profile)
    for i in range(seg):
        a = 2 * math.pi * i / seg
        v += [(r * math.cos(a), r * math.sin(a), z) for r, z in profile]
    for i in range(seg):
        for j in range(n - 1):
            a, b = i * n + j, ((i + 1) % seg) * n + j
            f.append((a, b, b + 1, a + 1))
    o = mesh(v, f, m); o.location = loc; o.rotation_euler = [math.radians(a) for a in rot]; return o
def sweep(points, radii, m, seg=32):
    """Tube along points. Radii are (across, up) pairs."""
    v, f = [], []
    for i, p in enumerate(points):
        t = (Vector(points[min(i + 1, len(points) - 1)]) - Vector(points[max(i - 1, 0)])).normalized()
        side = Vector((0, 1, 0)); up = t.cross(side).normalized(); side = up.cross(t).normalized()
        a, b = radii[i]
        v += [tuple(Vector(p) + side * a * math.cos(q) + up * b * math.sin(q)) for q in (2 * math.pi * k / seg for k in range(seg))]
    for i in range(len(points) - 1):
        for k in range(seg):
            f.append((i * seg + k, i * seg + (k + 1) % seg, (i + 1) * seg + (k + 1) % seg, (i + 1) * seg + k))
    f += [tuple(range(seg)), tuple(range(len(v) - seg, len(v)))]
    return mesh(v, f, m)
def shape(o, fn):
    """Moves every vertex in object space."""
    for x in o.data.vertices: x.co = fn(x.co.copy())
    o.data.update(); return o
def turn(objs, rot, loc=(0, 0, 0), size=1):
    e = D.objects.new("e", None); bpy.context.collection.objects.link(e)
    for o in objs:
        if o.parent is None: o.parent = e
    e.rotation_euler = [math.radians(a) for a in rot]; e.location = loc; e.scale = (size,) * 3
def new(): return [o for o in bpy.context.collection.objects if o.type in ("MESH", "CURVE") and not o.get("stage")]
def light(loc, size, power, color="#ffffff", at=(0, 0, 0)):
    a = D.lights.new("a", "AREA"); a.size = size; a.energy = power; a.color = srgb(color)[:3]
    o = D.objects.new("a", a); bpy.context.collection.objects.link(o); o.location = loc
    o.rotation_euler = (Vector(at) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
def stage(inner, outer, rim="#ffffff", key=420):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene; s.render.engine = "CYCLES"; s.cycles.samples = SAMPLES; s.cycles.use_denoising = True
    s.cycles.max_bounces = 10; s.render.resolution_x = s.render.resolution_y = SIZE; s.render.film_transparent = False
    s.render.image_settings.file_format = "PNG"; s.render.image_settings.color_mode = "RGB"
    s.view_settings.view_transform = "AgX"
    for look in ("AgX - Medium High Contrast", "Medium High Contrast"):
        try: s.view_settings.look = look; break
        except TypeError: pass
    w = D.worlds.new("w"); s.world = w; w.use_nodes = True
    w.node_tree.nodes["Background"].inputs[0].default_value = srgb("#8fa0b8"); w.node_tree.nodes["Background"].inputs[1].default_value = 0.22
    c = D.cameras.new("c"); c.lens = 85; o = D.objects.new("c", c); bpy.context.collection.objects.link(o); s.camera = o
    o.location = (0, -7.6, 0.55); o.rotation_euler = (Vector((0, 0, 0)) - o.location).to_track_quat("-Z", "Y").to_euler()
    light((-3.2, -4, 4.2), 2.6, key); light((3.8, -2.6, 1.2), 1.6, key * 0.35, "#cfe0ff"); light((1.5, 1.4, 3.4), 1.4, key * 0.75, rim); light((-2.6, 1.0, -1.6), 1.6, key * 0.25, rim)
    b = put("plane", (0, 1.9, 0), (90, 0, 0), size=12); b["stage"] = 1
    m = D.materials.new("bg"); m.use_nodes = True; n, l = m.node_tree.nodes, m.node_tree.links
    g = n.new("ShaderNodeTexGradient"); g.gradient_type = "SPHERICAL"; t = n.new("ShaderNodeTexCoord"); mp = n.new("ShaderNodeMapping")
    mp.inputs["Scale"].default_value = (0.42,) * 3; mp.inputs["Location"].default_value = (0, -0.12, 0)
    r = n.new("ShaderNodeValToRGB"); r.color_ramp.elements[0].color = srgb(outer); r.color_ramp.elements[1].color = tuple(v * 0.62 for v in srgb(inner)[:3]) + (1,); r.color_ramp.interpolation = "EASE"
    l.new(t.outputs["Object"], mp.inputs[0]); l.new(mp.outputs[0], g.inputs[0]); l.new(g.outputs[0], r.inputs[0])
    p = n["Principled BSDF"]; p.inputs["Roughness"].default_value = 0.7; p.inputs["Emission Strength"].default_value = 0.35
    l.new(r.outputs[0], p.inputs["Base Color"]); l.new(r.outputs[0], p.inputs["Emission Color"]); b.data.materials.append(m)
STEEL = lambda: mat("#c9ced6", 1, 0.22); DARK = lambda: mat("#17191d", 0.3, 0.35, 0.5)

def natural():
    stage("#7fae5b", "#13240f", "#f3ffd8")
    v, f, U, W = [], [], 48, 24
    for i in range(U + 1):
        u = i / U; w = 0.72 * math.sin(math.pi * u ** 0.8) ** 0.85 * (1 - 0.25 * u)
        for j in range(W + 1):
            t = j / W * 2 - 1
            vein = 0.03 * abs(math.sin((u * 9 - abs(t) * 2.3) * math.pi)) ** 0.35
            v.append((t * w, -0.28 * (1 - t * t) * 0 + 0.30 * abs(t) ** 1.3 * w * -1 - 0.35 * math.sin(math.pi * u) - vein * (abs(t) > 0.03), u * 2.5 - 1.2))
    for i in range(U):
        for j in range(W): f.append((i * (W + 1) + j, i * (W + 1) + j + 1, (i + 1) * (W + 1) + j + 1, (i + 1) * (W + 1) + j))
    o = mesh(v, f, mat("#3f9a2c", 0, 0.32, 0.5, skin=0.15, color2="#7cc443", scale=3, bump=0.15), sub=2)
    s = o.modifiers.new("t", "SOLIDIFY"); s.thickness = 0.03
    stem = mat("#a9cf6a", 0, 0.4, 0.3)
    sweep([(0, -0.42 * math.sin(math.pi * max(0, k / 30 * 1.12 - 0.16)) - 0.03 if k > 4 else 0.02, -1.62 + k * 0.088) for k in range(31)], [(0.05 - k * 0.0014,) * 2 for k in range(31)], stem)
    for x, z, r in ((-0.27, 0.32, 0.105), (0.24, -0.22, 0.13), (0.13, 0.62, 0.06), (-0.2, -0.42, 0.07)):
        ball((x, -0.52 + abs(x) * -0.12, z), r, mat("#ffffff", 0, 0.02, glass=1), (1, 0.55, 1))
    turn(new(), (8, 32, -14))
def clean():
    stage("#1fb4aa", "#04222c", "#b8fff6")
    chrome, gold = STEEL(), mat("#d9b26a", 1, 0.25)
    body = mat("#2b3038", 0.85, 0.3, 0.4, bump=0.08, scale=60)
    lathe([(0, -1.75), (0.28, -1.75), (0.31, -1.7), (0.36, -0.35), (0.42, -0.22), (0.42, -0.12)], body)
    for z in (-0.3, -0.12): ring((0, 0, z), 0.42, 0.035, gold, (0, 0, 0))
    ball((0, 0, 0.38), 0.4, mat("#0c0e11", 0.2, 0.6), (1, 1, 1.25))
    wire = mat("#e3e7ee", 1, 0.18)
    for k in range(18):
        a = math.radians(k * 10)
        ring((0, 0, 0.38), 0.45, 0.0085, wire, (90, 0, math.degrees(a)), (1, 1.22, 1))
    for k in range(-7, 8):
        z = k / 8; ring((0, 0, 0.38 + z * 0.55), 0.45 * math.sqrt(1 - z * z), 0.0085, wire, (0, 0, 0))
    ring((0, 0, 0.38), 0.462, 0.03, chrome, (0, 0, 0)); ring((0, 0, -0.62), 0.375, 0.02, chrome, (0, 0, 0))
    box((0, -0.36, -0.82), (0.09, 0.05, 0.2), chrome, 0.02); ball((0, -0.37, -0.5), 0.035, mat("#14f0d2", glow=3))
    turn(new(), (6, 28, 12), (0.02, 0, 0.16), 1.22)
def robot():
    stage("#6d4bf0", "#0e0930", "#c9b8ff")
    white, dark, eye = mat("#e8ebf2", 0.1, 0.25, 0.9), mat("#07080c", 0, 0.08, 1), mat("#12dcf5", glow=2.6)
    steel = STEEL(); o = box((0, 0, 0), (1.62, 1.2, 1.25), white, 0.36)
    o.modifiers["b"].segments = 14
    v = box((0, -0.5, 0.08), (1.28, 0.32, 0.66), dark, 0.2); v.modifiers["b"].segments = 12
    for x in (-0.31, 0.31):
        e = tube((x, -0.672, 0.1), 0.125, 0.03, eye, 0.01); e.scale = (1, 1.35, 1)
        tube((x * 2.83, 0, 0), 0.27, 0.2, steel, 0.05, (0, 90, 0)); tube((x * 3.12, 0, 0), 0.17, 0.12, mat("#7d5cff", 0.2, 0.25, 0.8), 0.04, (0, 90, 0))
    for k in range(5): box((-0.2 + k * 0.1, -0.6, -0.42), (0.045, 0.05, 0.13), dark, 0.015)
    tube((0, 0, 0.75), 0.13, 0.16, steel, 0.03, (0, 0, 0)); tube((0, 0, 0.98), 0.03, 0.4, steel, 0.005, (0, 0, 0)); ball((0, 0, 1.2), 0.11, mat("#ff2f78", glow=1.6))
    turn(new(), (4, 0, 20), (0, 0, -0.24), 1.16)
def radio():
    stage("#e9964a", "#3a1208", "#ffd9a8")
    wood = mat("#7a3a17", 0, 0.3, 0.8, color2="#b56a30", scale=2.2, bump=0.05, brushed=True); cream, brass = mat("#f1e3c4", 0, 0.35, 0.5), mat("#d8a84e", 1, 0.22)
    box((0, 0, 0), (2.1, 0.75, 1.3), wood, 0.16); box((0, -0.36, 0), (1.86, 0.08, 1.08), cream, 0.08)
    tube((-0.42, -0.4, -0.03), 0.43, 0.06, brass, 0.02); tube((-0.42, -0.43, -0.03), 0.385, 0.05, mat("#33201a", 0, 0.8), 0.01)
    for k in range(-5, 6):
        h = 2 * math.sqrt(max(0, 0.38 ** 2 - (k * 0.068) ** 2)); box((-0.42 + k * 0.068, -0.462, -0.03), (0.024, 0.02, h), brass, 0.006)
    tube((0.5, -0.41, 0.2), 0.27, 0.05, brass, 0.02); tube((0.5, -0.435, 0.2), 0.235, 0.04, mat("#fff2cf", 0, 0.4, 1, glow=0.7), 0.01)
    for k in range(9):
        a = math.radians(-120 + k * 30); box((0.5 + 0.19 * math.sin(a), -0.46, 0.2 + 0.19 * math.cos(a)), (0.012, 0.01, 0.05), mat("#3a1f14"), 0, (0, math.degrees(a), 0))
    box((0.55, -0.47, 0.265), (0.02, 0.015, 0.2), mat("#e0321f", 0, 0.3, 1), 0.004, (0, 38, 0))
    for x in (0.28, 0.72): tube((x, -0.46, -0.3), 0.11, 0.16, brass, 0.03); box((x, -0.545, -0.255), (0.02, 0.01, 0.08), DARK(), 0)
    sweep([(0.75, 0.15, 0.62), (0.2, 0.2, 1.35)], [(0.022, 0.022)] * 2, STEEL()); ball((0.2, 0.2, 1.35), 0.05, STEEL())
    for x in (-0.75, 0.75): tube((x, 0, -0.7), 0.09, 0.12, brass, 0.02, (0, 0, 0))
    turn(new(), (6, 0, 17), (0, 0, -0.26), 1.1)
def echo():
    stage("#164f9f", "#020817", "#9fd8ff")
    ball((0, -0.75, 0), 0.3, mat("#eaf8ff", 1, 0.06))
    for k in range(4):
        r = 0.52 + k * 0.235; c = ["#7df3ff", "#22c4ff", "#157cf0", "#1348c4"][k]; y = -0.55 + k * 0.3
        ring((0, y, 0), r, 0.05, mat(c, 0, 0.1, 1, glow=[1.3, 0.9, 0.6, 0.45][k])); ring((0, y + 0.03, 0), r + 0.07, 0.03, STEEL())
    turn(new(), (9, 0, 15), (0, 0, 0), 1.0)
def bass():
    stage("#b81a46", "#180210", "#ff9db4")
    steel, rubber, black = mat("#b7bdc8", 1, 0.25), mat("#101114", 0, 0.5, 0.3), mat("#0b0c0e", 0.2, 0.4, 0.4)
    # Profiles run between centre and edge. Positive heights point at the viewer.
    R = (90, 0, 0)
    lathe([(0.78, -0.3), (0.78, 0.0), (1.02, 0.0), (1.03, 0.03), (1.14, 0.03), (1.17, 0.0), (1.17, -0.26), (1.0, -0.4)], steel, (0, 0.06, 0), R)
    lathe([(1.03, 0.0), (1.02, 0.04), (0.97, 0.13), (0.9, 0.17), (0.83, 0.14), (0.78, 0.04), (0.76, 0.0)], rubber, (0, 0.06, 0), R)
    lathe([(0.78, 0.02), (0.7, -0.1), (0.58, -0.26), (0.46, -0.4), (0.36, -0.5), (0.0, -0.5)], mat("#34373e", 0.35, 0.4, 0.3, bump=0.5, scale=40), (0, 0.06, 0), R)
    for q in (0.68, 0.57, 0.46): ring((0, 0.06 + (0.78 - q) * 1.16, 0), q, 0.012, mat("#565b66", 0.8, 0.3))
    ball((0, 0.42, 0), 0.37, mat("#e01f50", 0.85, 0.18, 1), (1, 0.8, 1)); ring((0, 0.4, 0), 0.38, 0.028, steel)
    for k in range(8):
        a = math.radians(22.5 + k * 45); x, z = 1.095 * math.cos(a), 1.095 * math.sin(a)
        tube((x, 0.08, z), 0.052, 0.05, black, 0.012); box((x, 0.05, z), (0.055, 0.01, 0.014), steel, 0, (0, k * 30, 0))
    turn(new(), (10, 0, 24), (0, 0, 0), 1.08)
def helium():
    stage("#8b5be0", "#1a0b3a", "#ffc4ee")
    pink = mat("#ff3f9f", 0, 0.08, 1, skin=0.25)
    o = ball((0, 0, 0.28), 0.86, pink, seg=96); shape(o, lambda c: Vector((c.x * (1 + 0.10 * min(0, c.z) * 1.0), c.y * (1 + 0.10 * min(0, c.z)), c.z * 1.12 - 0.16 * max(0, -c.z - 0.35) ** 1.2)))
    lathe([(0.0, 0.06), (0.05, 0.05), (0.05, 0.0), (0.09, -0.06), (0.14, -0.11), (0.12, -0.12), (0.0, -0.05)], pink, (0, 0, -0.76))
    ring((0, 0, -0.75), 0.052, 0.022, pink, (0, 0, 0))
    sweep([(0.10 * math.sin(k * 0.42), 0.03 * math.cos(k * 0.5), -0.82 - k * 0.045) for k in range(24)], [(0.0105,) * 2] * 24, mat("#ffffff", 0, 0.5))
    turn(new(), (0, 12, 0), (0.02, 0, 0.12), 1.0)
def distortion():
    stage("#d9562b", "#2a0a06", "#ffcfa0")
    paint, steel, dark = mat("#f0681c", 0.55, 0.28, 1, bump=0.06, scale=90), STEEL(), DARK()
    box((0, 0, 0), (1.35, 0.55, 2.0), paint, 0.12); box((0, -0.27, 0.42), (1.12, 0.03, 0.86), mat("#1b1c20", 0.2, 0.4, 0.6), 0.05)
    for k, (x, z, a) in enumerate(((-0.33, 0.58, -40), (0.33, 0.58, 35), (0, 0.2, 100))):
        tube((x, -0.31, z), 0.185, 0.05, steel, 0.015); t = tube((x, -0.42, z), 0.155, 0.22, dark, 0.03, r2=0.135, seg=20)
        r = math.radians(a); box((x + 0.08 * math.sin(r), -0.535, z + 0.08 * math.cos(r)), (0.025, 0.012, 0.13), mat("#ffffff", glow=0.6), 0, (0, a, 0))
    ball((0, -0.3, -0.22), 0.055, mat("#ff1a0c", glow=4)); ring((0, -0.29, -0.22), 0.065, 0.018, steel)
    tube((0, -0.3, -0.62), 0.21, 0.06, steel, 0.02, seg=6); tube((0, -0.36, -0.62), 0.14, 0.12, steel, 0.02); tube((0, -0.45, -0.62), 0.12, 0.1, steel, 0.045)
    for s in (-1, 1): tube((s * 0.74, 0, 0.25), 0.13, 0.16, steel, 0.02, (0, 90, 0), seg=6); tube((s * 0.9, 0, 0.25), 0.09, 0.3, dark, 0.03, (0, 90, 0)); sweep([(s * (1.0 + 0.5 * k / 12), 0, 0.25 - 0.9 * (k / 12) ** 2) for k in range(13)], [(0.045,) * 2] * 13, dark)
    for x in (-0.57, 0.57):
        for z in (-0.9, 0.9): tube((x, -0.275, z), 0.035, 0.03, steel, 0.008)
    turn(new(), (-14, 0, 20), (0, 0, 0), 1.0)
def monster():
    stage("#4f8f33", "#0a1606", "#e3ff9a")
    skin = mat("#4d8a26", 0, 0.42, 0.35, skin=0.15, color2="#8fc13f", scale=4, bump=0.7, detail=10); horn = mat("#d8c79a", 0, 0.35, 0.4, color2="#8a734a", scale=5, bump=0.3)
    o = ball((0, 0, 0), 1, skin, seg=128)
    def f(c):
        brow = 0.2 * math.exp(-((c.z - 0.36) / 0.13) ** 2) * (c.y < 0) * max(0, -c.y); jaw = 0.05 * math.exp(-((c.z + 0.5) / 0.3) ** 2)
        lump = 0.05 * noise.noise(c * 3.1); d = c.normalized(); s = 1 + brow + jaw + lump
        eye = sum(math.exp(-(((c.x - x) / 0.2) ** 2 + ((c.z - 0.13) / 0.15) ** 2)) for x in (-0.36, 0.36)) * (c.y < 0) * 0.16
        mouth = math.exp(-((c.z + 0.36 - 0.22 * c.x * c.x) / 0.11) ** 2 - (c.x / 0.52) ** 6) * (c.y < 0) * 0.34
        return Vector((d.x * s * 0.98, d.y * (s * 0.9 - eye - mouth), d.z * s * 0.95))
    shape(o, f)
    for x in (-0.35, 0.35):
        ball((x, -0.66, 0.13), 0.175, mat("#ffd21f", 0, 0.08, 1, glow=0.7)); ball((x * 0.97, -0.815, 0.12), 0.07, mat("#090500", 0, 0.05, 1), (0.42, 0.5, 1.35))
        s = 1 if x > 0 else -1
        lid = ball((x, -0.665, 0.17), 0.2, skin, rot=(0, 0, 0)); shape(lid, lambda c, s=s: Vector((c.x, c.y, max(c.z, 0.03 - s * c.x * 0.55))))
        sweep([(s * (0.5 + 0.34 * math.sin(k / 14 * 1.7)), -0.05 - 0.25 * (k / 14) ** 2, 0.66 + 0.68 * k / 14) for k in range(15)], [(0.2 * (1 - k / 14.6) ** 0.8 + 0.004,) * 2 for k in range(15)], horn)
        e = ball((s * 1.0, 0.1, 0.12), 0.24, skin, (1.35, 0.4, 0.75), (0, -25 * s, 0))
    tooth = mat("#fff6dd", 0, 0.2, 0.8)
    for x, h, u in ((-0.3, 0.27, 1), (0.3, 0.27, 1), (-0.12, 0.13, -1), (0.0, 0.12, -1), (0.12, 0.13, -1), (-0.21, 0.13, -1), (0.21, 0.13, -1)):
        put("cone", (x, -0.82 + abs(x) * 0.22, -0.36 + 0.22 * x * x + (-0.0 if u > 0 else 0.03)), (0 if u > 0 else 180, 0, 0), radius1=0.06, radius2=0.006, depth=h, vertices=32); done(bpy.context.object, tooth)
    for x in (-0.09, 0.09): ball((x, -0.93, -0.1), 0.035, mat("#1b2a0c", 0, 0.7), (0.7, 0.6, 1.1))
    turn(new(), (4, 0, 14), (0, 0, -0.16), 1.04)
def chipmunk():
    stage("#e7a24a", "#3b1806", "#ffe2b0")
    F = dict(rough=0.75, sheen=0.6, bump=0.9, scale=55, detail=4)
    fur, cream, dark = mat("#a9591f", color2="#c97b36", **F), mat("#f6dfbb", color2="#fff0d6", **F), mat("#3a1b0b", color2="#54290f", **F)
    ball((0, 0, 0.08), 0.9, fur, (1.0, 0.92, 0.95), seg=96)
    for s in (-1, 1):
        ball((s * 0.58, 0.02, 0.8), 0.28, fur, (1, 0.5, 1.1), (0, 18 * s, 0)); ball((s * 0.58, -0.1, 0.8), 0.18, mat("#e9a58c", 0, 0.6, skin=0.3), (1, 0.4, 1.1), (0, 18 * s, 0))
        ball((s * 0.43, -0.5, -0.24), 0.46, cream, (1.05, 0.88, 0.86), seg=96)
        ball((s * 0.36, -0.74, 0.28), 0.19, cream, (1.15, 0.5, 1.25)); ball((s * 0.355, -0.815, 0.27), 0.145, mat("#120805", 0, 0.03, 1)); ball((s * 0.355 - 0.045, -0.945, 0.33), 0.034, mat("#ffffff", glow=5))
        ball((s * 0.6, -0.52, 0.42), 0.1, dark, (0.8, 0.6, 3.0), (0, -28 * s, 0))
        for k in (-1, 0, 1): sweep([(s * (0.3 + 0.62 * t / 8), -0.93 + 0.03 * t, -0.14 + k * 0.05 * (1 + t / 4)) for t in range(9)], [(0.006 * (1 - t / 10),) * 2 for t in range(9)], mat("#fff8ea", 0, 0.4))
    ball((0, -0.42, 0.72), 0.13, dark, (0.8, 1.6, 2.2), (28, 0, 0)); ball((0, -0.76, -0.1), 0.25, cream, (1.1, 0.9, 0.8))
    ball((0, -0.985, 0.02), 0.095, mat("#5a2414", 0, 0.15, 1), (1.25, 0.75, 0.85))
    for x in (-0.057, 0.057): box((x, -0.9, -0.36), (0.105, 0.07, 0.24), mat("#fffaf0", 0, 0.15, 1), 0.03)
    turn(new(), (2, 0, 14), (0, 0, -0.07), 1.14)
def underwater():
    stage("#1793b3", "#02202f", "#9ff3ff")
    brass, copper = mat("#c98f3c", 1, 0.26, bump=0.15, scale=7, color2="#e0b059"), mat("#a85f30", 1, 0.3, bump=0.2, scale=6, color2="#c98050")
    ball((0, 0, 0.12), 0.95, copper, (1, 1, 1.04), seg=96); lathe([(0.6, -0.6), (0.72, -0.72), (1.0, -0.9), (1.12, -1.02), (1.12, -1.12), (0, -1.12)], brass)
    ring((0, 0, -0.68), 0.7, 0.07, brass, (0, 0, 0))
    def port(rot, r):
        P = []
        P.append(tube((0, -0.9, 0), r * 1.28, 0.22, brass, 0.05)); P.append(ring((0, -1.02, 0), r * 1.08, 0.055, brass)); P.append(ball((0, -0.88, 0), r, mat("#0c2c38", 0, 0.03, 1), (1, 0.42, 1)))
        for k in range(8):
            a = math.radians(k * 45 + 22); P.append(tube((r * 1.2 * math.cos(a), -1.03, r * 1.2 * math.sin(a)), 0.045, 0.06, mat("#e8c274", 1, 0.2), 0.012, seg=6))
        if r > 0.4:
            for x in (-0.17, 0.17): P.append(sweep([(x, -1.13, -r), (x, -1.16, 0), (x, -1.13, r)], [(0.028,) * 2] * 3, brass))
        turn(P, rot, (0, 0, 0.14))
    port((0, 0, 0), 0.47); port((0, 0, 72), 0.26); port((0, 0, -72), 0.26); port((-62, 0, 0), 0.2)
    water = mat("#ffffff", 0, 0.0, glass=1)
    for x, z, r in ((-1.02, 0.95, 0.13), (-0.84, 1.2, 0.07), (1.0, 1.05, 0.1), (1.16, 0.72, 0.06)): ball((x, -0.7, z), r, water)
    turn([o for o in new() if o.parent is None] + [o for o in bpy.context.collection.objects if o.type == "EMPTY"], (3, 0, 22), (0, 0, 0.02), 0.94)
def cave():
    stage("#8a4513", "#2a0f04", "#ffcf8a", key=560)
    rock = mat("#8a7766", 0, 0.9, color2="#54463b", scale=2.6, bump=1.0, detail=12); random.seed(4)
    A, B = 160, 40
    def rim(a):
        """Arch: round on top, almost flat at the bottom."""
        x, z = 0.74 * math.cos(a), 0.8 * math.sin(a); z = max(z, -0.52 + 0.05 * math.sin(a * 9)); return x, z
    # Two rock frames behind each other give the tunnel depth.
    for depth, grow, seed in ((0.0, 1.0, 0), (0.75, 0.8, 7), (1.35, 0.62, 13)):
        v, f = [], []
        for i in range(A):
            a = 2 * math.pi * i / A; x0, z0 = rim(a)
            for j in range(B):
                t = j / (B - 1); k = grow * (1 + 2.0 * t); p = Vector((x0 * k, depth - 0.5 * math.sin(min(1, t * 2.2) * math.pi / 2) + 0.35 * (1 - t) ** 4, z0 * k))
                q = p * 1.5 + Vector((seed, seed, seed)); big = noise.fractal(q, 0.8, 2.1, 7); ridge = abs(noise.noise(q * 1.9))
                out = Vector((math.cos(a), 0, math.sin(a))); v.append(tuple(p + out * big * 0.12 * (1 if t < 0.5 else 0.6) + Vector((0, -0.34 * big - 0.22 * ridge, 0))))
        for i in range(A):
            for j in range(B - 1): f.append((i * B + j, ((i + 1) % A) * B + j, ((i + 1) % A) * B + j + 1, i * B + j + 1))
        mesh(v, f, rock)
    def spike(x, y, z, l, w, up):
        n = 16; P = [(x + 0.03 * noise.noise(Vector((x * 9, k * 0.4, 1))), y, z + (l if up else -l) * k / n) for k in range(n + 1)]
        sweep(P, [(w * (1 - k / (n + 0.3)) ** 0.85 * (1 + 0.25 * noise.noise(Vector((x * 5, k * 0.7, 3)))) + 0.004,) * 2 for k in range(n + 1)], rock)
    for x, l, w in ((-0.5, 0.42, 0.11), (-0.32, 0.62, 0.13), (-0.1, 0.4, 0.1), (0.1, 0.68, 0.13), (0.32, 0.45, 0.11), (0.5, 0.58, 0.12)): spike(x, 0.1, 0.92 - 0.35 * x * x, l, w, False)
    for x, l, w in ((-0.42, 0.34, 0.16), (-0.12, 0.2, 0.12), (0.36, 0.42, 0.17)): spike(x, 0.1, -0.66, l, w, True)
    for y, e in ((0.5, 34), (1.25, 16)):
        p = D.lights.new("p", "POINT"); p.energy = e; p.color = srgb("#ff9238")[:3]; p.shadow_soft_size = 0.2; o = D.objects.new("p", p); bpy.context.collection.objects.link(o); o.location = (0.05, y, -0.2)
def alien():
    stage("#7fc22e", "#0a200c", "#eaffb0")
    skin = mat("#a9c79a", 0, 0.32, 0.5, skin=0.35, color2="#7fa877", scale=2.5, bump=0.12)
    o = ball((0, 0, 0), 1, skin, seg=128)
    def f(c):
        w = 0.86 if c.z > 0 else 0.86 - 0.62 * (-c.z) ** 1.25; e = sum(math.exp(-(((c.x - x) / 0.26) ** 2 + ((c.z + 0.02) / 0.2) ** 2)) for x in (-0.4, 0.4)) * (c.y < 0) * 0.12
        return Vector((c.x * w, c.y * (w + 0.02 - e), c.z * (1.1 if c.z > 0 else 1.22) + 0.05))
    shape(o, f)
    for s in (-1, 1):
        e = ball((s * 0.36, -0.665, -0.02), 0.3, mat("#030405", 0, 0.03, 1), (1.12, 0.42, 0.68), (14, -32 * s, 24 * s))
        ball((s * 0.045, -0.8, -0.42), 0.02, mat("#3d5238", 0, 0.6), (0.7, 0.6, 1.4))
    sweep([(-0.13 + 0.026 * k, -0.62 - 0.02 * math.sin(k / 10 * math.pi), -0.66 - 0.018 * math.sin(k / 10 * math.pi)) for k in range(11)], [(0.02, 0.011 + 0.006 * math.sin(k / 10 * math.pi)) for k in range(11)], mat("#4f6a48", 0, 0.4, 0.4))
    sweep([(0, 0.12, -0.95), (0, 0.16, -1.7)], [(0.2, 0.2), (0.26, 0.26)], skin)
    turn(new(), (0, 0, 16), (0, 0, 0.1), 0.98)
def whisper():
    stage("#7d86b8", "#11132a", "#ffd9e4")
    lip = mat("#c22843", 0, 0.2, 0.9, skin=0.25, bump=0.25, scale=16); skin = mat("#e9b494", 0, 0.42, 0.15, skin=0.4, bump=0.12, scale=40)
    N = 60
    def line(up):
        P, Rr = [], []
        for k in range(N + 1):
            u = k / N * 2 - 1; e = max(0.0, 1 - abs(u) ** 2.4)
            if up: z = 0.17 * e + 0.05 * e * (math.exp(-((abs(u) - 0.24) / 0.17) ** 2) - 0.9 * math.exp(-(u / 0.11) ** 2)); h = 0.165 * e ** 0.8 * (1 - 0.2 * math.exp(-(u / 0.12) ** 2)) + 0.006
            else: z = -0.2 * e; h = 0.215 * e ** 0.75 + 0.006
            P.append((u * 1.1, -0.3 - 0.42 * e ** 0.9, z + 0.05 * abs(u) ** 2)); Rr.append((0.24 * e ** 0.7 + 0.01, h))
        return P, Rr
    for up in (True, False): sweep(*line(up), lip, seg=48)
    ball((0, 0.05, 0), 0.62, mat("#1d0509", 0, 0.8), (1.4, 0.45, 0.3))
    n = 26; P, Rr = [], []
    for k in range(n + 1):
        t = k / n; z = -1.75 + 2.45 * t; tip = max(0, (t - 0.9) / 0.1); r = 0.2 * math.sqrt(max(0.0, 1 - tip ** 2.2)) * (1 + 0.07 * math.exp(-((t - 0.45) / 0.07) ** 2)) + 0.002
        P.append((0.0, -1.02, z)); Rr.append((r * 0.92, r))
    sweep(P, Rr, skin, seg=48)
    nail = ball((0, -1.165, 0.44), 0.13, mat("#f7b9c4", 0, 0.12, 1), (0.92, 0.38, 1.3))
    for z in (-0.52, -0.58, -0.64): ring((0, -1.02, z), 0.198, 0.006, mat("#c98d70", 0, 0.6), (0, 0, 0))
    turn(new(), (2, 0, 14), (0, 0.2, 0.05), 0.98)
def cyborg():
    stage("#2b55d9", "#050a26", "#9fc4ff")
    skin, chrome, dark = mat("#e0a585", 0, 0.42, 0.15, skin=0.35, bump=0.1, scale=40), mat("#b9c2cf", 1, 0.2, bump=0.05, scale=5), mat("#14171d", 0.7, 0.35)
    def head(c):
        w = 0.78 if c.z > -0.1 else 0.78 - 0.24 * ((-c.z - 0.1) / 0.9) ** 1.3; e = sum(math.exp(-(((c.x - x) / 0.17) ** 2 + ((c.z - 0.1) / 0.12) ** 2)) for x in (-0.33, 0.33)) * (c.y < 0) * 0.15
        nose = 0.2 * math.exp(-(c.x / 0.11) ** 2) * math.exp(-((c.z + 0.17) / 0.2) ** 2) * (c.y < 0); br = 0.05 * math.exp(-((c.z - 0.3) / 0.09) ** 2) * (c.y < 0) * (abs(c.x) < 0.7)
        lips = 0.055 * math.exp(-(c.x / 0.2) ** 2) * (math.exp(-((c.z + 0.47) / 0.045) ** 2) + math.exp(-((c.z + 0.58) / 0.05) ** 2)) * (c.y < 0)
        return Vector((c.x * w, c.y * (0.9 - e) - nose - br - lips, c.z * 1.14))
    for side, m, grow in ((-1, skin, 0), (1, chrome, 0.012)):
        o = ball((0, 0, 0), 1, None, seg=192); b = bmesh.new(); b.from_mesh(o.data)
        bmesh.ops.bisect_plane(b, geom=b.verts[:] + b.edges[:] + b.faces[:], plane_co=(0.012 * side, 0, 0), plane_no=(side, 0, 0), clear_inner=True); b.to_mesh(o.data); b.free()
        for fc in o.data.polygons: fc.use_smooth = True
        shape(o, lambda c, g=grow: head(c) * (1 + g)); o.data.materials.append(m); s = o.modifiers.new("t", "SOLIDIFY"); s.thickness = 0.03
    o = ball((0, 0, 0), 0.97, dark, seg=96); shape(o, lambda c: head(c) * 0.985)
    ball((-0.27, -0.69, 0.11), 0.115, mat("#ffffff", 0, 0.1, 1)); ball((-0.265, -0.79, 0.11), 0.052, mat("#3a6ea8", 0, 0.1, 1), (1, 0.5, 1)); ball((-0.264, -0.815, 0.11), 0.026, mat("#050505", 0, 0.05, 1), (1, 0.5, 1))
    lid = ball((-0.27, -0.69, 0.115), 0.132, skin); shape(lid, lambda c: Vector((c.x, c.y, max(c.z, 0.045))))
    for r, y, m in ((0.21, -0.72, dark), (0.165, -0.77, chrome), (0.12, -0.8, dark)): tube((0.27, y, 0.11), r, 0.1, m, 0.02)
    ball((0.27, -0.84, 0.11), 0.075, mat("#ff1208", glow=4), (1, 0.6, 1)); ring((0.27, -0.85, 0.11), 0.095, 0.012, mat("#ff2a1a", glow=1.5))
    for z, w in ((-0.3, 0.3), (-0.42, 0.26), (-0.72, 0.2)): box((0.4, -0.63 + (-z) * 0.18, z), (w, 0.02, 0.02), dark, 0.006, (0, 0, 32))
    for x, y, z in ((0.17, -0.85, 0.55), (0.45, -0.62, 0.58), (0.1, -0.63, 0.88)): tube((x, y, z), 0.035, 0.04, dark, 0.01, (75, 0, 25), seg=6)
    tube((0.77, 0.05, 0.05), 0.2, 0.12, dark, 0.03, (0, 90, 0)); tube((0.83, 0.05, 0.05), 0.12, 0.08, mat("#2f8bff", glow=2.5), 0.03, (0, 90, 0)); ball((-0.79, 0.08, 0.02), 0.2, skin, (0.35, 0.65, 1.15))
    sweep([(0, 0.15, -0.9), (0, 0.2, -1.8)], [(0.36, 0.36), (0.42, 0.42)], chrome)
    turn(new(), (0, 0, 10), (0, 0, 0.02), 0.98)
ICONS = [natural, robot, radio, echo, bass, helium, distortion, monster, chipmunk, underwater, cave, alien, whisper, cyborg, clean]
for i, build in enumerate(ICONS):
    if ONLY and build.__name__ not in ONLY: continue
    build(); bpy.context.scene.render.filepath = os.path.join(OUT, f"{i:02}-{build.__name__}.png"); bpy.ops.render.render(write_still=True); print("ICON", build.__name__, flush=True)

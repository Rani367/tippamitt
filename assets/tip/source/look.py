"""Materials, light, camera and small image tools for Blender renders of Tip."""
import math, os
import bpy
import numpy as np
from mathutils import Vector
from shapes import *
from textures import iris_pixels, knit_height

# =================================================================== MATERIALS
class NT:
    """Small helper for writing shader maths."""
    def __init__(s, name):
        s.mat = bpy.data.materials.new(name)
        if not s.mat.node_tree: s.mat.use_nodes = True
        s.t = s.mat.node_tree; s.t.nodes.clear()
    def n(s, typ, ins=None, out=0, **kw):
        nd = s.t.nodes.new(typ)
        for k, v in kw.items(): setattr(nd, k, v)
        for k, v in (ins or {}).items():
            sk = nd.inputs[k]
            if isinstance(v, bpy.types.NodeSocket): s.t.links.new(v, sk)
            else: sk.default_value = v
        return nd.outputs[out] if len(nd.outputs) else nd
    def attr(s, name, vec=False): return s.n('ShaderNodeAttribute', out='Vector' if vec else 'Fac', attribute_name=name)
    def m(s, op, a, b=0., c=0.): return s.n('ShaderNodeMath', {0: a, 1: b, 2: c}, operation=op)
    def step(s, a, b, x): return s.n('ShaderNodeMapRange', {'Value': x, 'From Min': a, 'From Max': b}, interpolation_type='SMOOTHSTEP')
    def mix(s, f, a, b, mode='MIX'):
        nd = s.t.nodes.new('ShaderNodeMix'); nd.data_type = 'RGBA'; nd.blend_type = mode
        for k, v in ((0, f), (6, a), (7, b)):
            if isinstance(v, bpy.types.NodeSocket): s.t.links.new(v, nd.inputs[k])
            elif k: nd.inputs[k].default_value = (*v, 1) if len(v) == 3 else v
            else: nd.inputs[k].default_value = v
        return nd.outputs[2]
    def bsdf(s, col, rough=.6, spec=.3, sheen=0., sheen_col=(1, 1, 1), coat=0., normal=None, sss=0., emis=None, es=0.):
        d = {'Base Color': col if isinstance(col, bpy.types.NodeSocket) else (*col, 1), 'Roughness': rough, 'Specular IOR Level': spec,
             'Sheen Weight': sheen, 'Sheen Roughness': .45, 'Sheen Tint': (*sheen_col, 1), 'Coat Weight': coat, 'Coat Roughness': .04}
        if normal is not None: d['Normal'] = normal
        if sss: d.update({'Subsurface Weight': sss, 'Subsurface Radius': (.06, .025, .015), 'Subsurface Scale': 1.})
        if emis is not None: d.update({'Emission Color': emis if isinstance(emis, bpy.types.NodeSocket) else (*emis, 1), 'Emission Strength': es})
        return s.n('ShaderNodeBsdfPrincipled', d)
    def done(s, sh): s.n('ShaderNodeOutputMaterial', {'Surface': sh}); return s.mat

MATS = {}
def materials():
    # --- fur: one shader for the skin (h = 0) and the 12 shells
    t = NT("Tip fur"); rest = t.attr('rest', True); h = t.attr('h')
    vo = t.t.nodes.new('ShaderNodeTexVoronoi'); vo.inputs['Scale'].default_value = 105; t.t.links.new(rest, vo.inputs['Vector'])
    d = vo.outputs['Distance']; sx = t.n('ShaderNodeSeparateColor', {0: vo.outputs['Color']}); r1 = sx; r2 = sx.node.outputs[1]
    clump = t.n('ShaderNodeTexNoise', {'Vector': rest, 'Scale': 9., 'Detail': 1.})
    jag = t.m('MULTIPLY', t.m('SUBTRACT', r1, .5), .030)
    def mask(name): return t.step(-.010, .010, t.m('ADD', t.attr(name), jag))
    col = t.attr('base', True)
    col = t.mix(mask('dark'), col, DARK); col = t.mix(mask('cream'), col, CREAM * .87); col = t.mix(t.attr('peach'), col, CHEEK)
    crm = mask('cream'); val = t.m('MULTIPLY_ADD', h, t.m('MULTIPLY_ADD', crm, -.18, .30), t.m('MULTIPLY_ADD', crm, .08, .85))                                   # roots darker than tips
    val = t.m('MULTIPLY', val, t.m('MULTIPLY_ADD', r2, .16, .92)); val = t.m('MULTIPLY', val, t.m('MULTIPLY_ADD', clump, .24, .88))
    hs = t.n('ShaderNodeHueSaturation', {'Color': col, 'Value': val, 'Saturation': .92})
    fc = t.n('ShaderNodeLayerWeight', {'Blend': .5}, out='Facing'); fc = t.m('MULTIPLY', t.m('POWER', fc, 4.), .34)      # velvet rim
    hs = t.mix(fc, hs, t.mix(.55, hs, lin("#DCE5EF")))
    sh = t.bsdf(hs, rough=.85, spec=.12, sheen=.30, sheen_col=(.80, .88, 1.), emis=hs, es=t.attr('glow'))
    lim = t.m('MULTIPLY_ADD', r2, .50, .50)                                  # every strand has its own length
    rad = t.m('MULTIPLY', t.m('POWER', t.m('MAXIMUM', t.m('SUBTRACT', 1., t.m('DIVIDE', h, lim)), 0.), .55), .66)
    a = t.m('LESS_THAN', d, rad); lp = t.t.nodes.new('ShaderNodeLightPath')                                   # shells neither shadow nor bounce, as in the live renderer
    a = t.m('MULTIPLY', a, t.m('SUBTRACT', 1., t.m('MAXIMUM', lp.outputs['Is Shadow Ray'], lp.outputs['Is Diffuse Ray'])))
    a = t.m('MAXIMUM', a, t.m('LESS_THAN', h, .001))
    tr = t.n('ShaderNodeBsdfTransparent'); MATS['fur'] = t.done(t.n('ShaderNodeMixShader', {0: a, 1: tr, 2: sh}))

    # --- wool: knit height map made below, tiled over the mitt
    knit = image("Tip knit height", knit_height(512), True)
    def wool(name, base, sheen, palm=False, rib=False):
        t = NT(name); im = t.n('ShaderNodeTexImage', {'Vector': t.n('ShaderNodeUVMap')}, image=knit, interpolation='Cubic')
        k = im; c = t.mix(k, base * A(.80, .66, .62), np.minimum(base * 1.12, 1))
        rest = t.n('ShaderNodeTexCoord', out='Object'); hair = t.n('ShaderNodeTexNoise', {'Vector': rest, 'Scale': 90., 'Detail': 3.})
        if palm:
            pm = t.step(-.004, .004, t.attr('palm')); c = t.mix(pm, c, lin("#FFBC9F"))
            seam = t.m('SUBTRACT', 1., t.step(.002, .009, t.m('ABSOLUTE', t.attr('palm')))); c = t.mix(seam, c, lin("#E06E45"))
            k = t.m('MULTIPLY', k, t.m('SUBTRACT', 1., t.m('MULTIPLY', pm, .8)))
        if rib: c = t.mix(t.attr('rib'), base * A(.80, .70, .60), t.mix(.35, base, c)); k = t.m('MULTIPLY', k, .35)
        ht = t.m('MULTIPLY_ADD', hair, .22, k)
        nb = t.n('ShaderNodeBump', {'Strength': .55, 'Distance': .016, 'Height': ht})
        MATS[name] = t.done(t.bsdf(c, rough=.9, spec=.1, sheen=.55, sheen_col=np.minimum(base * 1.15 + .1, 1), normal=nb, sss=.0))
    wool('mitt', MITT, .5, palm=True); wool('cuff', CREAM, .4, rib=True)

    # --- loose fibres around the wool
    t = NT("wool fuzz"); vo = t.t.nodes.new('ShaderNodeTexVoronoi'); vo.inputs['Scale'].default_value = 120; t.t.links.new(t.attr('rest', True), vo.inputs['Vector'])
    h = t.attr('h'); a = t.m('LESS_THAN', vo.outputs['Distance'], t.m('MULTIPLY_ADD', h, -.20, .34))
    lp = t.t.nodes.new('ShaderNodeLightPath'); a = t.m('MULTIPLY', a, t.m('SUBTRACT', 1., lp.outputs['Is Shadow Ray']))
    MATS['fuzz'] = t.done(t.n('ShaderNodeMixShader', {0: a, 1: t.n('ShaderNodeBsdfTransparent'), 2: t.bsdf(t.attr('base', True), rough=.9, spec=.05, sheen=.5)}))
    MATS['fuzz'].use_backface_culling = True

    # --- eye
    t = NT("iris"); im = t.n('ShaderNodeTexImage', {'Vector': t.n('ShaderNodeUVMap')}, image=image("Tip iris", iris_pixels()))
    MATS['iris'] = t.done(t.bsdf(im, rough=.35, spec=.2, emis=im, es=.52))
    t = NT("cornea"); lw = t.n('ShaderNodeLayerWeight', {'Blend': .30}, out='Facing')      # a painted sky reflection, steady while he moves
    nz = t.n('ShaderNodeSeparateXYZ', {0: t.n('ShaderNodeNewGeometry', out='Normal')}, out=2); f = t.m('MULTIPLY', t.m('POWER', lw, 1.6), t.m('MULTIPLY_ADD', t.step(-.2, .9, nz), .60, .10))
    MATS['cornea'] = t.done(t.n('ShaderNodeMixShader', {0: f, 1: t.n('ShaderNodeBsdfTransparent'), 2: t.n('ShaderNodeEmission', {'Color': (.62, .74, .95, 1)})}))
    MATS['fur'].use_backface_culling = True; MATS['cornea'].surface_render_method = 'BLENDED'
    t = NT("glint"); MATS['glint'] = t.done(t.n('ShaderNodeEmission', {'Color': (1, 1, 1, 1), 'Strength': 1.}))
    def plain(k, col, **kw): t = NT(k); MATS[k] = t.done(t.bsdf(col, **kw))
    plain('lid', CREAM * A(.97, .91, .86), rough=.7, spec=.15, sheen=.3, sss=.0)
    plain('rim', lin('#EBCDB8'), rough=.5, spec=.3); plain('line', LINE, rough=.45, spec=.3); plain('nose', LINE * 1.15, rough=.25, spec=.5, coat=.6)
    plain('mouth', lin("#5A1F2E"), rough=.6, spec=.2); plain('tongue', lin("#F2818A"), rough=.35, spec=.4, coat=.3, sss=.0)
    plain('tooth', lin("#FFFBF2"), rough=.3, spec=.4)

def prop_material(part):
    """Plain or knitted, in the colour the part carries."""
    knit, gloss = part.m.at['kind'][0] > .5, float(part.m.at['gloss'][0]); key = f"prop {part.name}"
    if key not in MATS:
        t = NT(key); c = t.attr('base', True); n = None
        if knit:
            k = t.n('ShaderNodeTexImage', {'Vector': t.n('ShaderNodeUVMap')}, image=bpy.data.images['Tip knit height'], interpolation='Cubic')
            c = t.mix(k, t.mix(1., c, (.80, .66, .62), 'MULTIPLY'), c); n = t.n('ShaderNodeBump', {'Strength': .55, 'Distance': .016, 'Height': k})
        MATS[key] = t.done(t.bsdf(c, rough=.9 if knit else .75 - .5 * gloss, spec=.1 + .4 * gloss, sheen=.4 if knit else 0., coat=.4 * gloss, normal=n))
    return MATS[key]

def floor_material():
    """EEVEE has no shadow catcher: turn the shading of a white floor into a soft dusk shadow that fades out."""
    t = NT("floor shadow"); d = t.n('ShaderNodeBsdfDiffuse', {'Color': (1, 1, 1, 1)}); c = t.n('ShaderNodeShaderToRGB', {0: d})
    pos = t.n('ShaderNodeNewGeometry', out='Position'); r = t.n('ShaderNodeVectorMath', {0: pos}, operation='LENGTH', out='Value')
    v = t.n('ShaderNodeRGBToBW', {0: c}); a = t.m('MULTIPLY', t.m('SUBTRACT', 1., t.step(.25, FLOOR_REF, v)), t.m('SUBTRACT', 1., t.step(.75, 1.7, r))); a = t.m('MULTIPLY', a, .74)
    m = t.done(t.n('ShaderNodeMixShader', {0: a, 1: t.n('ShaderNodeBsdfTransparent'), 2: t.n('ShaderNodeEmission', {'Color': (*lin("#3A4668"), 1)})}))
    m.surface_render_method = 'BLENDED'; return m
FLOOR_REF = 1.7

def image(name, px, noncolor=False):
    h, w = px.shape[:2]; im = bpy.data.images.new(name, w, h)
    if noncolor: im.colorspace_settings.name = 'Non-Color'
    b = np.ones((h, w, 4), np.float32); b[..., :3] = px if px.ndim == 3 else px[..., None]
    im.pixels.foreach_set(np.clip(b, 0, 1).ravel()); im.pack(); return im

# =================================================================== STAGE
def stage(floor=True):
    sc = bpy.context.scene; sc.view_settings.view_transform = 'Standard'; sc.view_settings.look = 'None'
    sc.render.film_transparent = True; sc.render.image_settings.file_format = 'PNG'; sc.render.image_settings.color_mode = 'RGBA'
    w = bpy.data.worlds.new("daylight"); sc.world = w; w.node_tree or setattr(w, 'use_nodes', True); w.node_tree.nodes.clear()
    nt = w.node_tree; g = nt.nodes.new('ShaderNodeTexGradient'); tc = nt.nodes.new('ShaderNodeTexCoord'); sep = nt.nodes.new('ShaderNodeSeparateXYZ')
    rp = nt.nodes.new('ShaderNodeValToRGB'); mr = nt.nodes.new('ShaderNodeMapRange'); bg = nt.nodes.new('ShaderNodeBackground'); o = nt.nodes.new('ShaderNodeOutputWorld')
    nt.nodes.remove(g); L = nt.links.new; L(tc.outputs['Generated'], sep.inputs[0]); L(sep.outputs[2], mr.inputs[0]); mr.inputs[1].default_value = -1; mr.inputs[2].default_value = 1
    L(mr.outputs[0], rp.inputs[0]); L(rp.outputs[0], bg.inputs[0]); L(bg.outputs[0], o.inputs[0]); bg.inputs[1].default_value = .58
    rp.color_ramp.elements[0].color = (.66, .65, .66, 1); rp.color_ramp.elements[1].color = (.96, .98, 1.02, 1)
    def area(name, loc, size, power, col, target=(0, 0, .9)):
        l = bpy.data.lights.new(name, 'AREA'); l.shape = 'DISK'; l.size = size; l.energy = power; l.color = col; ob = bpy.data.objects.new(name, l)
        ob.location = loc; ob.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat('-Z', 'Y').to_euler(); sc.collection.objects.link(ob); return ob
    area("key", (-3.6, -5.2, 5.4), 3.6, 610, (1., .965, .91))
    area("fill", (5.2, -4.5, 1.8), 5., 110, (.95, .97, 1.))
    area("rim right", (3.6, 4.6, 4.2), 2.2, 480, (.96, .98, 1.)); area("rim left", (-4.2, 4.2, 3.2), 2.2, 330, (1., .93, .86))
    if floor:
        bpy.ops.mesh.primitive_plane_add(size=30, location=(0, 0, -.002)); f = bpy.context.object; f.name = "floor"; f.data.materials.append(floor_material())
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); sc.collection.objects.link(cam); sc.camera = cam; return cam

def aim(cam, az, el, centre, height, aspect=1., dist=13.):
    """Orbit camera. az > 0 walks to Tip's left. height = world units seen from top to bottom."""
    a, b = math.radians(az), math.radians(el); c = A(*centre)
    pos = c + dist * A(math.sin(a) * math.cos(b), -math.cos(a) * math.cos(b), math.sin(b)); cam.location = pos
    cam.rotation_euler = Vector(c - pos).to_track_quat('-Z', 'Y').to_euler(); cam.data.sensor_fit = 'VERTICAL'; cam.data.sensor_height = 24
    cam.data.lens = 12 / (height / 2 / dist); cam.data.clip_end = 60

def render(path, w, h, samples, engine='BLENDER_EEVEE'):
    sc = bpy.context.scene; sc.render.engine = engine; sc.render.resolution_x, sc.render.resolution_y = w, h; sc.render.filepath = path
    if engine == 'CYCLES':
        try:
            pr = bpy.context.preferences.addons['cycles'].preferences; pr.compute_device_type = 'METAL'; pr.get_devices()   # memory only, never saved
            for d in pr.devices: d.use = d.type != 'CPU'
            sc.cycles.device = 'GPU'
        except Exception as ex: print("CPU render", ex)
        c = sc.cycles; c.samples = samples; c.use_denoising = True; c.denoiser = 'OPENIMAGEDENOISE'; c.use_adaptive_sampling = True; c.adaptive_threshold = .02
        c.max_bounces = 6; c.diffuse_bounces = 3; c.glossy_bounces = 2; c.transparent_max_bounces = 40; c.caustics_reflective = c.caustics_refractive = False
    else:
        ev = sc.eevee; ev.taa_render_samples = samples; ev.use_raytracing = True; ev.use_shadow_jitter_viewport = True
        ev.shadow_ray_count = 2; ev.shadow_step_count = 6; ev.fast_gi_distance = 1.
    bpy.ops.render.render(write_still=True); return path

# ---- small image tools, so that no other software is needed
def load(path):
    im = bpy.data.images.load(path, check_existing=False); w, h = im.size; b = np.empty(w * h * 4, np.float32); im.pixels.foreach_get(b); bpy.data.images.remove(im)
    return b.reshape(h, w, 4)[::-1].copy()
def save(path, a):
    h, w = a.shape[:2]; im = bpy.data.images.new("out", w, h, alpha=True); b = np.ones((h, w, 4), np.float32); b[..., :a.shape[2]] = a
    im.pixels.foreach_set(np.clip(b[::-1], 0, 1).ravel()); im.filepath_raw = path; im.file_format = 'PNG'; im.save(); bpy.data.images.remove(im)
def over(fg, bg):
    a = fg[..., 3:]; return bg * (1 - a) + fg[..., :3] * a
def shrink(a, k): h, w = a.shape[0] // k * k, a.shape[1] // k * k; return a[:h, :w].reshape(h // k, k, w // k, k, -1).mean((1, 3))
def fog(h, w): return np.broadcast_to(FOG, (h, w, 3)).copy()

def new_coll(name):
    c = bpy.data.collections.new(name); bpy.context.scene.collection.children.link(c); return c
def drop(c):
    for o in list(c.objects): d = o.data; bpy.data.objects.remove(o); bpy.data.meshes.remove(d)
    bpy.data.collections.remove(c)

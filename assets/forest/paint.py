"""Paint, air and light. Every colour is a step of dusk, fog, fur or fern, warmed by the cream of Tip's belly."""
import math
import bpy
import numpy as np
from mathutils import Vector
import look
from look import NT
from shapes import A, lin, unit
from wood import BARK, RELIEF, rad
from leaves import spray_map

LOW, HIGH = -30., 90.                                   # the sky is a ramp between these heights, in degrees
SKY = {}

def rgba(c): return (*(lin(c) if isinstance(c, str) else c), 1)

def group(name, ins, outs):
    g = bpy.data.node_groups.new(name, 'ShaderNodeTree')
    for n, k in ins: g.interface.new_socket(n, in_out='INPUT', socket_type=k)
    for n, k in outs: g.interface.new_socket(n, in_out='OUTPUT', socket_type=k)
    t = NT.__new__(NT); t.t = g; t.i = g.nodes.new('NodeGroupInput'); t.o = g.nodes.new('NodeGroupOutput'); return t

def sky_group():
    """The colour of the air in a direction: a ramp from the ground up, and one soft glow where the sun went down."""
    t = group('sky', [('Direction', 'NodeSocketVector')], [('Color', 'NodeSocketColor')]); d = t.n('ShaderNodeVectorMath', {0: t.i.outputs[0]}, operation='NORMALIZE', out='Vector'); z = t.n('ShaderNodeSeparateXYZ', {0: d}, out=2)
    e = t.m('MULTIPLY', t.m('ARCSINE', z), 180 / math.pi); f = t.m('DIVIDE', t.m('SUBTRACT', e, LOW), HIGH - LOW); ramp = t.t.nodes.new('ShaderNodeValToRGB'); ramp.color_ramp.interpolation = 'EASE'; t.t.links.new(f, ramp.inputs[0]); SKY['ramp'] = ramp
    flat = t.n('ShaderNodeVectorMath', {0: d, 1: (1, 1, 2.1)}, operation='MULTIPLY', out='Vector'); flat = t.n('ShaderNodeVectorMath', {0: flat}, operation='NORMALIZE', out='Vector'); dot = t.t.nodes.new('ShaderNodeVectorMath'); dot.operation = 'DOT_PRODUCT'; t.t.links.new(flat, dot.inputs[0]); SKY['at'] = dot.inputs[1]
    power = t.t.nodes.new('ShaderNodeMath'); power.operation = 'POWER'; t.t.links.new(t.m('MAXIMUM', dot.outputs['Value'], 0.), power.inputs[0]); SKY['tight'] = power.inputs[1]; amount = t.t.nodes.new('ShaderNodeMath'); amount.operation = 'MULTIPLY'; t.t.links.new(power.outputs[0], amount.inputs[0]); SKY['glow'] = amount.inputs[1]
    mix = t.t.nodes.new('ShaderNodeMix'); mix.data_type = 'RGBA'; t.t.links.new(amount.outputs[0], mix.inputs[0]); t.t.links.new(ramp.outputs[0], mix.inputs[6]); SKY['warm'] = mix.inputs[7]; t.t.links.new(mix.outputs[2], t.o.inputs[0]); return t.t

def air_group(sky):
    """Things fade into the sky behind them. Only what the camera sees, never the light."""
    t = group('air', [('Surface', 'NodeSocketShader')], [('Surface', 'NodeSocketShader')]); inc = t.n('ShaderNodeNewGeometry', out='Incoming'); d = t.n('ShaderNodeVectorMath', {0: inc, 1: (-1, -1, -1)}, operation='MULTIPLY', out='Vector')
    s = t.t.nodes.new('ShaderNodeGroup'); s.node_tree = sky; t.t.links.new(d, s.inputs[0]); far = t.n('ShaderNodeCameraData', out='View Distance'); start, reach, most = (t.t.nodes.new('ShaderNodeValue') for _ in range(3)); SKY['start'], SKY['reach'], SKY['most'] = (x.outputs[0] for x in (start, reach, most))
    f = t.m('SUBTRACT', 1., t.m('EXPONENT', t.m('MULTIPLY', t.m('DIVIDE', t.m('MAXIMUM', t.m('SUBTRACT', far, start.outputs[0]), 0.), reach.outputs[0]), -1.))); f = t.m('MULTIPLY', f, most.outputs[0])
    # Morning mist: it thickens to both sides of the trunk and everywhere behind it, thins out above, and leaves Tip's place clear.
    pos = t.n('ShaderNodeNewGeometry', out='Position'); at = t.n('ShaderNodeVectorMath', {0: pos}, operation='DOT_PRODUCT', out='Value'); SKY['side'] = at.node.inputs[1]; off = t.t.nodes.new('ShaderNodeValue'); SKY['off'] = off.outputs[0]; z = t.n('ShaderNodeSeparateXYZ', {0: pos}, out=2)
    x = t.m('ADD', t.m('SUBTRACT', at, off.outputs[0]), t.m('MULTIPLY', t.m('SINE', t.m('MULTIPLY', z, 1.3)), .22)); banks = []
    for k, v in (('left', t.m('MULTIPLY', x, -1.)), ('right', x), ('top', z)): r = t.t.nodes.new('ShaderNodeMapRange'); r.interpolation_type = 'SMOOTHSTEP'; t.t.links.new(v, r.inputs['Value']); SKY[k] = r; banks.append(r.outputs[0])
    deep = t.t.nodes.new('ShaderNodeMapRange'); deep.interpolation_type = 'SMOOTHSTEP'; deep.inputs['From Min'].default_value, deep.inputs['From Max'].default_value = 15., 21.; t.t.links.new(far, deep.inputs['Value']); SKY['deep'] = deep
    mist = t.m('MULTIPLY', t.m('MAXIMUM', t.m('MAXIMUM', *banks[:2]), deep.outputs[0]), t.m('SUBTRACT', 1., banks[2])); f = t.m('MULTIPLY', t.m('SUBTRACT', 1., t.m('MULTIPLY', t.m('SUBTRACT', 1., f), t.m('SUBTRACT', 1., mist))), t.n('ShaderNodeLightPath', out='Is Camera Ray'))
    t.t.links.new(t.n('ShaderNodeMixShader', {0: f, 1: t.i.outputs[0], 2: t.n('ShaderNodeEmission', {'Color': s.outputs[0]})}), t.o.inputs[0]); return t.t

AIR, MATS = {}, {}
class Paint(NT):
    def aired(s, sh): g = s.t.nodes.new('ShaderNodeGroup'); g.node_tree = AIR['air']; s.t.links.new(sh, g.inputs[0]); return g.outputs[0]
    def end(s, sh): return s.done(s.aired(sh))
    def noise(s, scale, detail=2., vec=None): return s.n('ShaderNodeTexNoise', {'Vector': vec if vec is not None else s.n('ShaderNodeTexCoord', out='Object'), 'Scale': scale, 'Detail': detail})
    def split(s, c): n = s.n('ShaderNodeSeparateColor', {0: c}).node; return n.outputs

MOSS_LOW, MOSS, MOSS_TIP = lin('#2A4654'), lin('#43787A'), lin('#A3C4AE')

def materials():
    AIR['sky'] = sky_group(); AIR['air'] = air_group(AIR['sky']); bark = look.image('bark', BARK, True); spray = look.image('spray', spray_map(), True)
    def wood(name, near):
        t = Paint(name); im = t.n('ShaderNodeTexImage', {'Vector': t.n('ShaderNodeUVMap')}, image=bark, interpolation='Cubic')
        if near: w = t.n('ShaderNodeSeparateXYZ', {0: t.attr('along', True)}, out=2); im = t.mix(t.step(.15, .85, w), im, t.n('ShaderNodeTexImage', {'Vector': t.attr('along', True)}, image=bark, interpolation='Cubic'))
        h, tint, fibre = t.split(im)[:3]; h = t.mix(t.m('MULTIPLY', t.attr('calm'), .95), t.n('ShaderNodeCombineColor', {0: h, 1: h, 2: h}), (.66, .66, .66)); h = t.split(h)[0]; big = t.noise(.55); fine = t.noise(34., 3.)
        c = t.mix(t.step(.02, .72, h), lin('#332E47'), t.mix(tint, lin('#6B5F6B'), lin('#84736F'))); c = t.mix(t.m('MULTIPLY', t.step(.62, .98, h), .55), c, lin('#B5A296')); c = t.mix(t.m('MULTIPLY', t.step(.46, .76, big), .40), c, lin('#535A7C')); c = t.mix(t.m('MULTIPLY', fibre, .22), c, lin('#3B3650'))
        mid = t.noise(6., 3.); m = t.step(.34, .62, t.m('ADD', t.attr('moss'), t.m('MULTIPLY', t.m('SUBTRACT', mid, .5), 1.3))); c = t.mix(t.m('MULTIPLY', m, .92), c, t.mix(t.step(.20, .80, mid), t.mix(.35, MOSS_LOW, MOSS), MOSS)); c = t.mix(t.step(.02, .30, t.attr('dark')), c, (.0012, .0014, .0026))
        n = None
        if near: n = t.n('ShaderNodeBump', {'Strength': .85, 'Distance': RELIEF * .95, 'Height': t.mix(m, t.m('MULTIPLY_ADD', fine, .10, h), t.m('MULTIPLY_ADD', fine, .22, t.m('MULTIPLY_ADD', h, .35, .45)))})
        MATS[name] = t.done(t.n('ShaderNodeMixShader', {0: t.step(.35, .85, t.attr('dark')), 1: t.aired(t.bsdf(c, rough=.92, spec=.12, sheen=t.m('MULTIPLY', t.m('SUBTRACT', 1., t.attr('dark')), .30), sheen_col=(.86, .88, 1.), normal=n)), 2: t.n('ShaderNodeEmission', {'Color': (.0010, .0012, .0022, 1)})}))      # the hollow is black, like the notch, whatever the air does
    wood('bark', True); wood('far bark', False)

    def felt(name, colour):
        t = Paint(name); c = colour(t); n = t.n('ShaderNodeBump', {'Strength': .5, 'Distance': .02, 'Height': t.noise(46., 3.)}); sh = t.bsdf(c, rough=.95, spec=.08, sheen=.45, sheen_col=(.86, .95, .95), normal=n); return t, sh, c
    def leaf(t):
        i = t.t.nodes.new('ShaderNodeObjectInfo'); at = t.n('ShaderNodeSeparateXYZ', {0: t.attr('tint', True)}).node; along, across = at.outputs[0], at.outputs[1]
        c = t.mix(t.step(-.1, 1.1, along), t.mix(1., i.outputs['Color'], (.62, .66, .78), 'MULTIPLY'), i.outputs['Color']); inner = t.m('MULTIPLY', t.m('SUBTRACT', 1., t.step(.16, .40, across)), t.m('MULTIPLY', t.step(.08, .22, along), t.m('SUBTRACT', 1., t.step(.62, .80, along))))
        return t.mix(t.m('MULTIPLY', inner, .42), c, t.mix(1., c, (.40, .44, .62), 'MULTIPLY'))
    t, sh, c = felt('leaf', leaf); thin = t.n('ShaderNodeBsdfTranslucent', {'Color': c}); MATS['leaf'] = t.end(t.n('ShaderNodeMixShader', {0: .42, 1: sh, 2: thin}))

    # Foliage: the colour runs from deep dusk inside and below to pale fern on top. The light sees the cushion, not the card.
    t = Paint('spray'); im = t.n('ShaderNodeTexImage', {'Vector': t.n('ShaderNodeUVMap')}, image=spray, interpolation='Linear'); form, own, line = t.split(im)[:3]; base = t.attr('base', True); low = t.attr('low'); c = t.mix(t.m('MULTIPLY', own, .55), base, t.mix(.45, base, lin('#5F8FA6')))
    c = t.mix(t.step(.25, .95, form), t.mix(1., c, (.26, .32, .48), 'MULTIPLY'), c); c = t.mix(t.m('MULTIPLY', t.step(.55, 1., form), t.m('MULTIPLY', t.step(.60, .0, low), .55)), c, lin('#9CCBB2')); c = t.mix(t.m('MULTIPLY', t.step(.30, 1., low), .80), c, t.mix(1., c, (.24, .30, .50), 'MULTIPLY'))
    n = t.n('ShaderNodeBump', {'Strength': .55, 'Distance': .12, 'Height': form, 'Normal': t.attr('soft', True)}); sh = t.n('ShaderNodeMixShader', {0: .13, 1: t.bsdf(c, rough=.95, spec=.05, sheen=.35, sheen_col=(.86, .95, .95), normal=n), 2: t.n('ShaderNodeBsdfTranslucent', {'Color': c})})
    MATS['spray'] = t.done(t.n('ShaderNodeMixShader', {0: t.m('GREATER_THAN', line, .5), 1: t.n('ShaderNodeBsdfTransparent'), 2: t.aired(sh)}))
    t = Paint('inside'); MATS['inside'] = t.end(t.bsdf(lin('#1E424C'), rough=1., spec=0., emis=lin('#1A3A46'), es=.35))

    def mossy(name, shell):
        t = Paint(name); big = t.noise(1.1); mid = t.noise(6., 3.); c = t.mix(t.step(.20, .80, mid), t.mix(.45, MOSS_LOW, MOSS), MOSS); c = t.mix(t.m('MULTIPLY', t.step(.40, .75, big), .7), c, lin('#456480'))
        if name in ('ground', 'lawn shells'): c = t.mix(t.step(.62, .30, t.m('ADD', t.attr('moss'), t.m('MULTIPLY', t.m('SUBTRACT', mid, .5), .7))), c, t.mix(t.step(.35, .65, big), lin('#4A4A50'), lin('#2F4A52')))
        if name in ('ground', 'lawn shells'): c = t.mix(1., c, (.62, .86, .74), 'MULTIPLY')
        dew = t.t.nodes.new('ShaderNodeValue')
        if name not in ('ground', 'lawn shells'): dew.outputs[0].default_value = 0.
        else: SKY.setdefault('dew', []).append(dew.outputs[0])
        c = t.mix(dew.outputs[0], c, lin('#BCD0D3'))
        if not shell:
            n = t.n('ShaderNodeBump', {'Strength': .7, 'Distance': .05, 'Height': t.m('MULTIPLY_ADD', t.noise(30., 3.), .5, mid)}); sh = t.bsdf(c, rough=.97, spec=.05, sheen=.5, sheen_col=(.80, .95, .90), normal=n)
            MATS[name] = t.end(sh); return
        v = t.t.nodes.new('ShaderNodeTexVoronoi'); v.inputs['Scale'].default_value = 30; t.t.links.new(t.n('ShaderNodeTexCoord', out='Object'), v.inputs['Vector']); r = t.split(v.outputs['Color'])[0]; h = t.attr('h'); c = t.mix(h, t.mix(1., c, (.55, .60, .70), 'MULTIPLY'), t.mix(.30, c, MOSS_TIP))
        reach = t.m('MULTIPLY', t.m('POWER', t.m('MAXIMUM', t.m('SUBTRACT', 1., t.m('DIVIDE', h, t.m('MULTIPLY_ADD', r, .5, .5))), 0.), .6), .62); reach = t.m('MULTIPLY', reach, t.step(.0, .45, t.m('ADD', t.attr('full'), t.m('MULTIPLY', t.m('SUBTRACT', mid, .5), .5)))); a = t.m('LESS_THAN', v.outputs['Distance'], reach); a = t.m('MULTIPLY', a, t.m('SUBTRACT', 1., t.n('ShaderNodeLightPath', out='Is Shadow Ray')))
        MATS[name] = t.done(t.n('ShaderNodeMixShader', {0: a, 1: t.n('ShaderNodeBsdfTransparent'), 2: t.aired(t.bsdf(c, rough=.97, spec=.04, sheen=.4, sheen_col=(.80, .95, .90)))}))
    mossy('ground', False); mossy('moss shells', True); mossy('lawn shells', True)
    t = Paint('acorn'); MATS['acorn'] = t.end(t.bsdf(t.attr('base', True), rough=t.m('MULTIPLY_ADD', t.attr('gloss'), -.35, .90), spec=.25))

# ------------------------------------------------------------------ the hour of the day
def ramp(stops):
    r = SKY['ramp'].color_ramp
    while len(r.elements) > 1: r.elements.remove(r.elements[0])
    r.elements[0].position = (stops[0][0] - LOW) / (HIGH - LOW); r.elements[0].color = rgba(stops[0][1])
    for e, c in stops[1:]: x = r.elements.new((e - LOW) / (HIGH - LOW)); x.color = rgba(c)

def world():
    w = bpy.data.worlds.new('air'); bpy.context.scene.world = w; w.node_tree or setattr(w, 'use_nodes', True); t = NT.__new__(NT); t.t = w.node_tree; t.t.nodes.clear(); d = t.n('ShaderNodeTexCoord', out='Generated'); s = t.t.nodes.new('ShaderNodeGroup'); s.node_tree = AIR['sky']; t.t.links.new(d, s.inputs[0])
    up = t.n('ShaderNodeMapRange', {'Value': t.n('ShaderNodeSeparateXYZ', {0: d}, out=2), 'From Min': -1., 'From Max': 1.}); mix = t.t.nodes.new('ShaderNodeMix'); mix.data_type = 'RGBA'; t.t.links.new(up, mix.inputs[0]); SKY['under'], SKY['over'] = mix.inputs[6], mix.inputs[7]
    soft = t.t.nodes.new('ShaderNodeBackground'); t.t.links.new(mix.outputs[2], soft.inputs[0]); SKY['soft'] = soft.inputs[1]; seen = t.n('ShaderNodeBackground', {0: s.outputs[0]}); t.n('ShaderNodeOutputWorld', {0: t.n('ShaderNodeMixShader', {0: t.n('ShaderNodeLightPath', out='Is Camera Ray'), 1: soft.outputs[0], 2: seen})})

def toward(ob, target): ob.rotation_euler = (Vector(target) - ob.location).to_track_quat('-Z', 'Y').to_euler()

LAMPS = {}
def lamps():
    for n, kind in (('sun', 'SUN'), ('key', 'AREA'), ('fill', 'AREA'), ('rim', 'AREA'), ('tip key', 'AREA'), ('tip rim', 'AREA')):
        l = bpy.data.lights.new(n, kind); o = bpy.data.objects.new(n, l); bpy.context.scene.collection.objects.link(o); LAMPS[n] = o
        if kind == 'AREA': l.shape = 'DISK'

def hour(m, seat, right, back, trunk=(A(0, 0, 0), 0.)):
    """Sets sky, air and lamps. seat: where Tip is. right, back: the camera's axes on the ground."""
    ramp(m['sky'])
    for v in SKY['dew']: v.default_value = m.get('dew', 0.)
    g = lambda az, el: unit(right * math.sin(rad(az)) * math.cos(rad(el)) + back * math.cos(rad(az)) * math.cos(rad(el)) + A(0, 0, 1) * math.sin(rad(el)))
    d = g(*m['glow at']) * A(1, 1, 2.1); SKY['at'].default_value = unit(d); SKY['tight'].default_value = m['tight']; SKY['glow'].default_value = m['glow']; SKY['warm'].default_value = rgba(m['warm']); SKY['start'].default_value, SKY['reach'].default_value, SKY['most'].default_value = m['air']
    # The mist is measured across the picture, from the middle of the trunk, which leans by trunk[1] for every unit up.
    side = right - A(0, 0, trunk[1]); SKY['side'].default_value = side; SKY['off'].default_value = float(side @ trunk[0]); (a, b, x), (c, d_, y), (low, high) = m.get('mist', ((2., 4., 0.), (1., 2., 0.), (0., 1.))); SKY['deep'].inputs['To Max'].default_value = x
    for k, (from_, to, most) in (('left', (a, b, x)), ('right', (c, d_, y)), ('top', (seat[2] + low, seat[2] + high, 1.))): r = SKY[k]; r.inputs['From Min'].default_value, r.inputs['From Max'].default_value, r.inputs['To Max'].default_value = from_, to, most
    SKY['under'].default_value = rgba(m['under']); SKY['over'].default_value = rgba(m['over']); SKY['soft'].default_value = m['soft']
    sun = g(*m['sun at']); s = LAMPS['sun']; s.data.energy, s.data.color, s.data.angle = m['sun'], lin(m['sun colour']), rad(m.get('sun size', 7)); s.location = Vector(seat + sun * 60); toward(s, seat)
    for n, (x, b, z, size, power, colour) in m['lamps'].items(): o = LAMPS[n]; o.location = Vector(seat + right * x + back * b + A(0, 0, z)); toward(o, seat + A(0, 0, 1.)); o.data.size, o.data.energy, o.data.color = size, power, lin(colour)
    return sun

def only(coll, sunlit):
    """Tip carries two lamps of his own, as he does in the app."""
    for n in ('tip key', 'tip rim'): LAMPS[n].light_linking.receiver_collection = coll
    sunlit.children.link(coll)

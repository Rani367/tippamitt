"""The hours: what the sky, the air and the lamps do at each stop. All plain numbers, so that the app can blend between them.

Angles are degrees from the middle of the picture: to the right, and up. Lamps: right, back, up, size, watts, colour.
The places of sun, shade, key and fill are the same at dusk and in the morning, so that both share one bake. Only colours and strengths differ.
"""

FOOT = {
    'stop': 0, 'pose': 'start', 'camera': {'pitch': 3.}, 'sky': [(-20, '#1A2338'), (0, '#2B3F61'), (9, '#354E72'), (28, '#283A5B'), (60, '#1F2947')],
    'glow at': (7.5, 5), 'tight': 100., 'glow': .74, 'warm': '#DDB094', 'air': (12., 17., 1.),
    'under': '#2A3352', 'over': '#8FA3CC', 'soft': .42, 'sun': 7., 'sun colour': '#FFD9B0', 'sun at': (-66, 26), 'sun size': 3,
    'shade': {'n': 90, 'wide': 9, 'far': 13, 'on': [(-5.6, -1.2, .8), (-4.4, -1.5, .8), (-3.4, -1.3, .7), (-6.0, -2.4, .8), (-4.9, -2.6, .8), (-3.7, -2.5, .8), (-2.8, -2.7, .6), (-2.6, -1.7, .6), (-2.2, -2.2, .5)]},
    'lamps': {'key': (-4.6, -6.4, 6.4, 4.5, 260, '#E9EEF8'), 'fill': (5., -6., 2., 5., 40, '#C9D8F5'), 'rim': (3.2, 3.6, 4.4, 2.4, 0, '#DCE5EF'), 'tip key': (-3.4, -5.4, 5., 3.4, 330, '#FFF3E6'), 'tip rim': (3.6, 3.2, 3.6, 2.4, 200, '#DCE8FF')},
}
WOOD = {**FOOT, 'stop': 3, 'pose': 'keys', 'camera': {'pitch': 4.}, 'air': (13.5, 19., 1.), 'glow': .92, 'tight': 95.}
TOP = {**FOOT, 'shade': None, 'stop': 6, 'pose': 'home', 'camera': {'pitch': 0.}, 'sky': [(-20, '#1D2A47'), (-3, '#34436C'), (1.5, '#4C5180'), (8, '#3C4A7A'), (24, '#2A3760')] + [(60, '#222D4C')],
       'warm': '#EDBFA8', 'sun': 8.5, 'sun colour': '#FFC898', 'sun at': (-50, 15), 'glow at': (8.5, 1.5), 'tight': 150., 'glow': .86, 'air': (20., 120., .95)}

def hexed(a, b, t): f = lambda c: [int(c[i:i + 2], 16) for i in (1, 3, 5)]; return '#' + ''.join(f'{round(x + (y - x) * t):02X}' for x, y in zip(f(a), f(b)))
def between(a, b, t):
    """Any hour between two others."""
    if a is None or b is None: return a if t < .5 else b
    if isinstance(a, dict): return {k: between(a[k], b.get(k, a[k]), t) for k in a}
    if isinstance(a, str) and a.startswith('#'): return hexed(a, b, t)
    if isinstance(a, (tuple, list)): return type(a)(between(x, y, t) for x, y in zip(a, b))
    if isinstance(a, (int, float)) and isinstance(b, (int, float)): return a + (b - a) * t
    return a if t < .5 else b
def at(stop, a, b, t, pose, **more): return {**between(a, b, t), 'stop': stop, 'pose': pose, **more}

HOURS = {
    'start': FOOT, 'permissions': WOOD, 'home': TOP,
    'stays': at(1, FOOT, WOOD, .35, 'stays', **{'tight': 190., 'glow': .66, 'glow at': (9.6, 4.)}), 'model': at(2, FOOT, WOOD, .7, 'model'), 'hello': at(4, WOOD, TOP, .35, 'hello'), 'try': at(5, WOOD, TOP, .72, 'try'),
    'climb': {**FOOT, 'shade': None, 'camera': {'pitch': 18.5, 'eye': (.4, -60., 5.), 'fov': 52.}, 'sky': [(-20, '#1D2A47'), (0, '#33436C'), (12, '#4C5488'), (20, '#4A588F'), (34, '#2C3A66'), (60, '#1F2947')],
              'warm': '#EDBFA8', 'glow at': (2., 13.), 'tight': 46., 'glow': .80, 'air': (62., 40., .97), 'sun': 4.5,
              'lamps': {**FOOT['lamps'], 'key': (-30., -44., 40., 30., 9000, '#E9EEF8'), 'fill': (36., -40., 20., 30., 2600, '#C9D8F5')}},
}

# Where the morning mist lies at each stop, so that dark words can be read: to the left behind the words and buttons, to the right behind the trail.
# Left and right, in units from the middle of the trunk: where it begins, where it is full, and how much it hides. Then its height above Tip's feet: full up to here, gone from there. Tip's place stays clear.
MIST = [((1.8, 4.6, .34), (1., 2., 0.), (-.3, 1.4)), ((1.2, 3.3, .52), (.42, 1.30, .60), (2.8, 4.8)), ((2.0, 4.4, .50), (1.0, 2.0, .52), (3.6, 5.6)), ((1.7, 3.5, .62), (.45, 1.15, .60), (4.8, 6.4)),
        ((1.7, 3.6, .60), (.75, 1.7, .60), (3.4, 5.4)), ((2.0, 4.0, .60), (.10, .85, .60), (4.6, 6.8)), ((1.1, 2.5, .62), (.55, 1.5, .60), (3.5, 5.5))]

def morning(m):
    """The same stop in light mode: early, pale and fog blue. The higher up, the further one sees."""
    return {**m, 'mist': MIST[m['stop']], 'air': (11.5, 11., .97) if m['stop'] == 0 else (min(m['air'][0], 13.), 13.7 + max(0, m['air'][1] - 19) * .34, .97), 'sky': [(-20, '#C3D0DE'), (0, '#D9E3ED'), (8, '#E3EAF2'), (30, '#CFDBE8'), (60, '#B9C8DC')], 'warm': '#FFF1DC', 'glow': .7, 'under': '#8E9DB4', 'over': '#E6EEF8', 'soft': 1.0, 'dew': .74, 'tight': 34.,
              'sun': 5.5, 'sun colour': '#FFF0D8', 'lamps': {**m['lamps'], 'key': (-4.6, -6.4, 6.4, 4.5, 330, '#F3F6FB'), 'fill': (5., -6., 2., 5., 51, '#C9D8F5'), 'tip key': (-3.4, -5.4, 5., 3.4, 260, '#FFF6EC')}}
HOURS |= {'light' if n == 'start' else 'light ' + n: morning(HOURS[n]) for n in ('start', 'stays', 'model', 'permissions', 'hello', 'try', 'home')}

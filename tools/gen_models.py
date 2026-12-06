#!/usr/bin/env python3
"""Writes assets/car-{3,4,5}-{0..3}.mesh: the bike, ATV and hen truck, from boxes, cylinders and
ellipsoids, in the same binary layout as the authored car meshes (group, material, vertices, indices).
Groups: 0 chassis, 1 shell, 2 glazing, 3 seats, 4..7 wheels (centred at their axle)."""
import math, struct, sys
from collections import defaultdict

def box(c, h, rot=0.0):
    cx, cy, cz = c; hx, hy, hz = h
    v = []; ix = []
    faces = [((1,0,0),(0,1,0),(0,0,1)), ((-1,0,0),(0,1,0),(0,0,-1)),
             ((0,1,0),(0,0,1),(1,0,0)), ((0,-1,0),(0,0,-1),(1,0,0)),
             ((0,0,1),(1,0,0),(0,1,0)), ((0,0,-1),(-1,0,0),(0,1,0))]
    cr, sr = math.cos(rot), math.sin(rot)
    def tf(p, n):  # rotate about z (pitch), then translate
        return ((p[0]*cr - p[1]*sr + cx, p[0]*sr + p[1]*cr + cy, p[2] + cz),
                (n[0]*cr - n[1]*sr, n[0]*sr + n[1]*cr, n[2]))
    for n, u, w in faces:
        base = len(v)
        for su, sw in ((-1,-1),(1,-1),(1,1),(-1,1)):
            p = [n[i]*h[i] + u[i]*su*h[i] + w[i]*sw*h[i] for i in range(3)]
            v.append(tf(p, n))
        ix += [base, base+1, base+2, base, base+2, base+3]
    return v, ix

def ellipsoid(c, r, seg=14, rings=9):
    v = []; ix = []
    for i in range(rings + 1):
        th = math.pi * i / rings
        for j in range(seg + 1):
            ph = 2 * math.pi * j / seg
            n = (math.sin(th)*math.cos(ph), math.cos(th), math.sin(th)*math.sin(ph))
            v.append(((c[0]+r[0]*n[0], c[1]+r[1]*n[1], c[2]+r[2]*n[2]), n))
    for i in range(rings):
        for j in range(seg):
            a = i*(seg+1)+j; b = a+seg+1
            ix += [a, b, a+1, a+1, b, b+1]
    return v, ix

def cylz(c, r, hz, seg=20):
    """Cylinder along z centred at c."""
    v = []; ix = []
    for j in range(seg + 1):
        a = 2*math.pi*j/seg; cs, sn = math.cos(a), math.sin(a)
        v.append(((c[0]+r*cs, c[1]+r*sn, c[2]-hz), (cs, sn, 0)))
        v.append(((c[0]+r*cs, c[1]+r*sn, c[2]+hz), (cs, sn, 0)))
    for j in range(seg):
        a = 2*j
        ix += [a, a+1, a+2, a+2, a+1, a+3]
    for z, nz in ((-hz, -1), (hz, 1)):
        base = len(v)
        v.append(((c[0], c[1], c[2]+z), (0, 0, nz)))
        for j in range(seg + 1):
            a = 2*math.pi*j/seg
            v.append(((c[0]+r*math.cos(a), c[1]+r*math.sin(a), c[2]+z), (0, 0, nz)))
        for j in range(seg):
            if nz > 0: ix += [base, base+1+j, base+2+j]
            else: ix += [base, base+2+j, base+1+j]
    return v, ix

class Mesh:
    def __init__(self): self.chunks = defaultdict(lambda: ([], []))
    def add(self, g, m, prim):
        v, ix = self.chunks[(g, m)]
        base = len(v); pv, pi = prim
        v.extend(pv); ix.extend(i + base for i in pi)
    def wheel(self, g, c, hw=0.1, scale=1.0):
        rel = (0, 0, 0)
        # file coordinates are absolute: wheels sit at their axle position
        self.add(g, 1, cylz(c, 0.27, hw))
        self.add(g, 4, cylz(c, 0.17, hw + 0.005))
        self.add(g, 0, cylz(c, 0.07, hw + 0.012))
        for k in range(5):
            a = k * 2 * math.pi / 5
            self.add(g, 1, box((c[0]+0.11*math.cos(a), c[1]+0.11*math.sin(a), c[2]), (0.045, 0.012, hw + 0.008), a))
    def write(self, path):
        out = struct.pack('<I', len(self.chunks))
        for (g, m), (v, ix) in sorted(self.chunks.items()):
            out += struct.pack('<4I', g, m, len(v), len(ix))
            for p, n in v: out += struct.pack('<6f', *p, *n)
            out += struct.pack('<%dH' % len(ix), *ix)
        open(path, 'wb').write(out)

def wheel_centers(x, z):
    return [(-x, 0.27, z), (-x, 0.27, -z), (x, 0.27, z), (x, 0.27, -z)]

def bike():
    m = Mesh()
    for i, c in enumerate(wheel_centers(0.81, 0.51)):
        m.wheel(4 + i, c, 0.07)
    for x in (-0.81, 0.81):
        m.add(0, 4, cylz((x, 0.27, 0), 0.028, 0.51))
        m.add(0, 4, box((x, 0.4, 0), (0.03, 0.04, 0.2)))
    m.add(0, 1, box((0.0, 0.42, 0), (0.62, 0.09, 0.09)))                 # engine
    m.add(0, 4, box((-0.1, 0.34, 0), (0.78, 0.035, 0.05)))               # frame rail
    m.add(1, 0, box((0.15, 0.64, 0), (0.34, 0.14, 0.14)))                # tank
    m.add(1, 0, box((0.62, 0.55, 0), (0.07, 0.34, 0.11), -0.35))         # fork shroud
    m.add(1, 0, box((-0.82, 0.55, 0), (0.28, 0.05, 0.12), 0.25))         # tail
    m.add(1, 4, box((0.52, 0.93, 0), (0.04, 0.03, 0.4)))                 # bars
    m.add(1, 7, box((0.74, 0.72, 0), (0.04, 0.07, 0.09)))                # lamp
    m.add(1, 8, box((-1.07, 0.58, 0), (0.025, 0.04, 0.07)))
    m.add(1, 4, box((0.78, 0.3, 0.3), (0.08, 0.035, 0.03)))
    m.add(3, 1, box((-0.3, 0.72, 0), (0.42, 0.06, 0.13)))                # seat
    m.add(3, 5, box((-0.3, 0.68, 0), (0.38, 0.02, 0.1)))
    return m

def atv():
    m = Mesh()
    for i, c in enumerate(wheel_centers(0.81, 0.51)):
        m.wheel(4 + i, c, 0.11)
    for x in (-0.81, 0.81):
        m.add(0, 4, cylz((x, 0.27, 0), 0.035, 0.51))
    m.add(0, 1, box((0.0, 0.45, 0), (0.85, 0.1, 0.38)))
    m.add(0, 4, box((-0.5, 0.58, 0), (0.28, 0.025, 0.3)))               # rear rack
    m.add(1, 0, box((0.15, 0.68, 0), (0.62, 0.17, 0.34)))               # body
    m.add(1, 0, box((0.78, 0.6, 0), (0.2, 0.1, 0.4), -0.2))             # nose
    for z in (-0.5, 0.5):
        m.add(1, 0, box((0.7, 0.78, z), (0.26, 0.03, 0.1)))              # front fenders
        m.add(1, 0, box((-0.7, 0.78, z), (0.26, 0.03, 0.1)))
    m.add(1, 4, box((0.38, 0.98, 0), (0.035, 0.2, 0.035), 0.0))         # stem
    m.add(1, 4, box((0.38, 1.17, 0), (0.04, 0.03, 0.42)))               # bars
    for z in (-0.22, 0.22):
        m.add(1, 7, box((0.99, 0.64, z), (0.03, 0.06, 0.08)))
    m.add(1, 8, box((-0.93, 0.62, 0), (0.025, 0.04, 0.2)))
    m.add(3, 1, box((-0.15, 0.93, 0), (0.42, 0.07, 0.2)))
    m.add(3, 5, box((-0.15, 0.88, 0), (0.4, 0.03, 0.18)))
    return m

def hen():
    m = Mesh()
    for i, c in enumerate(wheel_centers(0.81, 0.51)):
        m.wheel(4 + i, c, 0.1)
    m.add(0, 1, box((0.0, 0.40, 0), (1.15, 0.1, 0.42)))
    m.add(0, 4, box((0.0, 0.30, 0), (1.2, 0.025, 0.3)))
    m.add(1, 0, ellipsoid((-0.1, 0.72, 0), (1.0, 0.36, 0.5), 20, 12))   # round body
    m.add(1, 0, ellipsoid((0.88, 1.08, 0), (0.3, 0.3, 0.27), 16, 10))   # head
    m.add(1, 5, box((1.22, 1.03, 0), (0.12, 0.05, 0.08), 0.0))          # beak
    m.add(1, 8, box((0.9, 1.4, 0), (0.07, 0.07, 0.04)))                 # comb
    m.add(1, 8, box((0.98, 1.4, 0), (0.07, 0.05, 0.04)))
    m.add(1, 8, box((1.15, 0.86, 0), (0.05, 0.1, 0.05)))                # wattle
    for z in (-0.2, 0.2):
        m.add(1, 1, ellipsoid((1.1, 1.14, z), (0.04, 0.05, 0.03), 8, 6)) # eyes
    for k, (a, h) in enumerate(((0.5, 0.22), (0.9, 0.28), (1.3, 0.2))):
        m.add(1, 0, box((-1.12, 0.95 + 0.05 * k, (k - 1) * 0.18), (0.07, h, 0.06), a)) # tail feathers
    for z in (-0.5, 0.5):
        m.add(1, 0, ellipsoid((-0.15, 0.72, z), (0.55, 0.22, 0.05), 14, 8))  # wings
    m.add(2, 3, ellipsoid((-0.2, 0.92, 0), (0.45, 0.22, 0.32), 14, 8))    # glass dome
    m.add(3, 5, box((-0.2, 0.62, 0), (0.4, 0.08, 0.28)))
    return m

if __name__ == '__main__':
    out = sys.argv[1] if len(sys.argv) > 1 else 'assets'
    for model, build in ((3, bike), (4, atv), (5, hen)):
        for tier in range(4):
            build().write(f'{out}/car-{model}-{tier}.mesh')

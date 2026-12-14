"""Bake Port Meridian’s shrub beds and furnish the woodland floor."""
import math
import random
import sys
from pathlib import Path

GAME = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(GAME.parents[1] / "engine/tools"))
from plant_glb import Geometry, Material, Model, scale, unit

OUT = GAME / "assets/plants"
UP = (0, 1, 0)
TAU = math.tau
# PBR base colours are linear. The lower leaf surface uses the same matte material.
TONES = {
    "bark": (.22, .153, .093), "mulch": (.105, .066, .038),
    "edging": (.28, .265, .206), "deep leaf": (.032, .095, .039),
    "leaf": (.074, .181, .049), "sun leaf": (.163, .293, .066),
    "sage": (.185, .290, .148),
    "flower": (.58, .062, .20), "bud": (.87, .36, .44),
}
MATERIALS = {name: Material(color, name not in ("bark", "mulch", "edging"))
             for name, color in TONES.items()}


def add(a, b):
    return tuple(x + y for x, y in zip(a, b))


def between(a, b, f):
    return add(scale(a, 1 - f), scale(b, f))


def cross(a, b):
    return (a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0])


def shoot(mesh, points, radii, sides=6, tone="bark"):
    # Tapered wood with smooth normals. Overlapping rings hide the ends at forks.
    verts, norms, triangles = [], [], []
    for j, (point, radius) in enumerate(zip(points, radii)):
        tangent = unit(add(points[min(j+1, len(points)-1)], scale(points[max(j-1, 0)], -1)))
        right = unit(cross(tangent, (0, 0, 1) if abs(tangent[2]) < .90 else (1, 0, 0)))
        front = cross(tangent, right)
        for i in range(sides):
            angle = TAU*i/sides
            normal = add(scale(right, math.cos(angle)), scale(front, math.sin(angle)))
            p = add(point, scale(normal, radius))
            verts.append((p[0],0,p[2]) if j == 0 and point[1] == 0 else p)
            norms.append(normal)
            if j:
                a, b = (j-1)*sides+i, (j-1)*sides+(i+1)%sides
                triangles.extend(((a, b, b+sides), (a, b+sides, a+sides)))
    mesh.patch(tone, verts, norms, triangles)


def soil(mesh, w, d):
    # Clipped corners on the corten/stone lip; the soil is slightly recessed.
    def ring(width, depth, y):
        x, z = width/2, depth/2
        k = min(x, z)*.18
        return [(a,y,b) for a,b in [(-x+k,-z),(-x,-z+k),(-x,z-k),(-x+k,z),
                                     (x-k,z),(x,z-k),(x,-z+k),(x-k,-z)]]
    for low, high in [(ring(w,d,0),ring(w,d,.034)), (ring(w,d,.034),ring(w-.07,d-.07,.031))]:
        for i in range(8):
            j = (i+1)%8
            pts = [low[i],low[j],high[j],high[i]]
            n = unit(cross(add(pts[1],scale(pts[0],-1)),add(pts[2],scale(pts[0],-1))))
            # The top ring winds upwards; outer wall faces away from the bed.
            mesh.patch("edging",pts,[n]*4,[(0,1,2),(0,2,3)])
    inside = ring(w-.07,d-.07,.031)
    mesh.patch("mulch", inside, [UP]*8, [(0,i,i+1) for i in range(1,7)])


def blade(mesh, root, axis, width, length, tone):
    # A folded ovate blade, like plant_spray::leaf, with one shared midrib.
    axis = unit(axis)
    side = unit(cross(UP,axis))
    normal = unit(cross(axis,side))
    middle = add(root,scale(axis,length*.44))
    ridge = add(middle,scale(normal,width*.20))
    pts = [root, add(middle,scale(side,-width*.5)), add(root,scale(axis,length)),
           add(middle,scale(side,width*.5)), ridge]
    across = scale(side,.28)
    ns = [normal,unit(add(normal,scale(across,-1))),normal,unit(add(normal,across)),normal]
    mesh.patch(tone,pts,ns,[(0,1,4),(1,2,4),(2,3,4),(3,0,4)])


def spray(seed):
    # A bent evergreen shoot. Opposing pairs turn around the stem, with
    # broader shade leaves inside the bush and smaller pale leaves at the tip.
    rng = random.Random(seed)
    g = Geometry()
    root, bend, tip = (0,0,0), (0,.13,.41), (rng.uniform(-.08,.08),.09,.82)
    shoot(g,[root,bend,tip],[.019,.012,.006],3,"deep leaf")
    for row in range(7):
        t = .19 + .127*row
        base = between(root,bend,t*2) if t < .5 else between(bend,tip,t*2-1)
        turn = (-1)**row * rng.uniform(.38,.72)
        tone = "deep leaf" if row < 2 else "leaf" if row < 5 else "sun leaf"
        for hand in [-1,1]:
            axis = (hand*math.cos(turn),hand*math.sin(turn)+.32-.026*row,.33+.07*row)
            reach = rng.uniform(.38,.45)*(1-.05*row)
            blade(g,base,axis,.61*reach,reach,tone)
    blade(g,tip,(.04,.26,1),.115,.21,"sun leaf")
    return g


def spikes():
    # Tall flowering spires with a basal rosette and progressively tighter
    # whorls. Pale buds sit above the open magenta flowers.
    g = Geometry()
    rng = random.Random(229)
    for i in range(4):
        angle = i*2.4
        root = (.085*math.sin(angle),0,.085*math.cos(angle))
        tip = (root[0]*2.8,rng.uniform(.84,1.14),root[2]*2.8)
        shoot(g,[root,tip],[.011,.005],3,"deep leaf")
        for j in range(6):
            a = angle+j*2.4
            leaf = between(root,tip,.06+j*.044)
            blade(g,leaf,(math.cos(a),.75,math.sin(a)),.082,.39-j*.021,"sage")
        for j in range(6):
            p = between(root,tip,.68+j*.064)
            tone = "flower" if j < 4 else "bud"
            for k in range(3):
                b = angle+j*2.4+k*TAU/3
                axis = (math.cos(b),.52+.22*j,math.sin(b))
                blade(g,p,axis,.074-j*.006,.11-j*.011,tone)
    return g


def bed():
    m, roots = Model(MATERIALS), Geometry()
    soil(roots,3.72,1.54)
    m.place(m.part(roots),(0,0,0))
    shoots = [m.part(spray(seed)) for seed in (35,91)]
    flowers = m.part(spikes())
    rng = random.Random(2319)
    # Anchor every stem just inside the 31 mm mulch surface. The outer
    # shoots spread across the bed while the three centre shoots grow tall.
    for j,(x,z,size) in enumerate([(-1.25,.10,.72),(-.64,-.14,.84),(.02,.13,.78),
                                   (.63,-.14,.88),(1.20,.09,.70)]):
        for i in range(8):
            outer = i < 5
            yaw = j*1.7 + i*TAU/(5 if outer else 3)
            pitch = rng.uniform(.52,.79) if outer else rng.uniform(1.05,1.43)
            k = size*rng.uniform(.89,1.08)
            at = (x+.08*math.sin(yaw),.021,z+.08*math.cos(yaw))
            m.place(shoots[i%2],at,yaw,pitch,rng.uniform(-.26,.26),(k,k,k))
    for j,(x,z,h) in enumerate([(-1.44,-.23,.94),(-.61,.26,1.08),(.30,-.24,.98),(1.13,.25,1.03)]):
        m.place(flowers,(x,.021,z),j*1.75,size=(1,h,1))
    return m


if __name__ == "__main__":
    OUT.mkdir(parents=True,exist_ok=True)
    bed().save(OUT / "shrub-bed.glb",(1,.80,.84))

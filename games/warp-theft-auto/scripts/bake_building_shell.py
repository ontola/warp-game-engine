"""Bake the shared broken roofs, masonry and fallen facades of Port Meridian."""
import json
import math
import random
import sys
from pathlib import Path

GAME = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(GAME.parents[1] / "engine/tools"))
from plant_glb import Geometry, Material, Model, scale, unit

OUT = GAME / "assets/ruins"
MATERIALS = {
    name: Material(tuple((n / 255)**2.2 for n in bytes.fromhex(color)))
    for name, color in dict(
        pitch="33383a", charcoal="444747", dust="716c62", ash="878479",
        stone="a09681", mortar="c3b9a2", chalk="e1d3b3", tile="b57456",
        clay="855649", tide="488489", sand="b59876", shale="56585a",
        rust="985d40", paver="7e7162", iron="39494c", glass="7babad",
        sky="b2d8d0", smoke="514940", grit="8c7761",
    ).items()
}


def face(g, tone, normal, *points):
    a, b, c = points[:3]
    x, y, z = (u-v for u, v in zip(b, a))
    i, j, k = (u-v for u, v in zip(c, a))
    n = unit((y*k-z*j, z*i-x*k, x*j-y*i))
    if sum(u*v for u, v in zip(n, normal)) < 0:
        points = points[::-1]
        n = scale(n, -1)
    triangles = [(0, i, i+1) for i in range(1, len(points)-1)]
    g.patch(tone, [scale(p, 64) for p in points], [n]*len(points), triangles)


def roof(g, far):
    # The origin sits on top of the landable box. The chipped skirt extends
    # downward so scaling the part for different heights keeps that contact.
    rng = random.Random(4711)
    up = (0, 1, 0)
    face(g, "charcoal", up, (-.5,.018,-.5), (.5,.018,-.5), (.5,.018,.5), (-.5,.018,.5))
    count = 6 if far else 16
    for side in range(4):
        def corner(u, y, r=.501):
            return ((u,y,r), (r,y,-u), (-u,y,-r), (-r,y,u))[side]

        out = corner(0, 0)
        edge = [rng.uniform(-.48, -.19) for _ in range(count+1)]
        edge[count//3] -= .37
        edge[count-1] -= .22
        for i in range(count):
            l, r = i/count-.5, (i+1)/count-.5
            a, b = edge[i], edge[i+1]
            face(g, "pitch", out, corner(l,a), corner(r,b), corner(r,.02), corner(l,.02))
            y = rng.uniform(.033,.084)
            shade = rng.choice(("ash","dust","stone","ash","mortar"))
            face(g, shade, out, corner(l,a*.47,.502), corner(r,b*.47,.502),
                 corner(r,y,.502), corner(l,y,.502))
            face(g, shade, up, corner(l,y,.502), corner(r,y,.502),
                 corner(r,.018,.451), corner(l,.018,.451))
            if not far:
                # Pale wedge-shaped chips in the dark fascia, in uneven runs.
                face(g, rng.choice(("mortar","clay","tile","stone")), out,
                     corner(l,y,.503), corner(r,y,.503), corner(l+.012,a*.37,.503))
                if i%4 == 1:
                    face(g, "pitch", out, corner(r-.013,a*.35,.504),
                         corner(r-.006,y,.504), corner(r,b*.79,.504))

    if far:
        return
    for i in range(7):
        for j in range(10):
            x, z = -.44+i*.126, -.44+j*.088
            if rng.random() < .18:
                continue
            tone = rng.choice(("ash","dust","charcoal","dust","stone"))
            h = rng.uniform(.024, .044)
            face(g, tone, up, (x,h,z), (x+.122,h,z), (x+.122,h,z+.084), (x,h,z+.084))
            if rng.random() < .25:
                # A tilted shard and a dark lip catch the light over the tile.
                tip = (x+.035,.079,z+.083)
                face(g, "mortar", up, (x,h,z), (x+.107,h,z+.018), tip)
                face(g, "dust", (0,0,1), (x+.107,h,z+.018), (x+.035,h,z+.083), tip)


def wall(g, far):
    # Keep both LODs in the same centred unit box used by cars and walkers.
    rng = random.Random(2811)
    tops = [.30,.41,.42,.25,.38,.405,.5,.485,.32,.41,.45,.34,.355,.235]
    if far:
        tops = tops[::3]+[tops[-1]]
    count = len(tops)-1
    for i in range(count):
        x, u = i/count-.5, (i+1)/count-.5
        a,b = tops[i],tops[i+1]
        face(g, rng.choice(("ash","mortar","stone")), (0,1,0),
             (x,a,-.46), (u,b,-.46), (u,b,.46), (x,a,.46))
        for side in (1,-1):
            z = .46*side
            out = (0,0,side)
            face(g, "dust", out, (x,-.5,z), (u,-.5,z), (u,b,z), (x,a,z))
            face(g, "ash" if i%3 else "stone", out,
                 (x,a-.094,z*1.03), (u,b-.045,z*1.03), (u,b,z*1.03), (x,a,z*1.03))
    for x,h in ((-.5,tops[0]), (.5,tops[-1])):
        face(g, "dust", (x,0,0), (x,-.5,-.46), (x,-.5,.46), (x,h,.46), (x,h,-.46))
    for side in (1,-1):
        out = (0,0,side)
        plaster = [-.07,.2,.27,.12,.19,.3,.28,.1,-.12,.05,.22,.11,.08]
        for i in range(len(plaster)-1):
            x,u = i/12-.5,(i+1)/12-.5
            a,b = plaster[i],plaster[i+1]
            z = .49*side
            face(g, "mortar", out, (x,-.5,z), (u,-.5,z), (u,b,z), (x,a,z))
            face(g, "chalk", out, (x,a-.05,z*1.01), (u,b-.02,z*1.01),
                 (u,b,z*1.01), (x,a,z*1.01))
        z=.5*side
        face(g, "tide", out, (-.5,-.5,z), (.5,-.5,z), (.5,-.31,z), (-.5,-.31,z))
        if far:
            continue
        face(g, "chalk", out, (-.5,-.27,z), (.5,-.27,z), (.5,-.245,z), (-.5,-.245,z))
        for row in range(4):
            z = .468*side
            for i in range(14):
                x = -.49+i*.07+.035*(row%2)
                u = min(x+.066,.499)
                y = -.067+row*.098
                tone = rng.choice(("tile","clay","stone","ash","clay"))
                face(g, tone, out, (x,y,z), (u,y,z), (u,y+.079,z), (x+.003,y+.084,z))


def debris(g, far):
    """Four banks of rubble on a 24 m lot. No raised pieces on either centre line."""
    up = (0,1,0)
    tones = ("stone","ash","mortar","chalk","tile","clay","grit","shale")

    # Worn paving joins the four banks. Vary the broken perimeter and
    # leave traces of the old lobby tiles rather than a rectangular decal.
    rng = random.Random(4901)
    n = 5 if far else 13
    edge = []
    for k in range(4):
        for i in range(n):
            u,v = (2*i/n-1)*11.8,11.8-rng.uniform(0,1.35)
            edge.append(((u,v),(v,-u),(-u,-v),(-v,u))[k])
    for i,(x,z) in enumerate(edge):
        u,v = edge[i-1]
        face(g,"paver",up,(x,.006,z),(u,.006,v),(.54,.006,-.41))
    if not far:
        for i in range(-5,5):
            for j in range(-6,6):
                if (abs(i+.5)>1.5 and abs(j+.5)>2) or rng.random()<.28:
                    continue
                x,z = i*2.15+.04,j*1.82+.04
                tone = rng.choice(("dust","dust","grit","ash"))
                cut = rng.uniform(.0,.79) if rng.random()<.6 else 0
                floor = [(x,.014,z),(x+2.07,.014,z),(x+2.07,.014,z+1.74-cut)]
                if cut:
                    floor.append((x+2.07-cut,.014,z+1.74))
                face(g,tone,up,*floor,(x,.014,z+1.74))
        # Jagged dark seams with a pale rim between the old flagstones.
        for x,z,dx,dz in ((-3.1,-6,.62,.48),(5.1,4.2,-.77,-.32),(-5,2.1,1.2,-.51)):
            for i in range(6):
                u,v = x+dx+rng.uniform(-.31,.31),z+dz+rng.uniform(-.47,.47)
                w = .14-.018*i
                face(g,"smoke",up,(x,.017,z-w),(u,.017,v-w*.45),(u,.017,v),(x,.017,z))
                face(g,"sand",up,(x,.017,z),(x,.017,z+w*.33),(u,.017,v))
                x,z = u,v

    def island(x, z, width, depth, peak, seed):
        # Feather the edge in three colours. The centre has sharp folds
        # between angular grey banks rather than a single flat foundation.
        rng = random.Random(seed)
        n = 7 if far else 16
        def spoke(i):
            angle = math.tau*(i+rng.uniform(-.17,.17))/n
            return width*math.cos(angle)*rng.uniform(.82,1.08),depth*math.sin(angle)*rng.uniform(.84,1.12)
        rim = [spoke(i) for i in range(n)]
        ring = [(x+u,.015+seed*.0001,z+v) for u,v in rim]
        for size,h,palette in ((.82,.028,("grit","grit","sand")),
                                (.65,.058,("smoke","shale","smoke")),
                                (.36,peak,("dust","ash","shale","stone"))):
            if far and size==.82:
                continue
            inner = [(x+u*size,h*rng.uniform(.72,1.2),z+v*size) for u,v in rim]
            for i in range(n):
                face(g,rng.choice(palette),up,ring[i-1],ring[i],inner[i])
                face(g,rng.choice(palette),up,ring[i-1],inner[i],inner[i-1])
            ring = inner
        for i in range(n):
            face(g,"shale",up,ring[i-1],ring[i],(x,peak*1.38,z))

    def shard(x,z,w,d,h,yaw,tone,seed):
        rng = random.Random(seed)
        count = 4 if w<1.10 or far else 6
        top,foot = [],[]
        for i in range(count):
            a = math.tau*(i+rng.uniform(-.15,.15))/count
            u,v = w*.5*math.cos(a),d*.5*math.sin(a)
            dx = u*math.cos(yaw)-v*math.sin(yaw)
            dz = u*math.sin(yaw)+v*math.cos(yaw)
            top.append((x+dx*.79,h*(1+.35*math.cos(a)),z+dz*.79))
            foot.append((x+dx,-.024,z+dz))
        face(g,tone,up,*top)
        for i,p in enumerate(top):
            normal = (p[0]-x,0,p[2]-z)
            side = "smoke" if i%2 else "dust"
            if tone in ("tile","clay"):
                side = "rust" if i%2 else "clay"
            face(g,side,normal,foot[i-1],foot[i],p,top[i-1])
            if not far and w>1.10:
                # Sunlit slivers on the freshly chipped arrises.
                a = top[i-1]
                b = (x*.04+a[0]*.96,a[1]+.012,z*.04+a[2]*.96)
                face(g,"mortar" if i%2 else "sand",up,a,p,b)

    def window(x,z,yaw,height,tilt):
        # A tipped panel with the reveals and the metal sash still visible.
        c,s = math.cos(yaw),math.sin(yaw)
        def point(u,v,h):
            return x+c*u-s*v,height+tilt*v+.077*u+h,z+s*u+c*v
        def slab(u,v,w,d,h,top,light,side):
            uv = [(u+dx*w/2,v+dz*d/2) for dx,dz in ((-1,-1),(1,-1),(1,1),(-1,1))]
            cap = [point(a,b,top) for a,b in uv]
            bottom = [point(a,b,top-h) for a,b in uv]
            face(g,light,up,*cap)
            if far and h<.40:
                return
            for i,p in enumerate(cap):
                a = cap[i-1]
                face(g,side,(p[2]-a[2],0,a[0]-p[0]),bottom[i-1],bottom[i],p,a)
        slab(0,-1.23,4.55,.61,.53,0,"stone","dust")
        slab(.34,1.13,3.98,.49,.56,.035,"mortar","clay")
        for k in (-1,1):
            slab(1.91*k,0,.47,1.88,.5,0,"stone","dust")
        slab(.02,-.99,4.52,.17,.13,.09,"chalk","stone")
        slab(.40,1.28,3.84,.12,.08,.105,"tide","iron")
        for k in (-1,0,1):
            slab(1.62*k,0,.13,1.9,.15,-.035,"iron","shale")
        for k in (-1,1):
            slab(0,.84*k,3.24,.095,.15,-.04,"iron","shale")
        face(g,"glass",up,point(-1.59,-.84,-.09),point(-.04,-.84,-.09),
             point(-.04,-.09,-.09),point(-1.59,.78,-.09))
        face(g,"glass",up,point(.04,.83,-.09),point(.62,.83,-.09),point(.04,.07,-.09))
        if not far:
            face(g,"sky",up,point(-1.59,.58,-.083),point(-.07,-.12,-.083),point(-1.59,.78,-.083))
            for i in range(10):
                slab(-1.95+.42*i,-1.34,.395,.29,.06,.025,"tile" if i%3 else "clay","dust")

    for k,(x,z) in enumerate(((7.84,-8.63),(-8.28,-7.10),(-7.77,8.07),(8.3,6.52))):
        sx,sz = math.copysign(1,x),math.copysign(1,z)
        island(x,z,5.25,6.05 if k==3 else 5.44,.47,41+k)
        rng = random.Random(1357+k)
        for i in range(11):
            a = math.tau*(i+.22*k)/11
            q = rng.uniform(.72,1.04)
            dx,dz = math.cos(a)*2.34*q,math.sin(a)*2.85*q
            w = rng.uniform(1.65,3.30)
            h = rng.uniform(.44,.95)
            depth,tone = w*rng.uniform(.43,.88),rng.choice(tones)
            if not far or i in (0,1,3,5,7,9):
                shard(x+dx,z+dz,w,depth,h,a+.93,tone,k*91+i)
        if k in (0,2):
            window(x,z,.22 if k==0 else -.42,.74,.28*sz)
        else:
            shard(x,z,5.2,3.15,.85,.48*k,"stone" if k==1 else "tile",139+k)
            shard(x+sx,z+.52,3.1,1.35,1.06,1.4*k,"mortar",239+k)
        if far:
            continue
        for i in range(25):
            u = rng.uniform(4.5,11.9)
            v = rng.uniform(3.92,12.13)
            if math.hypot(u-8,v-8)<2.6:
                continue
            w = rng.uniform(.21,1.08)
            shard(sx*u,sz*v,w,w*.69,.09+.38*w,i*1.88,rng.choice(tones),300+i+k*41)
        for i in range(82):
            u = sx*rng.uniform(1.32,12.27)
            v = sz*rng.uniform(1.4,12.34)
            r = rng.uniform(.05,.29)
            face(g,rng.choice(tones),up,(u-r,.025,v),(u,.04+r*.18,v+r),(u+r,.027,v-r*.58))

    # Even on the narrowest hotels the clear cross is more than 4 m wide.
    for points,_,_ in g.groups.values():
        for x,y,z in points:
            if y>64*.13:
                assert abs(x)>64*4 and abs(z)>64*2.7,(x/64,y/64,z/64)


def bake(name, generate, threshold):
    for suffix in ("","_far"):
        g = Geometry()
        generate(g, bool(suffix))
        if name == "wall-piece":
            xyz = list(zip(*(p for points,_,_ in g.groups.values() for p in points)))
            assert all(min(axis) == -32 and max(axis) == 32 for axis in xyz)
        model = Model(MATERIALS)
        model.place(model.part(g), (0,0,0))
        path = OUT / f"{name}{suffix}.glb"
        model.save(path, (1/64,)*3)
        print(path.name, sum(len(ix)//3 for _,_,ix in g.groups.values()), "triangles", path.stat().st_size, "bytes")
    manifest = {"levels":[{"model":f"{name}_far.glb","below_px":threshold}]}
    (OUT / f"{name}.lods.json").write_text(json.dumps(manifest)+"\n", encoding="utf-8")


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    bake("roof-edge", roof, 190)
    bake("wall-piece", wall, 95)
    bake("debris-field", debris, 140)

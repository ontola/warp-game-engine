"""Fit the original CC0 Innerscene bodies to Port Meridian's standard rolling chassis."""
import argparse
import gzip
import json
from pathlib import Path
import sys

GAME=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(GAME.parents[1]/"engine/tools"))
from vehicle_body import (Coachwork, MATERIALS, FRAME, BONNET, LF, RF, LR, RR, BOOT,
                          bounds, norm, read_nodes, simplify)

CARS=GAME/"assets/cars"
SOURCE=Path(__file__).with_name("source")
RECIPES={"sport":"coupe","wagon":"estate"}
# Sideways' textured rally bodies on the same chassis (bake_sideways_car.py).
# Shut lines are measured from the source mesh in its own axle frame.
TEXTURED={"hatch":dict(id="hatch",source="asti_stradale.glb",doors=(-.75,.285,1.08),belt=.56,
    bonnet=(-.80,.44),boot=(1.13,.21),glass_from=.555,seat=(.40,.03,-.10)),
    # Sideways' mid-engined MV6: two doors, a short nose and the engine cover behind the cabin.
    "mv6":dict(id="mv6",source="mv6.glb",doors=(-.72,.57,.57),belt=.62,sill=-.06,
    bonnet=(-.74,.50),boot=(1.50,.58),glass_from=.63,seat=(.38,.06,.02),axles=[-1.142,1.142,.325,.79])}
WELD=.0015
SMOOTH=.035
PAINTS={"teal":(.018,.17,.22),"ochre":(.68,.28,.046),"pearl":(.81,.76,.61),"vermilion":(.50,.055,.035)}
SURFACES={
    "glass":((.10,.16,.19),.08,.05),"rubber":((.023,.026,.031),.79,0),
    "chrome":((.45,.46,.47),.26,.76),"seat":((.058,.063,.069),.88,0),
    "headlight":((.62,.68,.66),.39,.06),"tail":((.54,.020,.018),.29,.12),
    "amber":((.78,.24,.027),.28,.14),"plate":((.77,.76,.68),.58,.1),
}
# The four mounted wheels are already shared independent meshes. Small buried
# lamp and tyre internals are omitted before batching the rest of the real model.
OMIT=("original tyre","continuous circumferential","directional tread","deep wheel barrel",
      "machined alloy","cast swept alloy","visible brake","brake caliper","wheel hex",
      "wheel bearing","grille inner mesh","recessed projector optical","rear parking sensor",
      "wheelhouse inner liner","tail lamp optical separator","tail lamp reflective optical",
      "rolled fender lip","faceted headlamp reflector","fine headlamp perimeter gasket")


# Procedural car surfaces (extras.warpCar, render car_material.wgsl): the
# lacquer, flakes and road grime Sideways' cars wear. Port Meridian's cars
# are daily drivers: light dust and a few swirls, no rally mud.
FINISHES={"teal":dict(finish="metallic",flake=.5,flake_size=.0006,flake_spread=.3),
    "ochre":dict(finish="solid"),
    "pearl":dict(finish="pearl",second=(.62,.66,.78),flake=.3,flake_size=.0004,flake_spread=.35),
    "vermilion":dict(finish="metallic",flake=.45,flake_size=.0005,flake_spread=.25)}
PARTS_CAR={"chrome":dict(kind="chrome",fade=.05,dust=.1),"rubber":dict(kind="rubber",fade=.25,dust=.15),
    "seat":dict(kind="plastic")}
# Front axle z, rear axle z, wheel radius and half track of the shared chassis.
AXLES=[-1.262,1.262,.331,.759]


def materials(paint,burnt=False,body=None,axles=AXLES):
    result=[]
    for name in MATERIALS:
        rgb,rough,metal=(PAINTS[paint],.27,.52) if name=="paint" else SURFACES[name]
        alpha=.34 if name=="glass" else 1
        if burnt:
            rgb,rough,metal=((.047,.039,.033),.90,.09) if name=="paint" else ((.027,.025,.024),.92,.04)
            if name=="glass": rgb,rough,metal,alpha=(.024,.030,.030),.56,.02,.54
        mat=dict(name="Body_"+name.capitalize(),pbrMetallicRoughness=dict(
            baseColorFactor=[*rgb,alpha],roughnessFactor=rough,metallicFactor=metal))
        if name=="glass": mat.update(alphaMode="BLEND",doubleSided=True)
        elif burnt: mat.update(extras={"warpSurface":220})
        else:
            # Keep the authored smooth normals in every cluster LOD (as the Toyama does).
            extras={"warpPreserveShading":True}
            car=dict(FINISHES[paint],clearcoat=1,coat_roughness=.03,orange_peel=.3,scratches=.08,swirls=.2,
                dust=.12,seed=17+list(PAINTS).index(paint)) if name=="paint" else PARTS_CAR.get(name)
            if car and body:
                extras["warpCar"]=dict(car,body=body,axles=axles)
            mat.update(extras=extras)
        result.append(mat)
    return result


def surface(name, material):
    if "lens" in name and "revers" in name: return "headlight"
    return {"black":"rubber","rubber":"rubber","paint":"paint","redlens":"tail","white":"plate",
            "clearlens":"headlight","chrome":"chrome","steel":"chrome","seat":"seat","interior":"seat",
            "glass":"glass"}[material.split(".")[0]]


def glazing(points, axis):
    """Use the convex outline of the actual curved pane in its broadest projection."""
    coords=sorted(set((round(p[axis],4),round(p[1],4),p) for p in points))
    def route(seq):
        stack=[]
        for p in seq:
            while len(stack)>1:
                a,b=stack[-2:]
                if (b[0]-a[0])*(p[1]-a[1])-(b[1]-a[1])*(p[0]-a[0])>.0001:break
                stack.pop()
            stack.append(p)
        return stack[:-1]
    ring=route(coords)+route(reversed(coords))
    return [p for _,__,p in ring]


def facet(body, part, material, points, outward):
    a,b,c=points
    u=[x-y for x,y in zip(b,a)]
    v=[x-y for x,y in zip(c,a)]
    n=norm((u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0]))
    if sum(x*y for x,y in zip(n,outward))<0:
        n=tuple(-q for q in n)
        points=(a,c,b)
    body.triangle(part,material,points,(n,n,n))


def pane_mesh(body,part,material,rim,outward,gasket=False):
    # The source panes are closed solids. Fit one surface between the original
    # border vertices so the same pane cannot contribute multiple alpha layers.
    center=[sum(q)/len(rim) for q in zip(*rim)]
    if gasket:
        inner=[tuple(c+(q-c)*(.981 if i!=1 else .943) for i,(q,c) in enumerate(zip(p,center))) for p in rim]
        for i,a in enumerate(rim):
            j=(i+1)%len(rim)
            facet(body,part,"rubber",(a,rim[j],inner[j]),outward)
            facet(body,part,"rubber",(a,inner[j],inner[i]),outward)
    else:inner=rim
    for i,a in enumerate(inner):
        facet(body,part,material,(tuple(center),a,inner[(i+1)%len(inner)]),outward)
    return inner


def cook(source):
    meshes=list(read_nodes(gzip.decompress((SOURCE/("innerscene-"+source+".glb.gz")).read_bytes())))
    tyres=[bounds(m.points) for m in meshes if m.name.startswith("Original tyre carcass")]
    if len(tyres)!=4: raise ValueError("measure four original mounted tyres")
    hubs=[[(lo+hi)*.5 for lo,hi in box] for box in tyres]
    xmid=sum(p[0] for p in hubs)/4
    zmid=sum(p[2] for p in hubs)/4
    ymid=sum(p[1] for p in hubs)/4
    longitudinal=2.524/(max(p[0] for p in hubs)-min(p[0] for p in hubs))
    lateral=1.518/(max(p[2] for p in hubs)-min(p[2] for p in hubs))
    vertical=.662/(tyres[0][1][1]-tyres[0][1][0])
    def to_car(p):
        return (-(p[2]-zmid)*lateral,(p[1]-ymid)*vertical,(p[0]-xmid)*longitudinal)
    for m in meshes:
        m.points=[to_car(p) for p in m.points]
        m.normals=[norm((-p[2]/lateral,p[1]/vertical,p[0]/longitudinal)) for p in m.normals]

    side_doors=[bounds(m.points) for m in meshes if m.name.startswith("Separate closed door panel") and m.material=="paint" and m.points[0][0]>0]
    side_doors.sort(key=lambda b:b[2][0])
    door_a, door_b=side_doors[0][2][0],side_doors[-1][2][1]
    pillar=side_doors[0][2][1]
    belt=max(b[1][1] for b in side_doors)
    bonnet_end=min(p[2] for m in meshes if m.name=="Raked transparent windscreen" for p in m.points)
    boot_start=min(p[2] for m in meshes if m.name.startswith("Rear transparent") and "seal" not in m.name for p in m.points)
    cushion=min((bounds(m.points) for m in meshes if m.name.startswith("Contoured seat cushion") and m.points[0][0]>0),key=lambda b:b[2][0])
    seat=(sum(cushion[0])*.5,cushion[1][1]-.24,sum(cushion[2])*.5)
    body=Coachwork(); windows=[]; envelope=[]
    for m in meshes:
        name=m.name.lower()
        if name.startswith(OMIT) or "rubber seal" in name: continue
        mat=surface(name,m.material)
        box=bounds(m.points)
        mid=[(lo+hi)*.5 for lo,hi in box]
        door=LF if mid[0]<0 else RF
        if mid[2]>pillar and len(side_doors)>1: door+=2
        if mat=="glass":
            axis=2 if box[0][1]-box[0][0] < box[2][1]-box[2][0] else 0
            rim=glazing(m.points,axis)
            if len(rim)<3:raise ValueError(f"degenerate window: {m.name}")

        owner=FRAME
        if ("door" in name or "mirror" in name or name.startswith("flush handle")):
            owner=door
        elif name.startswith(("rear transparent","rear spoiler","deck-attached","painted rear glass","rear registration","rear plate recess")):
            owner=BOOT
        elif name.startswith("hood panel"): owner=BONNET
        shell="fourteen-section body shell" in name
        # Retain body, doors, glass and the ends for broad-phase contacts. Ignore
        # mirror stalks and the slim wing/rails when wrapping the main envelope.
        if shell or mat=="glass" or name.startswith(("crowned roof","formed painted rear bumper","front splitter")):
            envelope.append(m.points)
        # Join bevels narrower than a few centimetres. Each primitive keeps its
        # own vertices, so the outer lens never collapses into the reflector behind it.
        if mat=="glass":
            outward=(mid[0],.20,0) if axis==2 else (0,.4,mid[2])
            windows.append(pane_mesh(body,owner,mat,rim,outward,gasket=True))
            continue
        if name.startswith(("flush swept transparent headlamp","flush corner wrapping ruby lamp","clear reversing lens")):
            # Lenses fit directly ahead of the corresponding moulded fascia.
            # Preserve the source's swept outline and emit one outside face.
            sign=-1 if mid[2]<0 else 1
            # Distinct surfaces for the reversing inset above the ruby lens.
            offset=.027 if name.startswith("clear reversing") else .016
            lens=[(x,y,z+sign*offset) for x,y,z in glazing(m.points,0)]
            pane_mesh(body,owner,mat,lens,(0,.10,sign))
            continue
        # Quadric decimation keeps each surface's shape at a fraction of its
        # triangles, most for the paint shell and least for the cabin.
        # Vertex clustering (the old cook) folded the shell and broke its
        # shading normals.
        points,normals,faces=simplify(m.points,m.normals,m.indices,WELD)
        keep=decimation(name,shell)
        if keep<1 and len(faces)>40:
            points,normals,faces=decimate(points,normals,faces,keep)
        if shell:
            # Panels follow straight cuts through the shell: each triangle is
            # clipped at the bonnet and boot shut lines and the door edges,
            # so a seam is one clean line instead of a triangle staircase.
            polys=[([points[i] for i in f],[normals[i] for i in f]) for f in faces]
            lids=lambda ahead:[sum(p[1] for p in c)/3 for c,n in polys
                if ahead(sum(p[2] for p in c)/3) and abs(sum(p[0] for p in c)/3)<.67 and sum(q[1] for q in n)/3>.45]
            bonnet_y=quantile(lids(lambda z:z<bonnet_end),.04)
            boot_y=quantile(lids(lambda z:z>boot_start),.04)
            lid=lambda c:min(p[2] for p in c)<bonnet_end or max(p[2] for p in c)>boot_start
            door=lambda c:max(p[2] for p in c)>door_a and min(p[2] for p in c)<door_b and min(p[1] for p in c)<belt+.015
            near=lambda c,axis,value,w:abs(sum(p[axis] for p in c)/len(c)-value)<w
            cuts=((2,bonnet_end,lambda c:near(c,0,0,.67)),(2,boot_start,lambda c:near(c,0,0,.67)),
                  (0,-.67,lid),(0,.67,lid),
                  (1,bonnet_y,lambda c:max(p[2] for p in c)<bonnet_end+.05),(1,boot_y,lambda c:min(p[2] for p in c)>boot_start-.05),
                  (2,door_a,lambda c:near(c,1,0,.6) and not near(c,0,0,.55)),(2,door_b,lambda c:near(c,1,0,.6) and not near(c,0,0,.55)),
                  (2,pillar,lambda c:near(c,1,0,.6) and not near(c,0,0,.55)),(0,-.62,door),(0,.62,door),
                  (1,belt+.015,lambda c:door(c) and not near(c,0,0,.55)))
            for axis,value,where in cuts:
                polys=[half for poly in polys for half in (clip(poly,axis,value) if where(poly[0]) else (poly,))]
            faces=[]
            for corners,ns in polys:
                for i in range(1,len(corners)-1):
                    faces.append(((corners[0],corners[i],corners[i+1]),(ns[0],ns[i],ns[i+1])))
        else:
            faces=[([points[i] for i in f],[normals[i] for i in f]) for f in faces]
        for corners,ns in faces:
            part=owner
            if shell:
                x,y,z=(sum(a)/3 for a in zip(*corners))
                upward=sum(n[1] for n in ns)/3
                # Under the glass the original car has a closed body cap.
                # Its outside paint would be visible through every window.
                if bonnet_end<z<boot_start and abs(x)<.72 and upward>.55 and y>belt-.12:
                    continue
                if z<bonnet_end and abs(x)<.67 and y>bonnet_y:part=BONNET
                elif z>boot_start and abs(x)<.67 and y>boot_y:part=BOOT
                elif door_a<z<door_b and abs(x)>.62 and y<belt+.015:
                    part=(LF if x<0 else RF)+(2 if z>pillar and len(side_doors)>1 else 0)
                    corners=[(cx*.979,cy,cz) for cx,cy,cz in corners]
            body.triangle(part,mat,corners,ns)
    points=[p for group in envelope for p in group]
    ext=bounds(points)
    front,back=ext[2]
    sections=[]
    # The cross section spans half a sample interval. Smooth the roof down to
    # the bonnet at the outer stations rather than considering the entire car.
    for i in range(18):
        z=front+(back-front)*i/17
        near=[p for p in points if abs(p[2]-z)<(back-front)/30]
        if not near:continue
        high=max(p[1] for p in near)
        w=max(abs(p[0]) for p in near)
        roof=max(abs(p[0]) for p in near if p[1]>=high-.09)
        sections.append((z,2*w,2*max(w*.64,roof),high))
    doc,packed,halves=body.pack()
    return doc,packed,halves,(ext[1],door_a,pillar,door_b,belt,seat,sections,windows)


def quantile(values, q):
    values=sorted(values)
    return values[int(q*(len(values)-1))]


def clip(poly, axis, value):
    """Split a convex polygon (corners, normals) by the plane p[axis]=value."""
    corners,ns=poly
    side=[p[axis]-value for p in corners]
    if all(d>=-1e-7 for d in side) or all(d<=1e-7 for d in side): return [poly]
    lo,hi=([],[]),([],[])
    for i,(p,n,d) in enumerate(zip(corners,ns,side)):
        j=(i+1)%len(corners)
        for out,keep in ((lo,d<=0),(hi,d>=0)):
            if keep: out[0].append(p); out[1].append(n)
        e=side[j]
        if (d<0<e) or (e<0<d):
            t=d/(d-e)
            q=tuple(a+(b-a)*t for a,b in zip(p,corners[j]))
            q=tuple(round(c,6) for c in q[:axis])+(value,)+tuple(round(c,6) for c in q[axis+1:])
            m=norm(tuple(a+(b-a)*t for a,b in zip(n,ns[j])))
            for out in (lo,hi): out[0].append(q); out[1].append(m)
    return [h for h in (lo,hi) if len(h[0])>=3]


# Fraction of triangles kept per source piece (glazing is rebuilt as panes).
def decimation(name, shell):
    if shell: return .55
    if name.startswith(("crowned roof","separate closed door","hood panel")): return .6
    if name.startswith(("door shut seam","steering","contoured seat","seat head","mirror reflective","short mirror",
        "wheelhouse","recessed grille","fog","exhaust","center console","interior","instrument")):
        return .15
    return .35


def decimate(points, normals, faces, keep):
    """Quadric edge collapse (fast_simplification) to `keep` of the triangles,
    open borders fixed. Hard edges are borders (their vertices are split). Each
    new vertex takes the source surface's normal, filtered over SMOOTH metres
    and over source normals within 60 degrees of its new faces: clear coat
    mirrors the horizon, so a normal from the coarse faces alone shows every
    collapsed edge as a wave in that reflection."""
    import numpy as np
    import fast_simplification
    src=np.array(points); srcn=np.array(normals)
    out,tris=fast_simplification.simplify(src,np.array(faces,dtype=np.int32),
        target_reduction=1-keep,agg=3,preserve_border=True)
    a,b,c=(out[tris[:,k]] for k in range(3))
    face=np.cross(b-a,c-a)
    acc=np.zeros_like(out)
    for k in range(3): np.add.at(acc,tris[:,k],face)
    cells={}
    for i,key in enumerate(map(tuple,np.floor(src/SMOOTH).astype(int))):
        cells.setdefault(key,[]).append(i)
    verts=[tuple(round(float(x),6) for x in p) for p in out]
    ns=[]
    for p,n in zip(out,acc):
        if np.dot(n,n)<=1e-20: n=srcn[int(np.argmin(((src-p)**2).sum(1)))]
        n=n/np.linalg.norm(n)
        cx,cy,cz=np.floor(p/SMOOTH).astype(int)
        near=[i for dx in (-1,0,1) for dy in (-1,0,1) for dz in (-1,0,1) for i in cells.get((cx+dx,cy+dy,cz+dz),())]
        if near:
            q=src[near]; m=srcn[near]
            w=np.exp(-((q-p)**2).sum(1)/(.5*SMOOTH)**2)*(m@n>.5)
            if w.sum()>1e-6:
                f=(m*w[:,None]).sum(0)
                if np.dot(f,f)>1e-12: n=f
        ns.append(norm(tuple(float(x) for x in n)))
    return verts,ns,[tuple(int(i) for i in t) for t in tris]


def vec(row):
    return "v("+",".join(f"{n:.5f}".rstrip("0").rstrip(".") for n in row)+")"


def grime_box(info):
    """Object-space min y, max y, min z, max z of the body for the dust film."""
    (bottom,top),*_,sections,_=info
    return [round(bottom,4),round(top,4),round(sections[0][0],4),round(sections[-1][0],4)]


def textured_materials(tables, burnt):
    """Materials, textures and images for a Sideways body's own atlases."""
    mats,textures,images=[],[],[]
    def texture(file):
        if file not in images: images.append(file)
        textures.append(dict(source=images.index(file)))
        return dict(index=len(textures)-1)
    for t in tables:
        if burnt:
            mats.append(dict(name=t["name"],pbrMetallicRoughness=dict(baseColorFactor=[.021,.020,.019,1],
                roughnessFactor=.95,metallicFactor=.02),extras={"warpSurface":220}))
            continue
        pbr=dict(t["pbr"])
        if "base" in t["maps"]: pbr["baseColorTexture"]=texture(t["maps"]["base"])
        if "mr" in t["maps"]: pbr["metallicRoughnessTexture"]=texture(t["maps"]["mr"])
        mat=dict(name=t["name"],pbrMetallicRoughness=pbr,doubleSided=True)
        if "normal" in t["maps"]: mat["normalTexture"]=texture(t["maps"]["normal"])
        if t["blend"]: mat["alphaMode"]="BLEND"
        mats.append(mat)
    return mats,[dict(uri=f) for f in images],textures


def bake():
    metadata=["-- Generated by scripts/bake_fleet.py from the original car meshes.","local v=vector.create","return {"]
    import bake_sideways_car
    import bake_van
    recipes=([(name,source,None) for name,source in RECIPES.items()]+[(name,spec,True) for name,spec in TEXTURED.items()]
             +[("van",dict(axles=[-bake_van.HUB,bake_van.HUB,.331,bake_van.TRACK/2]),bake_van)])
    for name,source,sideways in recipes:
        tables=[]
        if sideways is bake_van:
            doc,packed,halves,info,tables,atlases=bake_van.cook()
        elif sideways:
            doc,packed,halves,info,tables,atlases=bake_sideways_car.cook(source)
            for file,data in sorted(atlases.items()): yield CARS/file,data
        else:
            doc,packed,halves,info=cook(source)
        binary=name+"-body.bin"
        yield CARS/binary,packed
        doc["buffers"]=[dict(uri=binary,byteLength=len(packed))]
        def finish(mats,burnt):
            extra,images,textures=textured_materials(tables,burnt)
            doc["materials"]=mats+extra
            for key,rows in (("images",images),("textures",textures)):
                if rows: doc[key]=rows
                else: doc.pop(key,None)
        for paint in PAINTS:
            finish(materials(paint,body=grime_box(info),axles=source.get("axles",AXLES) if sideways else AXLES),False)
            yield CARS/f"{name}-{paint}.gltf",(json.dumps(doc,separators=(",",":"))+"\n").encode()
        finish(materials("teal",True),True)
        yield CARS/f"{name}-wreck.gltf",(json.dumps(doc,separators=(",",":"))+"\n").encode()
        (bottom,top),da,split,db,belt,seat,sections,windows=info
        metadata.extend((f"    {name}={{",f"        top={top:.4f}, bottom={bottom:.4f},",
            f"        seat={vec(seat)},",f"        frontDoor={da:.4f}, pillar={split:.4f}, rearDoor={db:.4f}, doorTop={belt:.4f},",
            "        half={"+",".join(f"[{i}]={vec(h)}" for i,h in halves.items() if i)+"},","        sections={"))
        for z,w,r,h in sections:
            metadata.append(f"            {{z={z:.4f}, width={w:.4f}, roofWidth={r:.4f}, top={h:.4f}}},")
        metadata.extend(("        },","        windows={"))
        for ring in windows:
            metadata.append("            {"+",".join(vec(p) for p in ring)+"},")
        metadata.extend(("        },","    },"))
    metadata.append("}")
    yield GAME/"coachwork_data.module.luau",("\n".join(metadata)+"\n").encode()


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check",action="store_true")
    args=parser.parse_args()
    for path,data in bake():
        if args.check:
            actual=path.read_bytes()
            if path.suffix in (".gltf",".luau"):actual=actual.replace(b"\r\n",b"\n")
            if data!=actual:raise SystemExit(f"Rebake {path.name}")
        else:
            path.write_bytes(data)

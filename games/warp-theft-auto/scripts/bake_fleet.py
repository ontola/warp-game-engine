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
PAINTS={"teal":(.018,.17,.22),"ochre":(.68,.28,.046),"pearl":(.81,.76,.61),"vermilion":(.50,.055,.035)}
SURFACES={
    "glass":((.064,.108,.142),.43,0),"rubber":((.023,.026,.031),.79,0),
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


def materials(paint,burnt=False):
    result=[]
    for name in MATERIALS:
        rgb,rough,metal=(PAINTS[paint],.27,.52) if name=="paint" else SURFACES[name]
        alpha=.22 if name=="glass" else 1
        if burnt:
            rgb,rough,metal=((.047,.039,.033),.90,.09) if name=="paint" else ((.027,.025,.024),.92,.04)
            if name=="glass": rgb,rough,metal,alpha=(.024,.030,.030),.56,.02,.54
        mat=dict(name="Body_"+name.capitalize(),pbrMetallicRoughness=dict(
            baseColorFactor=[*rgb,alpha],roughnessFactor=rough,metallicFactor=metal))
        if name=="glass": mat.update(alphaMode="BLEND",doubleSided=True)
        elif burnt: mat.update(extras={"warpSurface":220})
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
        if "seat" in name or name.startswith(("wheelhouse","grille","steering","contoured","instrument","rolled fender")):
            cell=.087
        elif name.startswith(("crowned roof","painted rear glass","windscreen base","separate closed door")):
            cell=.060
        else:
            cell=.034 if shell else .045
        points,normals,faces=simplify(m.points,m.normals,m.indices,cell)
        for indices in faces:
            corners=[points[i] for i in indices]
            ns=[normals[i] for i in indices]
            part=owner
            if shell:
                x,y,z=(sum(a)/3 for a in zip(*corners))
                upward=sum(n[1] for n in ns)/3
                # Under the glass the original car has a closed body cap.
                # Its outside paint would be visible through every window.
                if bonnet_end<z<boot_start and abs(x)<.72 and upward>.55 and y>belt-.12:
                    continue
                if z<bonnet_end and abs(x)<.67 and upward>.45:part=BONNET
                elif z>boot_start and abs(x)<.67 and upward>.45:part=BOOT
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


def vec(row):
    return "v("+",".join(f"{n:.5f}".rstrip("0").rstrip(".") for n in row)+")"


def bake():
    metadata=["-- Generated by scripts/bake_fleet.py from the original car meshes.","local v=vector.create","return {"]
    for name,source in RECIPES.items():
        doc,packed,halves,info=cook(source)
        binary=name+"-body.bin"
        yield CARS/binary,packed
        doc["buffers"]=[dict(uri=binary,byteLength=len(packed))]
        for paint in PAINTS:
            doc["materials"]=materials(paint)
            yield CARS/f"{name}-{paint}.gltf",(json.dumps(doc,separators=(",",":"))+"\n").encode()
        doc["materials"]=materials("teal",True)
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
            if path.suffix!=".bin":actual=actual.replace(b"\r\n",b"\n")
            if data!=actual:raise SystemExit(f"Rebake {path.name}")
        else:
            path.write_bytes(data)

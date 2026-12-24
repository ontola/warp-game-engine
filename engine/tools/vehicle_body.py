"""Offline mesh preparation for reusable road vehicles. Inputs are standard GLB.

Read scene-space primitives, map them into the simulation's axle space and batch
by detachable panel and material. Geometry is shared across paint/wreck glTFs.
"""
from collections import defaultdict
from dataclasses import dataclass
import json
import math
import struct

PARTS = ("frame", "bonnet", "door-lf", "door-rf", "door-lr", "door-rr", "boot")
MATERIALS = ("paint", "glass", "rubber", "chrome", "seat", "headlight", "tail", "amber", "plate")
FRAME, BONNET, LF, RF, LR, RR, BOOT = range(len(PARTS))


def norm(v):
    l = math.sqrt(sum(x*x for x in v))
    return tuple(x/l for x in v) if l else (0.,1.,0.)


def quat(v, q):
    x,y,z,w = q
    a,b,c = v
    tx,ty,tz = 2*(y*c-z*b), 2*(z*a-x*c), 2*(x*b-y*a)
    return (a+w*tx+y*tz-z*ty, b+w*ty+z*tx-x*tz, c+w*tz+x*ty-y*tx)


@dataclass
class SourcePrimitive:
    name: str
    material: str
    points: list
    normals: list
    indices: list


def read_nodes(raw):
    """Read indexed triangle primitives and flatten hierarchical TRS transforms."""
    magic, version, size, length, kind = struct.unpack_from("<4s4I", raw)
    if magic != b"glTF" or version!=2 or size!=len(raw) or kind!=0x4E4F534A:
        raise ValueError("expected binary glTF 2")
    d = json.loads(raw[20:20+length])
    blob = memoryview(raw)[28+length:]
    def rows(i,fmt):
        a = d["accessors"][i]
        v = d["bufferViews"][a["bufferView"]]
        unpack = struct.Struct("<"+fmt)
        offset = a.get("byteOffset",0)+v.get("byteOffset",0)
        stride = v.get("byteStride",unpack.size)
        return [unpack.unpack_from(blob,offset+j*stride) for j in range(a["count"])]
    def walk(index, ancestors):
        node = d["nodes"][index]
        if "matrix" in node:
            raise ValueError("bake matrix-based nodes to TRS first")
        transforms = [(node.get("translation"),node.get("rotation"),node.get("scale"))]+ancestors
        def transform(v,normal):
            for t,r,s in transforms:
                if s:
                    v = tuple(x/k if normal else x*k for x,k in zip(v,s))
                if r: v = quat(v,r)
                if t and not normal: v = tuple(x+k for x,k in zip(v,t))
            return norm(v) if normal else v
        if "mesh" in node:
            mirrored=math.prod(math.prod(s) for _,_,s in transforms if s)<0
            for p in d["meshes"][node["mesh"]]["primitives"]:
                if p.get("mode",4)!=4: continue
                attrs = p["attributes"]
                pts = [transform(v,False) for v in rows(attrs["POSITION"],"3f")]
                nrm = [transform(v,True) for v in rows(attrs["NORMAL"],"3f")]
                i=p["indices"]
                fmt={5121:"B",5123:"H",5125:"I"}[d["accessors"][i]["componentType"]]
                idx=[v for v, in rows(i,fmt)]
                if mirrored:
                    for k in range(0,len(idx),3): idx[k+1],idx[k+2]=idx[k+2],idx[k+1]
                yield SourcePrimitive(node.get("name",""),d["materials"][p["material"]]["name"],pts,nrm,idx)
        for child in node.get("children",[]):
            yield from walk(child,transforms)
    for i in d["scenes"][d.get("scene",0)]["nodes"]:
        yield from walk(i,[])


def bounds(points):
    return list(zip(map(min,zip(*points)),map(max,zip(*points))))


def simplify(points, normals, indices, cell):
    """Merge vertices within a source piece using a local precision in metres. Hard normals may split
    vertices at the same simplified position, so glazing and body creases survive."""
    buckets=defaultdict(set)
    keys=[]
    for p in points:
        width=cell(p) if callable(cell) else cell
        key=(width,*(round(v/width) for v in p))
        buckets[key].add(p)
        keys.append(key)
    positions={k:tuple(sum(v)/len(ps) for v in zip(*sorted(ps))) for k,ps in buckets.items()}
    verts=[]; ns=[]; remap=[]; by_normal={}
    for k,n in zip(keys,normals):
        key=(k,tuple(round(x*4) for x in n))
        index=by_normal.get(key)
        if index is None:
            index=len(verts);by_normal[key]=index;verts.append(positions[k]);ns.append([0.,0.,0.])
        for j in range(3): ns[index][j]+=n[j]
        remap.append(index)
    faces=[]
    for i in range(0,len(indices),3):
        a,b,c=(remap[j] for j in indices[i:i+3])
        if verts[a]!=verts[b] and verts[b]!=verts[c] and verts[c]!=verts[a]:
            faces.append((a,b,c))
    return verts,[norm(n) for n in ns],faces


class Coachwork:
    def __init__(self):
        self.batches=defaultdict(dict)
        self.faces=defaultdict(list)

    def triangle(self,part,material,points,normals,uvs=None):
        group=part,material
        batch=self.batches[group]
        indices=self.faces[group]
        for p,n,uv in zip(points,normals,uvs or [None]*3):
            key=(p,n,uv) if uvs else (p,n)
            indices.append(batch.setdefault(key,len(batch)))

    def pack(self,materials=MATERIALS):
        """Return descriptor, shared binary data, and detached half-extents by id.
        Batches of textured materials carry (position, normal, uv) keys."""
        data,views,accessors,meshes,nodes=bytearray(),[],[],[],[]
        def attribute(rows,fmt,component,kind,box=False):
            data.extend(bytes(-len(data)%4))
            start=len(data);pack=struct.Struct("<"+fmt).pack
            for row in rows: data.extend(pack(*row))
            views.append(dict(buffer=0,byteOffset=start,byteLength=len(data)-start))
            a=dict(bufferView=len(views)-1,componentType=component,count=len(rows),type=kind)
            if box:
                a.update(min=list(map(min,zip(*rows))),max=list(map(max,zip(*rows))))
            accessors.append(a)
            return len(accessors)-1
        halves={}
        for part,name in enumerate(PARTS):
            primitives=[];coords=[]
            for m,material in enumerate(materials):
                batch=self.batches.get((part,material))
                if not batch:continue
                rows=list(zip(*batch))
                positions,normals=rows[0],rows[1]
                ids=self.faces[part,material]
                coords.extend(positions)
                pos=attribute(positions,"3f",5126,"VEC3",True)
                nrm=attribute(normals,"3f",5126,"VEC3")
                wide=len(positions)>65535
                idx=attribute([(i,) for i in ids],"I" if wide else "H",5125 if wide else 5123,"SCALAR")
                attributes=dict(POSITION=pos,NORMAL=nrm)
                if len(rows)>2: attributes["TEXCOORD_0"]=attribute(rows[2],"2f",5126,"VEC2")
                primitives.append(dict(material=m,attributes=attributes,indices=idx))
            if not coords:continue
            halves[part]=[(hi-lo)*.5 for lo,hi in bounds(coords)]
            nodes.append(dict(name=name,mesh=len(meshes),extras=dict(warpPart=part)))
            meshes.append(dict(primitives=primitives))
        doc=dict(asset=dict(version="2.0",generator="Warp coachwork"),scene=0,
                 scenes=[dict(nodes=list(range(len(nodes))))],nodes=nodes,
                 meshes=meshes,bufferViews=views,accessors=accessors)
        return doc,bytes(data),halves

"""Fit a Sideways rally body (one textured mesh, wheels apart) to Port Meridian's
rolling chassis: cut it into the detachable bonnet, doors and boot along
measured shut lines, rebuild its glazing as flat WTA panes and keep its
texture atlases for trim, lamps and the cabin. Used by bake_fleet.py.
"""
import io
import json
from pathlib import Path
import struct

from PIL import Image

from vehicle_body import Coachwork, FRAME, BONNET, LF, RF, BOOT, bounds, norm

GAME = Path(__file__).resolve().parents[1]
SIDEWAYS = GAME.parent / "sideways/assets/cars"
TEXTURE = 512


def read(path):
    raw = path.read_bytes()
    size = struct.unpack_from("<I", raw, 12)[0]
    doc = json.loads(raw[20:20+size])
    blob = memoryview(raw)[28+size:]

    def rows(i, fmt):
        a = doc["accessors"][i]
        v = doc["bufferViews"][a["bufferView"]]
        unpack = struct.Struct("<"+fmt)
        offset = a.get("byteOffset", 0)+v.get("byteOffset", 0)
        stride = v.get("byteStride", unpack.size)
        return [unpack.unpack_from(blob, offset+j*stride) for j in range(a["count"])]

    def image(i):
        v = doc["bufferViews"][doc["images"][i]["bufferView"]]
        start = v.get("byteOffset", 0)
        return Image.open(io.BytesIO(bytes(blob[start:start+v["byteLength"]])))

    body = doc["meshes"][doc["nodes"][0]["mesh"]]
    prims = []
    for p in body["primitives"]:
        a = p["attributes"]
        idx = [i for i, in rows(p["indices"], {5123: "H", 5125: "I"}[doc["accessors"][p["indices"]]["componentType"]])]
        prims.append((doc["materials"][p["material"]], rows(a["POSITION"], "3f"), rows(a["NORMAL"], "3f"),
                      rows(a["TEXCOORD_0"], "2f"), idx))
    return doc, prims, image


def clip(poly, axis, value):
    """Split a convex polygon of (position, normal, uv) corners at p[axis]=value."""
    side = [c[0][axis]-value for c in poly]
    if all(d >= -1e-7 for d in side) or all(d <= 1e-7 for d in side):
        return [poly]
    lo, hi = [], []
    for i, (c, d) in enumerate(zip(poly, side)):
        j = (i+1) % len(poly)
        if d <= 0: lo.append(c)
        if d >= 0: hi.append(c)
        e = side[j]
        if (d < 0 < e) or (e < 0 < d):
            t = d/(d-e)
            n = poly[j]
            p = [a+(b-a)*t for a, b in zip(c[0], n[0])]
            p[axis] = value
            q = (tuple(round(x, 6) for x in p), norm(tuple(a+(b-a)*t for a, b in zip(c[1], n[1]))),
                 tuple(round(a+(b-a)*t, 6) for a, b in zip(c[2], n[2])))
            lo.append(q)
            hi.append(q)
    return [h for h in (lo, hi) if len(h) >= 3]


def islands(tris):
    """Groups of triangles sharing a corner position (one per glass pane)."""
    parent = list(range(len(tris)))
    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i
    owner = {}
    for t, tri in enumerate(tris):
        for c in tri:
            key = tuple(round(x, 4) for x in c[0])
            if key in owner:
                parent[root(t)] = root(owner[key])
            else:
                owner[key] = t
    groups = {}
    for t in range(len(tris)):
        groups.setdefault(root(t), []).append(tris[t])
    return list(groups.values())


def hull(points, axis):
    """Convex outline of a pane's corners in its broad projection (axis 0: side, 2: front/back)."""
    coords = sorted(set((round(p[axis], 4), round(p[1], 4), p) for p in points))
    def route(seq):
        stack = []
        for p in seq:
            while len(stack) > 1:
                a, b = stack[-2:]
                if (b[0]-a[0])*(p[1]-a[1])-(b[1]-a[1])*(p[0]-a[0]) > .0001: break
                stack.pop()
            stack.append(p)
        return stack[:-1]
    ring = route(coords)+route(list(reversed(coords)))
    return [p for _, __, p in ring]


def cook(spec):
    """spec: source glb, measured shut lines and seat. Returns what bake_fleet.cook returns,
    plus the material table (names in pack order) and the atlases to write."""
    doc, prims, image = read(SIDEWAYS/spec["source"])
    front_door, pillar, rear_door = spec["doors"]
    belt, bonnet_end, bonnet_y, boot_start, boot_y = spec["belt"], spec["bonnet"][0], spec["bonnet"][1], spec["boot"][0], spec["boot"][1]
    rear_doors = rear_door > pillar
    lift = spec.get("lift", 0.0)
    sill = spec.get("sill", -9.0)
    names = ["paint", "glass", "rubber", "chrome", "seat", "headlight", "tail", "amber", "plate"]
    textured = {}
    body = Coachwork()
    windows = []
    envelope = []
    panes = []
    for material, pts, nrm, uvs, idx in prims:
        name = material["name"].split(".")[0]
        pbr = material.get("pbrMetallicRoughness", {})
        if "Bodymat" in name:
            mat = "paint"
        else:
            mat = name
            if mat not in textured:
                textured[mat] = material
                names.append(mat)
        for k in range(0, len(idx), 3):
            tri = [((pts[i][0], pts[i][1]+lift, pts[i][2]), tuple(nrm[i]), tuple(uvs[i])) for i in idx[k:k+3]]
            if "Transperent" in name and min(c[0][1] for c in tri) > spec["glass_from"]:
                panes.append(tri)
                continue
            if mat == "paint" or "Lights" in name or "BOTTOM" in name:
                envelope.extend(c[0] for c in tri)
            # Straight shut lines: cut at every panel boundary near the doors and lids.
            polys = [tri]
            cuts = ((2, bonnet_end), (2, boot_start), (1, bonnet_y), (1, boot_y), (2, front_door), (2, pillar),
                    (2, rear_door), (1, belt), (1, sill), (0, -.66), (0, .66))
            for axis, value in cuts:
                polys = [h for p in polys for h in clip(p, axis, value)]
            for poly in polys:
                for i in range(1, len(poly)-1):
                    corners = (poly[0], poly[i], poly[i+1])
                    x, y, z = (sum(c[0][a] for c in corners)/3 for a in range(3))
                    part = FRAME
                    cabin = "Interiors" in name
                    if cabin and abs(x) < .66: pass  # seats and trim stay with the shell
                    elif z < bonnet_end and abs(x) < .66 and y > bonnet_y: part = BONNET
                    elif z > boot_start and abs(x) < .66 and y > boot_y: part = BOOT
                    elif front_door < z < (rear_door if rear_doors else pillar) and abs(x) > .66 and sill < y < belt:
                        part = (LF if x < 0 else RF)+(2 if rear_doors and z > pillar else 0)
                    body.triangle(part, mat, [c[0] for c in corners], [c[1] for c in corners],
                                  None if mat == "paint" else [c[2] for c in corners])
    # Glazing: each pane becomes one flat WTA window with a rubber gasket.
    from bake_fleet import pane_mesh
    for group in islands(panes):
        points = [c[0] for tri in group for c in tri]
        box = bounds(points)
        mid = [(lo+hi)*.5 for lo, hi in box]
        side = box[0][1]-box[0][0] < box[2][1]-box[2][0]
        axis = 2 if side else 0
        rim = hull(points, axis)
        if len(rim) < 3: continue
        owner = FRAME
        if side and front_door < mid[2] < (rear_door if rear_doors else pillar) and box[1][0] > belt-.08:
            owner = (LF if mid[0] < 0 else RF)+(2 if rear_doors and mid[2] > pillar else 0)
        elif not side and mid[2] > boot_start:
            owner = BOOT
        outward = (mid[0], .20, 0) if side else (0, .4, mid[2])
        windows.append(pane_mesh(body, owner, "glass", rim, outward, gasket=True))
        envelope.extend(points)
    ext = bounds(envelope)
    front, back = ext[2]
    sections = []
    for i in range(18):
        z = front+(back-front)*i/17
        near = [p for p in envelope if abs(p[2]-z) < (back-front)/30]
        if not near: continue
        high = max(p[1] for p in near)
        w = max(abs(p[0]) for p in near)
        roof = max(abs(p[0]) for p in near if p[1] >= high-.09)
        sections.append((z, 2*w, 2*max(w*.64, roof), high))
    gl, packed, halves = body.pack(names)
    atlases = {}
    tables = []
    for mat in names[9:]:
        m = textured[mat]
        pbr = m.get("pbrMetallicRoughness", {})
        entry = dict(name=mat, pbr={k: pbr[k] for k in ("baseColorFactor", "metallicFactor", "roughnessFactor") if k in pbr},
                     blend=m.get("alphaMode") == "BLEND", maps={})
        for slot, info in (("base", pbr.get("baseColorTexture")), ("mr", pbr.get("metallicRoughnessTexture")),
                           ("normal", m.get("normalTexture"))):
            if not info: continue
            src = doc["textures"][info["index"]]["extensions"]["EXT_texture_webp"]["source"]
            file = f"{spec['id']}-{doc['images'][src]['name'].split('_', 1)[-1].lower().replace('_', '-')}.webp"
            if file not in atlases:
                img = image(src).convert("RGBA" if slot == "base" else "RGB").resize((TEXTURE, TEXTURE), Image.LANCZOS)
                out = io.BytesIO()
                img.save(out, "WEBP", quality=92, method=6)
                atlases[file] = out.getvalue()
            entry["maps"][slot] = file
        tables.append(entry)
    info = (ext[1], front_door, pillar, rear_door if rear_doors else pillar, belt, spec["seat"], sections, windows)
    return gl, packed, halves, info, tables, atlases

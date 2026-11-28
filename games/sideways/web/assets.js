// The same embedded glTF buffers, UVs, paint groups and wheels as the native grid.
import { transform } from "./math.js";

export async function checkedFetch(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error("Could not load " + url + " (" + response.status + ")");
  return response;
}
export async function textureFromBlob(gl, blob, flip = false) {
  const image = await createImageBitmap(blob, {
    imageOrientation: flip ? "flipY" : "from-image",
    premultiplyAlpha: "none",
    colorSpaceConversion: "none",
  });
  const tex = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, image);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.generateMipmap(gl.TEXTURE_2D);
  image.close();
  return tex;
}
export function program(gl, vert, frag) {
  const result = gl.createProgram();
  for (const [type, source] of [
    [gl.VERTEX_SHADER, vert],
    [gl.FRAGMENT_SHADER, frag],
  ]) {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader));
    gl.attachShader(result, shader);
    gl.deleteShader(shader);
  }
  gl.linkProgram(result);
  if (!gl.getProgramParameter(result, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(result));
  return result;
}
export function vertexData(gl, location, size, data, divisor = 0) {
  const buf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buf);
  gl.bufferData(
    gl.ARRAY_BUFFER,
    data instanceof Float32Array ? data : new Float32Array(data),
    gl.STATIC_DRAW,
  );
  gl.enableVertexAttribArray(location);
  gl.vertexAttribPointer(location, size, gl.FLOAT, false, 0, 0);
  gl.vertexAttribDivisor(location, divisor);
  return buf;
}
export async function loadCar(gl, model) {
  const data = await (await checkedFetch("./assets/cars/" + model + ".glb")).arrayBuffer();
  const dv = new DataView(data),
    len = dv.getUint32(12, true);
  const doc = JSON.parse(new TextDecoder().decode(new Uint8Array(data, 20, len)));
  const binaryOffset = 20 + len + 8;
  const indexBuffers = new Set(
    doc.meshes.flatMap((mesh) => mesh.primitives.map((p) => doc.accessors[p.indices].bufferView)),
  );
  gl.bindVertexArray(null);
  const buffers = doc.bufferViews.map((view, index) => {
    const target = indexBuffers.has(index) ? gl.ELEMENT_ARRAY_BUFFER : gl.ARRAY_BUFFER;
    const buf = gl.createBuffer();
    gl.bindBuffer(target, buf);
    gl.bufferData(
      target,
      new Uint8Array(data, binaryOffset + (view.byteOffset || 0), view.byteLength),
      gl.STATIC_DRAW,
    );
    return buf;
  });
  const textures = await Promise.all(
    (doc.images || []).map((im) => {
      const v = doc.bufferViews[im.bufferView];
      return textureFromBlob(
        gl,
        new Blob([new Uint8Array(data, binaryOffset + (v.byteOffset || 0), v.byteLength)], {
          type: im.mimeType,
        }),
      );
    }),
  );
  const parts = [];
  for (const node of doc.nodes) {
    if (node.mesh === undefined) continue;
    const wheel = node.name.match(/^(wheel|caliper)_(FL|FR|RL|RR)/i);
    for (const prim of doc.meshes[node.mesh].primitives) {
      const mat = doc.materials[prim.material],
        pbr = mat.pbrMetallicRoughness || {};
      const vao = gl.createVertexArray();
      gl.bindVertexArray(vao);
      for (const [key, loc, size] of [
        ["POSITION", 0, 3],
        ["NORMAL", 1, 3],
        ["TEXCOORD_0", 2, 2],
      ]) {
        if (prim.attributes[key] === undefined) continue;
        const a = doc.accessors[prim.attributes[key]],
          v = doc.bufferViews[a.bufferView];
        gl.bindBuffer(gl.ARRAY_BUFFER, buffers[a.bufferView]);
        gl.enableVertexAttribArray(loc);
        gl.vertexAttribPointer(
          loc,
          size,
          a.componentType,
          !!a.normalized,
          v.byteStride || 0,
          a.byteOffset || 0,
        );
      }
      const ix = doc.accessors[prim.indices];
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, buffers[ix.bufferView]);
      const t = pbr.baseColorTexture && doc.textures[pbr.baseColorTexture.index];
      const image = t && (t.extensions?.EXT_texture_webp?.source ?? t.source);
      parts.push({
        vao,
        indexType: ix.componentType,
        count: ix.count,
        offset: ix.byteOffset || 0,
        color: pbr.baseColorFactor || [1, 1, 1, 1],
        paint: /bodymat|body_paint/i.test(mat.name),
        texture: textures[image],
        alpha: mat.alphaMode === "BLEND",
        local: node.matrix || transform(node.translation || [0, 0, 0], node.rotation, node.scale),
        wheel: wheel ? ["FL", "FR", "RL", "RR"].indexOf(wheel[2].toUpperCase()) : -1,
        roll: wheel?.[1].toLowerCase() === "wheel",
      });
    }
  }
  gl.bindVertexArray(null);
  return parts.sort((a, b) => Number(a.alpha) - Number(b.alpha));
}

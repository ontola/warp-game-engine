// Hexstead's cards: the five goods and the four buildings, each with a
// painting of the island itself, a ribbon and an emblem. Writes the phone's
// pictures (phone/art) and the big faces for the 3D cards
// (cards_glb.py turns those into assets/cards/*.glb).
//
//   warp script games/hexstead games/hexstead/scripts/card-fields.json --seed 5 --out SHOTS
//   warp script games/hexstead games/hexstead/scripts/card-pieces.json --seed 3 --out SHOTS
//   node games/hexstead/tools/make_cards.js SHOTS FACES
//   python3 games/hexstead/tools/cards_glb.py FACES
const fs = require("fs");
const path = require("path");
const { chromium } = require("playwright");

const [shots, faces] = process.argv.slice(2).map((p) => path.resolve(p));
const game = path.join(__dirname, "..");
const data = (file, type) => `data:${type};base64,${fs.readFileSync(file).toString("base64")}`;
const font = (name) => data(path.join(game, "phone/fonts", name), "font/woff2");

const EMBLEMS = {
  timber: `<g stroke="#3b2414" stroke-width="3.5" stroke-linejoin="round">
    <g id="l"><path d="M20 58h50a13 13 0 0 1 0 26H20z" fill="#8a5a34"/><path d="M30 66h30M36 75h28" stroke="#5e3a20" stroke-width="3" stroke-linecap="round"/><ellipse cx="20" cy="71" rx="9" ry="13" fill="#e9c58d"/><ellipse cx="20" cy="71" rx="4" ry="6.5" fill="none" stroke="#a9743f" stroke-width="2.5"/></g>
    <use href="#l" x="8" y="-1" transform="translate(4 -25)"/><path d="M70 30c2-13 12-17 21-16-1 11-9 17-21 16z" fill="#5f9a3c"/></g>`,
  clay: `<g stroke="#4c1d10" stroke-width="3.5" stroke-linejoin="round">
    <path d="M8 62h40v24H8z" fill="#c25a34"/><path d="M52 62h40v24H52z" fill="#b24c2a"/><path d="M29 34h42v24H29z" fill="#d06a40"/>
    <path d="M29 34l9-10h42l-9 10z" fill="#ea9468"/><path d="M71 34l9-10v23l-9 11z" fill="#963c20"/>
    <path d="M14 69h14M58 69h12M36 42h16" stroke="#f0a47c" stroke-linecap="round" stroke-width="3"/></g>`,
  wool: `<g stroke="#3d342c" stroke-width="3.5" stroke-linejoin="round" stroke-linecap="round">
    <path d="M36 72v14M44 74v12M62 74v12M70 72v14" stroke-width="6"/>
    <path d="M26 66c-10-2-13-14-5-20-3-11 9-18 17-13 5-9 19-9 24-1 9-5 20 2 18 12 9 5 7 18-3 21-4 8-15 10-22 5-9 6-23 5-29-4z" fill="#fbf6ea"/>
    <path d="M38 48c3-4 9-4 11 0M55 57c3-4 9-4 11 0M58 42c3-3 7-3 9 0" fill="none" stroke="#c9bda8" stroke-width="3"/>
    <path d="M14 44c-7 2-9 10-6 17 3 6 12 7 16 1 4-7 3-14-1-18z" fill="#4a4038"/><path d="M22 43c5-3 9-1 10 3-4 3-8 3-10-3z" fill="#4a4038"/><circle cx="13" cy="54" r="2" fill="#fff" stroke="none"/></g>`,
  grain: `<g stroke="#6b4510" stroke-width="3" stroke-linejoin="round">
    <path d="M50 92V40M50 92C44 74 34 62 28 46M50 92c6-18 16-30 22-46" fill="none" stroke="#a87718" stroke-width="5" stroke-linecap="round"/>
    ${[[50, 10, 0], [24, 22, -20], [76, 22, 20]].map(([x, y, a]) => `<g transform="translate(${x} ${y}) rotate(${a})" fill="#f0bd3e"><path d="M0 -6c7 6 7 14 0 20c-7-6-7-14 0-20z"/>${[8, 20].map((d) => `<path d="M-1 ${d + 12}c-11-1-14-9-12-17c9 1 13 8 12 17zM1 ${d + 12}c11-1 14-9 12-17c-9 1-13 8-12 17z"/>`).join("")}</g>`).join("")}
    <path d="M37 70h26v8H37z" fill="#c8502e" stroke="#6b1d10"/></g>`,
  ore: `<g stroke="#2c2a38" stroke-width="3.5" stroke-linejoin="round">
    <path d="M10 80l8-30 20-20 26-6 20 22 8 34z" fill="#8a8799"/><path d="M38 30l26-6 20 22-22 8z" fill="#c3c1d0"/><path d="M18 50l20-20 24 24-20 26H10z" fill="#a19eb0"/><path d="M62 54l22-8 8 34H42z" fill="#6f6c80"/>
    <path d="M27 58l8-5 5 8-8 5zM66 66l9-3 3 8-9 2zM52 34l9-2 3 6-9 3z" fill="#f2b84a" stroke="#8a5a14" stroke-width="2.5"/></g>`,
};

const CARDS = {
  timber: { name: "Timber", dark: "#23431f", mid: "#3f7031", at: "50% 60%", zoom: 1.1 },
  clay: { name: "Clay", dark: "#6b2a15", mid: "#b2532d", at: "38% 45%", zoom: 1.15 },
  wool: { name: "Wool", dark: "#4d6a22", mid: "#82a53c", at: "30% 55%", zoom: 1.25 },
  grain: { name: "Grain", dark: "#7a5212", mid: "#cf9728", at: "40% 45%", zoom: 1.1 },
  ore: { name: "Ore", dark: "#37354a", mid: "#6f6d88", at: "42% 45%", zoom: 1.1 },
};
const PIECES = { hamlet: "50% 50%", town: "50% 45%", road: "50% 50%", festival: "50% 45%" };

const shot = (name) => data(path.join(shots, `${name}.png`), "image/png");
// The painting: softened into brush strokes, warmer and richer than the
// render, with a dark vignette.
const paint = `<filter id="paint" x="0" y="0" width="1" height="1"><feTurbulence type="fractalNoise" baseFrequency="0.035 0.05" numOctaves="3" seed="4" result="n"/>
  <feMorphology in="SourceGraphic" operator="dilate" radius="1" result="d"/><feDisplacementMap in="d" in2="n" scale="6" xChannelSelector="R" yChannelSelector="G"/>
  <feColorMatrix type="saturate" values="1.3"/></filter>
  <filter id="grain" x="0" y="0" width="1" height="1"><feTurbulence type="fractalNoise" baseFrequency="0.9 0.6" numOctaves="2" seed="9"/><feColorMatrix values="0 0 0 0 0.35  0 0 0 0 0.24  0 0 0 0 0.12  0 0 0 0.5 -0.17"/></filter>
  <filter id="blot" x="0" y="0" width="1" height="1"><feTurbulence type="fractalNoise" baseFrequency="0.008" numOctaves="3" seed="21"/><feColorMatrix values="0 0 0 0 0.62  0 0 0 0 0.43  0 0 0 0 0.2  0 0 0 0.9 -0.35"/></filter>`;

const css = `
@font-face { font-family: SC; src: url(${font("AlegreyaSC-Bold.woff2")}); }
* { box-sizing: border-box; margin: 0; } body { background: transparent; }
svg.defs { position: absolute; width: 0; height: 0; }
.card { position: relative; width: 512px; height: 716px; overflow: hidden; background: linear-gradient(160deg, var(--mid), var(--dark) 75%); }
.card.round { border-radius: 42px; }
.gold { position: absolute; inset: 11px; border: 3px solid #e7c873; border-radius: 32px; opacity: .85; }
.paper { position: absolute; inset: 22px; border-radius: 24px; background: radial-gradient(120% 90% at 50% 40%, #fbf1d6, #efdcae 80%, #dcc186); overflow: hidden; box-shadow: inset 0 0 0 2px #0003; }
.tex { position: absolute; inset: 0; width: 100%; height: 100%; }
.pic { position: absolute; left: 44px; right: 44px; top: 104px; height: 440px; border-radius: 26px; overflow: hidden; border: 5px solid var(--dark); box-shadow: 0 0 0 3px #e7c873, 0 5px 14px #0006; }
.pic div { position: absolute; inset: -6px; background-repeat: no-repeat; filter: url(#paint); }
.pic::after { content: ""; position: absolute; inset: 0; box-shadow: inset 0 0 70px #2b170066; }
.title { position: absolute; left: 0; right: 0; top: 22px; height: 84px; text-align: center; font: 700 82px/76px SC; letter-spacing: -1px; color: var(--dark); }
.seal { position: absolute; left: 50%; bottom: 40px; width: 212px; height: 212px; margin-left: -106px; border-radius: 50%; background: radial-gradient(circle at 40% 32%, #fffaf0, #f3e2b8 70%, #dcc186); border: 9px solid var(--dark); box-shadow: 0 0 0 4px #e7c873, 0 8px 18px #0007; padding: 20px; }
.seal svg { width: 100%; height: 100%; display: block; }
.back { background: linear-gradient(160deg, #3c6350, #1f3a2c 80%); }
.lattice { position: absolute; inset: 24px; border-radius: 22px; border: 3px solid #e7c873; }
`;

const card = (key, round) => {
  const c = CARDS[key];
  return `<div class="card ${round ? "round" : ""}" style="--dark:${c.dark};--mid:${c.mid}"><div class="gold"></div>
  <div class="paper"><svg class="tex"><rect width="100%" height="100%" filter="url(#blot)"/><rect width="100%" height="100%" filter="url(#grain)"/></svg></div>
  <div class="title">${c.name}</div><div class="pic"><div style="background-image:url(${shot(key)});background-size:auto ${c.zoom * 100}%;background-position:${c.at}"></div></div>
  <div class="seal"><svg viewBox="0 0 100 100">${EMBLEMS[key]}</svg></div></div>`;
};
const hexes = () => {
  let out = "";
  const r = 34, w = r * Math.sqrt(3);
  for (let j = -1; j < 16; j++) for (let i = -1; i < 10; i++) {
    const x = (i + (j % 2 ? 0.5 : 0)) * w, y = j * r * 1.5;
    const pts = [...Array(6)].map((_, k) => { const a = ((60 * k - 30) * Math.PI) / 180; return `${x + Math.cos(a) * r},${y + Math.sin(a) * r}`; });
    out += `<polygon points="${pts.join(" ")}" fill="${(i * 7 + j * 3) % 5 === 0 ? "#4d7a5f" : "none"}" fill-opacity=".45" stroke="#7fa387" stroke-opacity=".5" stroke-width="2.5"/>`;
  }
  return out;
};
const back = `<div class="card back"><div class="gold"></div><svg class="lattice" viewBox="0 0 464 668" preserveAspectRatio="xMidYMid slice" width="464" height="668">${hexes()}
  <polygon points="232,204 345,269 345,399 232,464 119,399 119,269" fill="#26483a" stroke="#e7c873" stroke-width="7"/>
  <text x="232" y="378" text-anchor="middle" font-family="SC" font-size="128" fill="#e7c873">H</text></svg></div>`;
// The festival's picture gets an evening sky with fireworks.
const burst = (x, y, r, color) => [...Array(18)].map((_, k) => {
  const a = (k / 18) * Math.PI * 2, c = Math.cos(a), s = Math.sin(a), q = r * (k % 2 ? 0.72 : 1);
  return `<path d="M${x + c * q * 0.25} ${y + s * q * 0.25}L${x + c * q} ${y + s * q}" stroke="${color}" stroke-width="5" stroke-linecap="round"/><circle cx="${x + c * q}" cy="${y + s * q}" r="4.5" fill="#fff6d0"/>`;
}).join("");
const fireworks = `<svg viewBox="0 0 300 300" style="position:absolute;inset:0;background:linear-gradient(#1b2150 10%,#5a3a6a 50%,#8a5a40 100%);mix-blend-mode:multiply;opacity:.88"></svg>
  <svg viewBox="0 0 300 300" style="position:absolute;inset:0">${burst(95, 88, 72, "#ffb53c")}${burst(214, 66, 54, "#ff6a5a")}${burst(196, 160, 36, "#7fd0ff")}</svg>`;
const piece = (key) => `<div class="tile" style="position:relative;width:300px;height:300px;overflow:hidden;border-radius:26px"><div style="position:absolute;inset:-6px;background:url(${shot(key)}) ${PIECES[key]}/118% no-repeat;filter:url(#paint)"></div>${key === "festival" ? fireworks : ""}</div>`;

(async () => {
  fs.mkdirSync(faces, { recursive: true });
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 512, height: 716 } });
  const art = path.join(game, "phone/art");
  async function draw(html, file, size, opts) {
    await page.setContent(`<style>${css}</style><svg class="defs">${paint}</svg>${html}`);
    await page.evaluate(() => document.fonts.ready);
    await page.locator(size).screenshot({ path: file, omitBackground: true, ...opts });
  }
  for (const key of Object.keys(CARDS)) {
    await draw(card(key, false), path.join(faces, `${key}.png`), ".card");
    await draw(card(key, true), path.join(faces, `phone-${key}.png`), ".card");
    fs.writeFileSync(path.join(art, `${key}.svg`), `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">${EMBLEMS[key].replace(/\n\s+/g, "")}</svg>\n`);
  }
  await draw(back, path.join(faces, "back.png"), ".card");
  for (const key of Object.keys(PIECES)) await draw(piece(key), path.join(faces, `phone-${key}.png`), ".tile");
  await browser.close();
})();

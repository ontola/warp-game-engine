// The room's painted timber, woven rug and rainy street. Lighting behind
// the panes is in nits. Only the glass carries moving droplets.
struct SurfaceIn {
    kind: u32, instance: u32, p: vec3<f32>, local: vec3<f32>, n: vec3<f32>,
    dir: vec3<f32>, bary: vec3<f32>, uv0: vec2<f32>, uv1: vec2<f32>, uv2: vec2<f32>,
    dx: vec3<f32>, dy: vec3<f32>, tint: vec3<f32>, rough: f32, metal: f32,
    scale: f32, time: f32,
};
struct SurfaceOut {
    albedo: vec3<f32>, normal: vec3<f32>, rough: f32, metal: f32, emission: vec3<f32>,
};

fn cafe_glass(uv: vec2f, sight: vec2f, seconds: f32, fw: f32) -> vec3f {
    // Slow rivulets on the near glass refract a separate layer of street lights.
    let x = uv.x * 17.;
    let speed = .12 + .45 * warp_h11(floor(x));
    let y = uv.y * 3.8 + seconds * speed + 7. * warp_h11(11.+floor(x));
    let cell = vec2f(floor(x),floor(y));
    let bead = vec2f(fract(x),fract(y)) - .25 - warp_h22(cell)*.5;
    let dist = length(bead * vec2f(1.,3.2));
    let drop = (1.-smoothstep(.028,.115+fw*9.,dist))*warp_fade(.018,fw);
    let trail = (1.-smoothstep(.01,.055+fw*5.,abs(bead.x))) * (1.-smoothstep(.0,.33,abs(bead.y-.1)));
    let p = uv + .5 * sight + drop * bead * 1.65;
    let sky = vec3f(.28,.64,1.35) * (.5 + .55 * sin(p.x*.8+2.));
    let id = floor(p.x*.93);
    let top = 2.13 + warp_h11(id+3.)*.86 - abs(fract(p.x*.93)-.5)*.8;
    var c = sky * mix(.26,1.,smoothstep(top-.04,top+.04,p.y));
    let windows = p * vec2f(4.65,3.8);
    let d = abs(fract(windows)-.5);
    let lit = step(.58,warp_h21(floor(windows))) * step(p.y,top-.12);
    c += vec3f(2.4,1.22,.42)*(1.-smoothstep(.095,.305,max(d.x,d.y*.72))) * lit;
    // Out-of-focus street lamps and a pair of occasional passing tail lights.
    let b = p * vec2f(1.7,1.) + vec2f(0.,-.25);
    let l = length((fract(b)-.5-(warp_h22(floor(b))-.5)*.65)*vec2f(.59,1.));
    let hue = mix(vec3f(1.,.46,.14),vec3f(.24,.56,1.),step(.6,warp_h21(floor(b))));
    c += hue * (1.-smoothstep(.035,.058+fw,l)+.35*exp(-l*11.)) * 11. * step(p.y,2.1);
    let car = vec2f(fract((p.x+seconds*1.35)/15.)*15.-7.5,p.y-1.34);
    let r = length(vec2f(abs(car.x)-.24,car.y));
    c += vec3f(26.,1.4,.45) * (1.-smoothstep(.033,.055,r)+.5*exp(-18.*r));
    let frost = warp_noise(uv*vec2f(32.,3.));
    return c*(.85+.22*frost) + vec3f(.8,1.3,1.8)*(drop*.8+trail*.22);
}

fn game_surface(s: SurfaceIn) -> SurfaceOut {
    let fw = max(length(s.dx), length(s.dy));
    let side = abs(s.n.x) > .6;
    let uv = vec2f(select(s.p.x,s.p.z,side),s.p.y);
    var c = s.tint;
    if s.kind == 1u {
        let sight = vec2f(select(s.dir.x,s.dir.z,side),s.dir.y);
        return SurfaceOut(vec3f(.009,.014,.025),s.n,.19,.3,cafe_glass(uv,sight,s.time,fw));
    }
    if s.kind == 2u {
        let plane = select(uv,s.p.xz,abs(s.n.y)>.6);
        let grain = warp_noise(plane*vec2f(3.,96.)+warp_noise(plane*4.)*2.);
        let burnish = warp_noise(plane*vec2f(2.,11.));
        c *= .58+.64*burnish+.36*grain;
        return SurfaceOut(c,s.n,.28+.13*grain,.04,vec3f(0.));
    }
    if s.kind == 3u {
        let border = min(2.59-abs(s.p.x),1.99-abs(s.p.z));
        let p = s.p.xz*12.;
        let t = abs(sin(p.x)+cos(p.y));
        let band = step(.06,border)*step(border,.24);
        c *= .53 + .24*warp_noise(p*8.)+.23*t;
        c += vec3f(.28,.127,.032) * (band*smoothstep(1.,1.85,t)+.53*(1.-smoothstep(.003,.012+fw,abs(border-.27))));
    }
    if s.kind == 4u {
        let tile = uv*vec2f(4.,4.7);
        let floret = abs(cos(tile.x*6.28)+cos(tile.y*6.28));
        c *= .72 + .35*smoothstep(1.1,1.8,floret) + .17*warp_noise(tile*9.);
    }
    if s.kind == 5u {
        let h = max(0.,uv.y-.16);
        let curl = warp_noise(uv*vec2f(5.,3.) - vec2f(0.,s.time*1.7));
        let tip = vec2f(uv.x + (curl-.5)*h*.72, h-s.time*.42);
        let heat = warp_noise(tip*vec2f(13.,5.))*.53 + curl*.31
            + .26 + .1*warp_noise(tip*31.) - h*1.33 - abs(uv.x)*.89;
        let coal = smoothstep(-.26,.24,heat);
        let flame = smoothstep(.08,.14,heat);
        let core = smoothstep(.18,.48,heat);
        let glow = vec3f(2.5,.22,.025)*coal + vec3f(12.,2.2,.09)*flame + vec3f(30.,14.,1.4)*core;
        return SurfaceOut(c,s.n,.95,0.,glow*(1.-smoothstep(.34,.50,abs(uv.x))));
    }
    return SurfaceOut(c,s.n,s.rough,s.metal,vec3f(0.));
}

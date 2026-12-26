// People who walk round a block, run from danger and lie where they fell. The
// whole way follows from the seat record and the clock, so nothing is stored
// a frame and a game can work out the same place itself (crowd_walk.rs: keep
// the two in step). A walker's record holds in `meshes`: half the block (two
// half floats), metres along its edge at `since`, `since`, and the walking and
// running speed (two half floats, negative the other way round); in `shape`:
// how many seconds the run lasts, and 1 on its feet or 2 down since `since`.
fn walks(s:Seat)->bool { return s.shape.w>0.; }
// What somebody does who stands (kern::walk::Part), in shape.w: 1 watches,
// 2 lies where they fell, 3 guards, 4 speaks, from 5 listens, so late.
const GUARDS:f32=3.;
const SPEAKS:f32=4.;
const LISTENS:f32=5.;
// Seconds of a speech from one burst of applause to the next (ROUND).
const ROUND:f32=9.;
fn applause(time:f32)->f32 {
    let t=time-ROUND*floor(time/ROUND);
    return (.55+.45*fract(floor(time/ROUND)*.618034))*smoothstep(5.6,6.4,t)*(1.-smoothstep(7.4,8.9,t));
}
fn turned_by(s:Seat,time:f32)->f32 {
    let own=6.2831853*fract(s.pos_yaw.x);
    if s.shape.w==GUARDS {return .55*sin(.37*time+own)+.30*sin(.83*time+2.3*own);}
    if s.shape.w==SPEAKS {return .45*sin(.62*time);}
    return 0.;
}
// How high a listener jumps; three in ten do.
fn hops(s:Seat)->f32 { return select(.06,.35+.40*fract(s.params.y*41.),fract(s.params.y*17.)<.45); }
// In the first cluster of a walker's instance, which draws none.
const WALKER:u32=0x80000000u;
const CORNER:f32=1.5;
const FALL:f32=0.7;
// The point `along` metres round the block's rounded edge (x, z), and the
// angle from +X towards +Z of the way there.
fn round_block(half:vec2f,along:f32)->vec3f {
    let r=min(CORNER,min(half.x,half.y));
    let side=2.*(half-vec2f(r));
    let bend=1.57079633*r;
    let lap=2.*(side.x+side.y+2.*bend);
    var t=along-floor(along/lap)*lap;
    let back=t>=.5*lap;
    if back {t-=.5*lap;}
    var p:vec2f;
    var angle=0.;
    if t<side.x {p=vec2f(t-.5*side.x,-half.y);}
    else if t<side.x+bend {
        angle=(t-side.x)/r;
        p=vec2f(.5*side.x+r*sin(angle),-.5*side.y-r*cos(angle));
    } else if t<side.x+bend+side.y {
        angle=1.57079633;
        p=vec2f(half.x,t-side.x-bend-.5*side.y);
    } else {
        let turn=(t-side.x-bend-side.y)/r;
        angle=1.57079633+turn;
        p=vec2f(.5*side.x+r*cos(turn),.5*side.y+r*sin(turn));
    }
    if back {return vec3f(-p,angle+3.14159265);}
    return vec3f(p,angle);
}
struct Walk {
    at:vec3f,
    yaw:f32,
    // Metres walked and run since `since`, both positive.
    gone:vec2f,
    speed:f32,
    // 0 on their feet, 1 flat on the ground.
    down:f32,
    running:f32,
}
fn walk_at(s:Seat,time:f32)->Walk {
    let half=unpack2x16float(s.meshes.x);
    let speeds=unpack2x16float(s.meshes.w);
    let age=max(0.,time-bitcast<f32>(s.meshes.z));
    let fell=s.shape.w==2.;
    let run=select(min(age,s.shape.z),0.,fell);
    let gone=vec2f(select(age-run,0.,fell),run)*speeds;
    let p=round_block(half,bitcast<f32>(s.meshes.y)+gone.x+gone.y);
    let c=cos(s.pos_yaw.w); let n=sin(s.pos_yaw.w);
    var w:Walk;
    w.at=s.pos_yaw.xyz+vec3f(c*p.x+n*p.y,0.,c*p.y-n*p.x);
    let running=!fell && age<s.shape.z;
    let now=select(select(speeds.x,speeds.y,running),0.,fell);
    // Who stands still faces where they like (params.w), walkers their way.
    w.yaw=s.pos_yaw.w+1.57079633-p.z+select(s.params.w,select(0.,3.14159265,now<0.),now!=0.);
    if now==0. && !fell {w.yaw+=turned_by(s,time);}
    w.gone=abs(gone);
    w.speed=abs(now);
    let t=min(1.,age/FALL);
    w.down=select(0.,t*t,fell);
    w.running=f32(running);
    return w;
}

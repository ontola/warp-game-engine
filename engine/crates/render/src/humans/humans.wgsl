// Match fragments sample the stadium atmosphere at their own depth.
const PI: f32 = 3.14159265;
@group(2) @binding(0) var<uniform> view: View;
@group(2) @binding(2) var<uniform> light: Light;
@group(2) @binding(5) var shadow_tex: texture_depth_2d;
@group(2) @binding(6) var shadow_samp: sampler_comparison;
@group(2) @binding(7) var sky_tex: texture_2d<f32>;

struct Camera {
    vp: mat4x4<f32>, right: vec4<f32>, up: vec4<f32>,
    game: vec4<f32>, // enabled, first scene instance, sky lux, sun lux
    sun: vec4<f32>, sun_color: vec4<f32>,
    settings: vec4<f32>, // time, focal length in pixels, far mode, actor count
    shadow_vp:mat4x4<f32>,
    detail_px: f32, // projected body height above which the anatomical mesh is visible
    physical_poses: f32,
    walkers: f32, // somebody walks: they get a shadow on the ground
    warm: f32, // a thermal view: people glow, in nits of bare skin
}
// Four packed pairs of joint angles follow the light sample, shared by all
// vertices of this spectator. Angles stay continuous when LOD changes.
struct SeatLight { index:u32, rg:u32, blue_turn:u32, direction_sun:u32, joints:vec4<u32>, legs:vec4<u32> }

// A smooth reach, a brief hold, then release. Each interval gets its own
// height and timing; both ends meet at zero even when the next pulse differs.
fn alarm_pulse(clock:f32, salt:u32)->f32 {
    var bits=u32(floor(clock))^salt;
    bits=(bits^(bits>>16u))*0x7feb352du;
    bits=(bits^(bits>>15u))*0x846ca68bu;
    bits=bits^(bits>>16u);
    let phase=fract(clock);
    let attack=0.22+0.17*f32(bits & 255u)/255.;
    let strength=0.18+0.82*f32((bits>>8u) & 255u)/255.;
    return strength*smoothstep(0.,attack,phase)*(1.-smoothstep(attack+0.10,0.90,phase));
}

fn gesture_fear(mood:f32, row_offset:f32)->f32 {
    return max(mood,0.78*smoothstep(0.015,0.40,abs(row_offset)));
}

// Compute once per seat. Each person has a different response threshold,
// dominant arm and degree of reserve. Alarm suppresses celebration.
fn reaction(a:Actor, excitement:f32, fear:f32)->vec2f {
    let seed=a.identity.x;
    let reserve=fract(37.*seed);
    let alarm=smoothstep(.04+.29*seed,.61+.30*seed,fear);
    let joy=smoothstep(.12+.35*reserve,.86+.13*reserve,excitement);
    return vec2f(joy*(1.-alarm)*(.67+.33*fract(17.*seed)),alarm);
}
// Two four-bit weights share the existing 48-byte seat record across LODs.
fn reacting_seat(index:u32,mood:vec2f)->u32 {
    let levels=vec2u(round(mood*15.));
    return index|(levels.x<<24u)|(levels.y<<28u);
}
fn spectator_joints(a:Actor, time:f32, excitement:f32, fear:f32, mood:vec2f)->vec4<u32> {
    let seed=a.size_phase.z;
    let beat=time*(2.0+1.4*a.size_phase.w)+6.2832*seed;
    let breath=sin(beat*0.54);
    let shift=sin(beat*0.23+5.0*seed);
    // Bouts of cheering separated by quiet watching; either hand can lead.
    let bout=smoothstep(-0.18,0.65,sin(beat*0.29+4.0*seed));
    let enthusiasm=.45+.55*fract(19.*a.identity.x);
    let cheer=max(bout*excitement,.78*mood.x)*enthusiasm*(1.0-fear);
    let lead=step(0.5,seed);
    let sides=mix(vec2<f32>(1.,0.30),vec2<f32>(0.30,1.),lead);
    let wave=sin(vec2<f32>(beat,beat+1.2+seed));
    var shoulders=vec2<f32>(-0.10)-sides*cheer*(1.80+0.43*wave)
        +0.065*wave-vec2<f32>(0.57*fear);
    let lowered=1.-smoothstep(vec2f(0.18),vec2f(0.78),-shoulders);
    let idle_bend=mix(0.25+0.13*(wave+1.),0.16+0.035*(wave+1.),lowered);
    var elbows=-idle_bend-cheer*sides*(0.56-0.30*wave)-0.72*fear;
    var spine=vec2<f32>(0.042*shift+0.02*cheer*breath,0.10*shift+0.13*cheer*(2.*lead-1.));
    let glance=sin(beat*0.31+seed*12.0);
    var neck=vec2<f32>(0.30*glance+0.08*sin(beat*0.64),0.035*breath+0.10*cheer*sin(beat-0.45)+0.16*fear);
    let alarm=mood.y;
    let lean=fract(23.*a.identity.x)-.5;
    spine.x+=lean*(.052+.053*mood.x);
    spine.y+=.045*mood.x*wave.x;
    neck.x*=1.-.7*mood.x;
    neck.y-=.090*mood.x;
    spine.x+=.035*alarm*sign(lean);
    neck.x+=alarm*.21*sign(lean);
    if alarm>0. {
        let salt=u32(seed*16777216.);
        let clock=time*(1.55+0.75*a.size_phase.w)+seed*19.;
        let reach=vec2<f32>(alarm_pulse(clock,salt),
            alarm_pulse(clock*(0.89+0.19*a.identity.z)+0.37,salt^0x9e3779b9u));
        // Some brace close to the chest, others throw one or both arms up.
        let guard=fract(41.*a.identity.x);
        let other_arm=0.08+0.76*smoothstep(0.28,0.91,fract(31.*seed));
        let lift=mix(vec2<f32>(other_arm,1.),vec2<f32>(1.,other_arm),lead);
        let extent=lift*smoothstep(.04,.84,guard);
        shoulders=mix(shoulders,-0.32-0.44*lift-extent*(.97+.54*reach),alarm);
        elbows=mix(elbows,-1.09-0.55*lift+extent*(0.64+0.65*reach),alarm);
        let twist=(reach.x-reach.y)*alarm;
        spine+=vec2<f32>(0.050,0.095)*twist;
        neck+=vec2<f32>(0.15*twist,-0.075*alarm*max(reach.x,reach.y));
    }
    return vec4<u32>(pack2x16float(shoulders),pack2x16float(elbows),pack2x16float(spine),pack2x16float(neck));
}
// Pack hip pitch, knee flexion, hip roll and pelvis drop once per visible leg.
fn pack_leg(hip:f32,knee:f32,roll:f32,drop:f32)->vec2<u32> {
    return vec2<u32>(pack2x16float(vec2<f32>(hip,knee)),pack2x16float(vec2<f32>(roll,drop)));
}
fn leg_to(x:f32,forward:f32,lift:f32,drop:f32)->vec2<u32> {
    let thigh=0.258;
    let shin=0.223;
    let down=thigh+shin-drop-lift;
    let plane=sqrt(down*down+x*x);
    let knee=acos(clamp((plane*plane+forward*forward-thigh*thigh-shin*shin)/(2.*thigh*shin),-1.,1.));
    let hip=-atan2(forward,plane)-atan2(shin*sin(knee),thigh+shin*cos(knee));
    return pack_leg(hip,knee,atan2(x,down),drop);
}
fn stepping_leg(cycle:f32, stride:f32, weight:f32, drop:f32, swing_start:f32, shift:f32, forward:f32, tuck:f32)->vec2<u32> {
    let phase=fract(cycle);
    let swing=smoothstep(swing_start,swing_start+0.42,phase);
    // During stance, adding the moving root back to x gives a fixed footfall.
    let x=(swing-phase)*stride*weight;
    let lift=0.074*weight*4.*swing*(1.-swing);
    return leg_to(x-shift,forward,lift+tuck,drop);
}
fn spectator_legs(a:Actor,time:f32,joints:vec4<u32>,travel:f32,speed:f32,crouch:f32,tuck:f32)->vec4<u32> {
    let arm=unpack2x16float(joints.x);
    let shift=0.42*unpack2x16float(joints.z).x;
    let stagger=(a.size_phase.z-0.5)*0.065;
    let activity=smoothstep(0.20,1.6,-min(arm.x,arm.y));
    let phase=time*(2.+a.size_phase.w)+6.2832*a.size_phase.z;
    let bend=0.12+0.24*activity*(0.5+0.5*sin(phase));
    let drop=0.004+0.481*(1.-cos(bend));
    if speed<=0.015 {
        return vec4<u32>(leg_to(-shift,stagger,tuck,drop+crouch),leg_to(-shift,-stagger,tuck,drop+crouch));
    }
    let weight=smoothstep(0.015,0.65,speed);
    let stride=0.32+0.05*a.size_phase.w;
    let cycle=travel/stride;
    // Lower the hips enough to reach the planted foot as the other one swings.
    let pelvis=mix(drop,0.051,weight)+crouch;
    let left=stepping_leg(cycle,stride,weight,pelvis,0.54,shift,stagger,tuck);
    let right=stepping_leg(cycle,stride,weight,pelvis,0.04,shift,-stagger,tuck);
    return vec4<u32>(left,right);
}
struct Actor { pos_yaw:vec4<f32>, size_phase:vec4<f32>, color:vec4<f32>, identity:vec4<f32> }
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<storage,read> actors:array<Actor>;
// PhysicalPose shares the identity binding. A seat keeps its original
// appearance and cheer phase while the eleven segment deltas move its skin.
fn physical_base(i:u32)->u32 {return u32(camera.settings.w)+12u*i;}
fn segment_delta(base:u32,part:u32)->mat4x4f {
    let m=actors[base+1u+part];
    return mat4x4f(m.pos_yaw,m.size_phase,m.color,m.identity);
}
fn blended_delta(base:u32,i:u32,j:u32,t:f32)->mat4x4f {
    if t<=0. {return segment_delta(base,i);}
    if t>=1. {return segment_delta(base,j);}
    return segment_delta(base,i)*(1.-t)+segment_delta(base,j)*t;
}
fn physical_skin(base:u32,rest:vec3f,limb:f32,forearm:f32,leg:f32,shin:f32,head:f32)->mat4x4f {
    let side=select(2u,0u,rest.x>0.);
    if limb>0. {
        let arm=blended_delta(base,3u+side,4u+side,forearm);
        if limb>=1. {return arm;}
        return arm*limb+segment_delta(base,1u)*(1.-limb);
    }
    if leg>0. {
        let lower=blended_delta(base,7u+side,8u+side,shin);
        if leg>=1. {return lower;}
        return lower*leg+segment_delta(base,0u)*(1.-leg);
    }
    if head>0. {return blended_delta(base,1u,2u,head);}
    return blended_delta(base,0u,1u,smoothstep(.48,.63,rest.y));
}
@group(0) @binding(2) var<storage,read_write> visible:array<SeatLight>;
@group(0) @binding(3) var<storage,read_write> draws:array<atomic<u32>>;

// Same 80-byte scene instance as the stadium animation compute pass.
struct Pose { x:vec4<f32>, y:vec4<f32>, z:vec4<f32>, sphere:vec4<f32>, mesh_info:vec4<u32> }
@group(0) @binding(5) var<storage,read> poses:array<Pose>;
fn actor(i:u32)->Actor {
    var a=actors[i];
    if camera.game.x>0. {
        let pose=poses[u32(camera.game.y)+2u*i];
        a.pos_yaw=vec4<f32>(pose.x.w,pose.y.w,pose.z.w,a.pos_yaw.w);
        if pose.sphere.w<=0. {a.color.w=-1.;}
        if (pose.mesh_info.x&WALKER)!=0u {a.pos_yaw.w=atan2(-pose.z.x,pose.x.x);}
    }
    return a;
}

// Walking and running: the feet pass under the hips along the way ahead.
fn striding_leg(cycle:f32,stride:f32,run:f32,drop:f32)->vec2<u32> {
    let phase=fract(cycle);
    let planted=mix(.56,.36,run);
    let swing=smoothstep(planted,.98,phase);
    let ahead=(swing-phase+.5*planted)*stride*mix(1.,.72,run);
    let lift=mix(.045,.17,run)*4.*swing*(1.-swing);
    return leg_to(0.,ahead,lift,drop);
}
// Somebody on guard has both hands on the weapon across their chest.
fn guard_joints(own:vec4<u32>)->vec4<u32> {
    let sway=.25*unpack2x16float(own.x);
    return vec4<u32>(pack2x16float(vec2f(-.22,-.42)+sway),pack2x16float(vec2f(-1.02,-.80)+sway),own.z,own.w);
}
// Whoever speaks beats along with the words with the right hand, opens both
// arms to the crowd at the end of a sentence, and puts a fist up where the
// applause begins. The left hand is at the microphone in between.
fn speaker_joints(own:vec4<u32>,time:f32,calm:f32)->vec4<u32> {
    let t=time-ROUND*floor(time/ROUND);
    let fist=smoothstep(5.0,5.45,t)*(1.-smoothstep(7.3,8.1,t))*calm;
    let phrase=(.35+.65*smoothstep(-.1,.6,sin(time*1.13)))*(1.-fist);
    let wide=smoothstep(.45,.85,sin(time*.71+1.))*(1.-fist);
    let word=sin(time*5.3+.8*sin(time*1.9));
    // A raised fist pumps with the crowd.
    let pump=.28*sin(time*7.)*smoothstep(5.6,6.2,t);
    let talk=vec2f(-.35-.95*phrase-.34*word*phrase,-.75-.45*phrase+.60*word*phrase);
    let open=vec2f(-1.55+.16*word,-.28-.14*word);
    let right=mix(mix(talk,open,wide),vec2f(-2.60+pump,-.38-pump),fist);
    let left=mix(vec2f(-.95,-1.25),open,wide);
    let spine=unpack2x16float(own.z)+vec2f(.05*sin(time*.9),-.09*phrase*(1.+.5*word)+.10*wide+.08*fist);
    let neck=vec2f(.62*sin(time*.55+.5*sin(time*.21)),.10*word*phrase-.12*max(fist,wide));
    return vec4<u32>(pack2x16float(vec2f(right.x,left.x)),pack2x16float(vec2f(right.y,left.y)),pack2x16float(spine),pack2x16float(neck));
}
// Who listens to a speech: during the applause one in three has both arms up,
// one in three pumps a fist along with the speaker's and the others clap. In
// between, now and then, somebody puts a fist up. `calm` is 0 once they flee.
fn listener_joints(a:Actor,own:vec4<u32>,time:f32,joy:f32,calm:f32)->vec4<u32> {
    let kind=fract(53.*a.identity.x);
    let late=6.2832*fract(29.*a.identity.x);
    let burst=smoothstep(.05+.25*fract(11.*a.identity.x),.40+.25*fract(11.*a.identity.x),joy);
    let between=smoothstep(.80,.93,sin(time*(.35+.25*kind)+late))*(1.-burst)*calm;
    let beat=sin(time*7.+.7*sin(late));
    let clap=sin(time*(15.+4.*fract(7.*a.identity.x))+late);
    var shoulder=vec2f(-1.05); var elbow=vec2f(-1.15+.30*clap);
    if kind<.34 {
        shoulder=vec2f(-2.55)+.22*sin(vec2f(time*4.6+late,time*4.9+late+1.1)); elbow=vec2f(-.40)-.22*sin(vec2f(time*5.1+late));
    } else if kind<.67 {
        let up=vec2f(-2.45+.30*beat,-.55-.38*beat);
        shoulder=vec2f(up.x,-.20); elbow=vec2f(up.y,-.45);
        if fract(83.*a.identity.x)<.4 {shoulder=shoulder.yx; elbow=elbow.yx;}
    }
    let s=mix(mix(unpack2x16float(own.x),shoulder,burst),vec2f(-2.40+.25*beat,-.12),between);
    let e=mix(mix(unpack2x16float(own.y),elbow,burst),vec2f(-.55-.32*beat,-.25),between);
    return vec4<u32>(pack2x16float(s),pack2x16float(e),own.z,own.w);
}
struct Stride { joints:vec4<u32>, legs:vec4<u32> }
fn stride_pose(a:Actor,joints:vec4<u32>,walk:Walk)->Stride {
    let run=walk.running;
    let size=a.size_phase.x;
    let long=mix(.80,1.25,run);
    let cycle=walk.gone.x/(size*.80)+walk.gone.y/(size*1.25)+a.size_phase.z;
    if walk.down>0. {
        // Limp: one leg drawn up, the arms anywhere.
        let bend=(.15+.5*a.size_phase.z)*walk.down;
        let arms=-walk.down*vec2f(.4+1.9*a.size_phase.z,2.1-1.7*a.size_phase.w);
        return Stride(vec4<u32>(pack2x16float(arms),pack2x16float(vec2f(-.5)),0u,pack2x16float(vec2f(.6*(a.size_phase.w-.5),0.))),
            vec4<u32>(pack_leg(-bend,2.*bend,.10,0.),pack_leg(-.05,.12,-.12,0.)));
    }
    let drop=mix(.012,.040,run)+.010*sin(cycle*4.*PI);
    let swing=sin(cycle*2.*PI)*mix(.42,.95,run)*(.75+.5*a.size_phase.w);
    let own=unpack2x16float(joints.w);
    let bend=mix(.28,1.45,run);
    return Stride(vec4<u32>(pack2x16float(vec2f(-.06-.25*run)+vec2f(-swing,swing)),pack2x16float(vec2f(-bend)),
        pack2x16float(vec2f(.02*sin(cycle*2.*PI),.10*sin(cycle*2.*PI))),pack2x16float(vec2f(own.x*(1.-.6*run),.05+.08*run))),
        vec4<u32>(striding_leg(cycle,long,run,drop),striding_leg(cycle+.5,long,run,drop)));
}
fn reserve_slot(a:Actor)->u32 {
    if a.color.w<0. {return 0xffffffffu;} let h=a.size_phase.y;
    let p=camera.vp*vec4<f32>(a.pos_yaw.xyz+vec3<f32>(0,h*0.5,0),1);
    var bin=0u;
    if a.color.w>0.5 {
        // A sphere of one body height around the middle holds raised arms and
        // a jump. In a full stand most of the close people are beside or
        // behind the camera, and those cost the most to draw.
        let sx=vec3f(camera.vp[0].x,camera.vp[1].x,camera.vp[2].x);
        let sy=vec3f(camera.vp[0].y,camera.vp[1].y,camera.vp[2].y);
        let ahead=vec3f(camera.vp[0].w,camera.vp[1].w,camera.vp[2].w);
        if p.w < -h || p.w+p.x < -h*length(ahead+sx) || p.w-p.x < -h*length(ahead-sx)
            || p.w+p.y < -h*length(ahead+sy) || p.w-p.y < -h*length(ahead-sy) { return 0xffffffffu; }
        let pixels=h*camera.settings.y/max(p.w,0.01);
        bin=1u;
        // Not everybody at the same size: a crowd is all as far away, and seen
        // through a camera that zooms it changed in one frame, like a shadow
        // falling over it.
        let own=fract(a.identity.x*7.31);
        if pixels>26.+22.*own {bin=2u;}
        // The reduced bodies (REDUCED in geometry.rs) stay within a pixel.
        if pixels>camera.detail_px*(1.+.5*own) {bin=select(select(4u,6u,pixels<=1000.),5u,pixels<=340.);}
    }
    let slot=atomicAdd(&draws[bin*5u+1u],1u);
    return bin*u32(camera.settings.w)+slot;
}

// Bin 3 is a per-view list of heads large enough to resolve individual hairs.
fn store_seat(slot:u32, seat:SeatLight, a:Actor) {
    visible[slot]=seat;
    let count=u32(camera.settings.w);
    if slot/count<4u || camera.game.x==2. {return;}
    let head=camera.vp*vec4<f32>(a.pos_yaw.xyz+vec3<f32>(0.,.94*a.size_phase.y,0.),1.);
    if head.w>.08 && all(abs(head.xy)<vec2<f32>(head.w+.45)) && .22*camera.settings.y/head.w>select(70.,42.,hair_style(a.identity.z)>=4u) {
        // A head belongs to exactly one list. Allocate from opposite ends
        // of bin 3, so a close-up cannot multiply the work for other heads.
        if hair_style(a.identity.z)>=4u && .22*camera.settings.y/head.w>116. {
            let index=atomicAdd(&draws[36],1u);
            visible[4u*count-1u-index]=seat;
        } else {
            let index=atomicAdd(&draws[16],1u);
            visible[3u*count+index]=seat;
        }
    }
}

@compute @workgroup_size(64)
fn select_lod(@builtin(global_invocation_id) gid:vec3<u32>) {
    if gid.x>=u32(camera.settings.w) {return;}
    let a=actor(gid.x);
    let slot=reserve_slot(a);
    if slot!=0xffffffffu {
        if camera.game.y>0. {
            let joints=vec4<u32>(pack2x16float(vec2<f32>(-0.18)),pack2x16float(vec2<f32>(-0.31)),0u,0u);
            store_seat(slot,SeatLight(gid.x,0u,0u,0u,joints,vec4<u32>(0u)),a);
            return;
        }
        let mood=reaction(a,camera.game.z,camera.game.w);
        let joints=spectator_joints(a,camera.settings.x,camera.game.z,camera.game.w,mood);
        store_seat(slot,SeatLight(reacting_seat(gid.x,mood),0u,0u,0u,joints,spectator_legs(a,camera.settings.x,joints,0.,0.,0.,0.)),a);
    }
}

// A single receiver at upper torso height shares the scene's maps across all LODs.
@group(1) @binding(5) var sun_depth:texture_depth_2d;
@group(1) @binding(6) var seat_shadow_sampler:sampler_comparison;
@group(1) @binding(17) var<uniform> headlights:Headlights;
// First vec4 of the existing crowd pose uniform: time, excitement, fear, pivot.
// The crowd's uniform (crowd_pose.wgsl).
struct CrowdNow { mood:vec4<f32>, ring:vec4<f32>, counts:vec4<u32>, beat:vec4<f32> }
@group(1) @binding(19) var<uniform> crowd_now:CrowdNow;
@group(1) @binding(21) var<storage,read> crowd_seats:array<Seat>;
@group(1) @binding(20) var<storage,read> escapes:array<Reaction>;
@group(1) @binding(18) var headlight_depth:texture_depth_2d_array;
// The level's baked static sun map (far_sun.rs): past the live shadow map's
// reach the people still sit in their stands' shade, so it does not pop in
// at ~100 m (Space Racer grandstands, Joep 5 December 2026).
struct CrowdFarSun { view_proj:mat4x4<f32>, params:vec4<f32> };
@group(1) @binding(22) var<uniform> crowd_far_sun:CrowdFarSun;
@group(1) @binding(23) var crowd_far_sun_depth:texture_depth_2d_array;

fn spot_visibility(index:u32,uv:vec2<f32>,z:f32,lamp:Headlight,slope:vec2<f32>,world_p:vec3<f32>)->f32 {
    return textureSampleCompareLevel(headlight_depth,seat_shadow_sampler,uv,i32(index),z);
}
@compute @workgroup_size(64)
fn select_match(@builtin(global_invocation_id) gid:vec3<u32>) {
    let seat_id=gid.x+u32(camera.sun_color.w);
    if camera.game.x==2. && seat_id>=u32(camera.up.w) {return;}
    if seat_id>=u32(camera.settings.w) {return;}
    var a=actor(seat_id);
    var clock=crowd_now.mood.x;
    var excitement=crowd_now.mood.y;
    var fallen=false;
    if camera.physical_poses>0. {
        let contact_pose=actors[physical_base(seat_id)];
        fallen=contact_pose.pos_yaw.w>0.;
        if fallen {
            // Cull and light at the moving body, independently of its seat.
            a.pos_yaw=vec4f(contact_pose.pos_yaw.xyz-vec3f(0.,.5*a.size_phase.y,0.),a.pos_yaw.w);
            clock=contact_pose.size_phase.w;
            excitement=contact_pose.color.x;
        }
    }
    let slot=reserve_slot(a);
    if slot==0xffffffffu {return;}
    // Match the collision pose's height reduction by bending the legs.
    // Keep the size of the skull, torso and limb segments throughout.
    let crouch=0.22*crowd_now.mood.z;
    let p=a.pos_yaw.xyz+vec3<f32>(0.,(0.75-crouch)*a.size_phase.y,0.);
    var sun=1.;
    if camera.game.w>0. && camera.sun.w>0. {
        // One tap for the whole person: past the ground's own texels in a
        // coarse map, which would shade them wherever the land is uneven.
        let m=camera.shadow_vp;
        let texel=2./(length(vec3f(m[0].x,m[1].x,m[2].x))*f32(textureDimensions(sun_depth).x));
        let clip=m*vec4<f32>(p+camera.sun.xyz*max(0.025,1.5*texel),1.);
        let ndc=clip.xyz/clip.w;
        if all(abs(ndc.xy)<=vec2<f32>(0.95)) && ndc.z>=0. && ndc.z<=1. {
            let uv=ndc.xy*vec2<f32>(0.5,-0.5)+0.5;
            sun=mix(1.,textureSampleCompareLevel(sun_depth,seat_shadow_sampler,uv,ndc.z),camera.sun.w);
        } else if crowd_far_sun.params.z>0.5 {
            // One tap, lifted past a texel or two toward the sun (shade.wgsl
            // does the same for crowns past the shared map).
            let lift=max(3.,crowd_far_sun.params.x*1.5);
            let c=crowd_far_sun.view_proj*vec4<f32>(p+camera.sun.xyz*lift,1.);
            if all(abs(c.xy)<=vec2<f32>(1.)) && c.z>=0. && c.z<=1. {
                sun=mix(1.,textureSampleCompareLevel(crowd_far_sun_depth,seat_shadow_sampler,c.xy*vec2<f32>(0.5,-0.5)+0.5,0,c.z),camera.sun.w);
            }
        }
    }
    var energy=vec3<f32>(0.);
    var moment=vec3<f32>(0.);
    for(var i=0u;i<incident_light_count(p);i++){
        let sample=incident_light_sample(i,p,vec3<f32>(0.,1.,0.));
        energy+=sample.irradiance;
        moment+=sample.direction*dot(sample.irradiance,vec3<f32>(0.2126,0.7152,0.0722));
    }
    let direction=moment/max(dot(energy,vec3<f32>(0.2126,0.7152,0.0722)),1e-5);
    energy=min(energy,vec3<f32>(65504.));
    let seat_now=crowd_seats[seat_id];
    if walks(seat_now) {
        let walk=walk_at(seat_now,clock);
        let alarm=max(crowd_now.mood.z,.55*walk.running);
        let stands=walk.speed==0. && walk.down==0.;
        // The town's excitement is what a speech makes of its listeners.
        let joy=select(0.,crowd_now.mood.y*applause(clock-fract(seat_now.shape.w)),stands && seat_now.shape.w>=LISTENS);
        let mood=reaction(a,joy,alarm);
        var joints=spectator_joints(a,clock,joy,select(0.,crowd_now.mood.z,walk.speed==0.),select(vec2f(0.),mood,joy>0.));
        var legs:vec4<u32>;
        if walk.speed>0. || walk.down>0. {
            let pose=stride_pose(a,joints,walk);
            joints=pose.joints; legs=pose.legs;
        } else {
            var jump=CheerJump(0.,0.,0.,0.);
            if stands && seat_now.shape.w>=LISTENS && crowd_now.mood.y>0. {
                joints=listener_joints(a,joints,clock-fract(seat_now.shape.w),joy,crowd_now.mood.y);
            }
            if joy>0. {
                jump=cheer_jump(vec4f(seat_now.params.xyz,hops(seat_now)*smoothstep(.1,.5,joy)),clock,vec2f(joy,crowd_now.mood.z),0.,vec4f(0.));
                joints.x=pack2x16float(max(vec2f(-2.85),unpack2x16float(joints.x)+jump.arm_swing));
            } else if seat_now.shape.w==GUARDS {joints=guard_joints(joints);}
            else if seat_now.shape.w==SPEAKS {joints=speaker_joints(joints,clock,crowd_now.mood.y);}
            legs=spectator_legs(a,clock,joints,0.,0.,jump.compression,jump.tuck);
        }
        let seen=SeatLight(reacting_seat(seat_id,mood),pack2x16float(energy.rg),pack2x16float(vec2<f32>(energy.b,0.)),
            pack4x8snorm(vec4<f32>(direction,sun)),joints,legs);
        store_seat(slot,seen,a);
        // List 0 holds stands, which a match has none of: here it holds
        // whoever has a shadow.
        if camera.walkers>0. && tall_px(a)>.1 {
            visible[atomicAdd(&draws[1],1u)]=seen;
        }
        return;
    }
    let escape=escapes[seat_id];
    let offset=displacement(escape,crowd_now.mood.x);
    let speed=select(abs(displacement(escape,crowd_now.mood.x+1./120.)-offset)*120.,0.,fallen);
    let right=vec2<f32>(cos(a.pos_yaw.w),-sin(a.pos_yaw.w));
    let travel=dot(a.pos_yaw.xz-actors[seat_id].pos_yaw.xz,right)/a.size_phase.x;
    let alarm=gesture_fear(crowd_now.mood.z,offset);
    let mood=reaction(a,excitement,alarm);
    var joints=spectator_joints(a,clock,excitement,alarm,mood);
    let stride=min(abs(displacement(escape,crowd_now.mood.x+0.016)-offset)*24.,1.);
    let jump=cheer_jump(crowd_seats[seat_id].params,clock,vec2f(excitement,crowd_now.mood.z),stride,crowd_now.beat);
    joints.x=pack2x16float(max(vec2f(-2.85),unpack2x16float(joints.x)+jump.arm_swing));
    let step_weight=smoothstep(0.12,0.75,speed);
    if step_weight>0. {
        let counter=sin(travel*2.*PI/(0.32+0.05*a.size_phase.w))*step_weight;
        joints.x=pack2x16float(unpack2x16float(joints.x)+vec2<f32>(0.15,-0.15)*counter);
        joints.z=pack2x16float(unpack2x16float(joints.z)+vec2<f32>(0.025,0.09)*counter);
    }
    // Both hands grip the lower edge. Keep the jump but suppress independent waves.
    if crowd_seats[seat_id].shape.y > 0. {
        joints.x=pack2x16float(vec2f(-2.78));
        joints.y=pack2x16float(vec2f(-0.25));
        joints.z=0u;
    }
    let legs=spectator_legs(a,clock,joints,travel,speed,crouch+jump.compression,jump.tuck);
    store_seat(slot,SeatLight(reacting_seat(seat_id,mood),pack2x16float(energy.rg),pack2x16float(vec2<f32>(energy.b,blast_turn_at(escape,crowd_now.mood.x))),
        pack4x8snorm(vec4<f32>(direction,sun)),joints,legs),a);
}
@group(0) @binding(4) var<storage,read> draw_ids:array<SeatLight>;
@group(1) @binding(0) var atlas:texture_2d<f32>;
@group(1) @binding(1) var atlas_sampler:sampler;
struct V { @builtin(position) pos:vec4<f32>, @location(0) n:vec3<f32>, @location(1) local:vec3<f32>,
    @location(2) color:vec3<f32>, @location(3) @interpolate(flat) mat:u32,
    @location(4) @interpolate(flat) identity:vec4<f32>, @location(5) disc:vec2<f32>, @location(6) uv:vec2<f32>, @location(7) @interpolate(flat) lamps:vec3<f32>,
    @location(8) @interpolate(flat) direction_sun:vec4<f32>, @location(9) world:vec3<f32>, @location(10) @interpolate(flat) appearance:u32 }
fn rotate(angle:f32) -> mat2x2<f32> {
    return mat2x2<f32>(cos(angle),sin(angle),-sin(angle),cos(angle));
}
fn turn_xz(v:vec3<f32>,rotation:mat2x2<f32>)->vec3<f32> {
    let xz=rotation*v.xz;
    return vec3<f32>(xz.x,v.y,xz.y);
}
fn artifact_sample(tile:u32, uv:vec2<f32>) -> vec4<f32> {
    let origin=vec2<f32>(f32(tile%4u),f32(tile/4u));
    let local=clamp(uv,vec2<f32>(0.001),vec2<f32>(0.999));
    return textureSampleLevel(atlas,atlas_sampler,(origin+local)/vec2<f32>(4.,2.),0.);
}
@vertex fn vs(@location(0) position:vec4<f32>,@location(1) direction:vec4<f32>,@location(2) pivot:vec4<f32>,
    @location(3) tags:vec4<u32>,@location(4) bones:vec4<f32>,@location(5) face0:vec4<f32>,
    @location(6) face1:vec4<f32>,@location(7) face2:vec4<f32>,@location(8) face3:vec4<f32>,
    @builtin(instance_index) idx:u32)->V {
    return pose_vertex(position,direction,pivot,tags,bones,face0,face1,face2,face3,vec3f(0.),draw_ids[tags.z*u32(camera.settings.w)+idx]);
}
// identity.y stores 10 pigment bits, 7 muscle bits and 7 age bits.
fn hair_style(z:f32)->u32 {
    let code=u32(z*16777216.)&3u;
    return select(u32(floor(z*4194304.)/4194304.*3.),code+3u,code!=0u);
}
fn hair_mesh(z:f32)->u32 {
    let style=hair_style(z);
    return select(style,select(0u,2u,style==4u),style>=4u);
}
fn face_identity(id:vec4<f32>)->vec4<f32> {
    return vec4<f32>(id.x,floor(id.y*1024.)/1024.,floor(id.z*4194304.)/4194304.,floor(id.w*4096.)/4096.);
}
fn face_band(y:f32, center:f32, radius:f32)->f32 {
    let d=(y-center)/radius;
    let t=max(0.,1.-d*d);
    return t*t;
}
// The same seeded performance drives FaceRig in assets/skinned/warp_human.rs.
// Eye movements have short transitions and long fixations.
fn gaze_at(seed:f32, time:f32)->vec2f {
    let cycle=time/(1.32+.91*fract(seed*17.))+seed*8.;
    let i=floor(cycle);
    let step=vec2f(.381966,.732051);
    let base=vec2f(19.,31.)*seed+i*step;
    let aim=mix(fract(base),fract(base+step),smoothstep(.0,.065,fract(cycle)));
    return (aim-.5)*vec2f(.34,.16);
}
fn expression(rest:vec3f, seed:f32, time:f32, closure:vec3f,mood:vec2f)->vec3f {
    let x=abs(rest.x);
    let side=sign(rest.x);
    let clock=time+17.*seed;
    let warmth=fract(13.*seed);
    let reaction=smoothstep(.22,.96,sin(clock*(.83+.41*fract(seed*11.))));
    let rest_smile=clamp(-.09+.92*warmth*warmth+.27*reaction, -.09,1.);
    let smile=mix(mix(rest_smile,1.29,mood.x),-.56,mood.y);
    let skew=(fract(seed*29.)-.5)*.32;
    let front=smoothstep(.028,.052,rest.z);
    let lip=face_band(x,.016,.016)*face_band(rest.y,.887,.014);
    let cheek=face_band(x,.026,.018)*face_band(rest.y,.905,.017);
    let corner=(lip+.43*cheek)*front*(smile+side*skew);
    var motion=vec3f(.0024*side,.00355,-.0012)*corner;
    let brow=face_band(x,.019,.021)*face_band(rest.y,.935,.008)*front;
    let lift=.0007+.002*(fract(seed*37.)-.5)+.0023*smoothstep(.65,.99,sin(clock*1.73+side*.19));
    let inner=1.-smoothstep(.010,.028,x);
    motion.y+=brow*(lift+.0014*mood.x+.0032*inner*mood.y);
    motion.y-=.0017*mood.y*face_band(x,0.,.016)*face_band(rest.y,.884,.011)*front;
    if any(closure!=vec3f(0.)) {
        let phase=fract(time/(2.85+1.6*seed)+seed+.065*sin(time*1.11+seed*9.));
        let blink=smoothstep(0.,.019,phase)*(1.-smoothstep(.026,.066,phase));
        let opening=.31+.19*fract(seed*23.)-.08*smile+.025*sin(clock*1.73)+.16*mood.y-.065*mood.x;
        motion+=.012*closure*mix(-opening,1.,blink);
    }
    return motion;
}
// Apply the same volume and sway to the cutout and the fine hair.
// The crown lifts away from the head, the hem of a bob moves as a unit.
fn groom_offset(p:vec3f, style:u32, seed:f32, time:f32)->vec3f {
    let crown=smoothstep(.949,1.005,p.y);
    let wave=sin(p.x*95.+p.z*61.+seed*23.);
    let side=2.*seed-1.;
    if style==1u {
        let hem=1.-smoothstep(.85,.96,p.y);
        let swing=sin(time*1.85+seed*17.+p.z*19.-hem);
        let bend=sin(86.*p.y+31.*p.z+seed*11.);
        return vec3f(hem*(.003*swing+.0027*bend),crown*.003,hem*.0015*swing);
    }
    let lift=select(.005,.009,style==2u)*crown;
    return vec3f(side*.004*crown,lift*(.74+.35*wave+.28*side),lift*.35);
}
// Whoever fell lies as their instance does.
fn body_turn(i:u32,upright:mat3x3f)->mat3x3f {
    if camera.walkers<=0. {return upright;}
    let pose=poses[u32(camera.game.y)+2u*i];
    if (pose.mesh_info.x&WALKER)==0u {return upright;}
    return mat3x3f(vec3f(pose.x.x,pose.y.x,pose.z.x),vec3f(pose.x.y,pose.y.y,pose.z.y),vec3f(pose.x.z,pose.y.z,pose.z.z))*(1./length(vec3f(pose.x.y,pose.y.y,pose.z.y)));
}
fn pose_vertex(position:vec4<f32>,direction:vec4<f32>,pivot:vec4<f32>,tags:vec4<u32>,bones:vec4<f32>,
    face0:vec4<f32>,face1:vec4<f32>,face2:vec4<f32>,face3:vec4<f32>,hair_axis:vec3f,seat:SeatLight)->V {
    let rest=position.xyz*1.2; let normal=direction.xyz; let center=pivot.xyz;
    let tagged_mat=tags.x; let arm=f32(tags.y)-1.; let bin=tags.z;
    let a=actor(seat.index&0xffffffu);
    var axis_world=hair_axis;
    var p=rest; var n=normal; var anchor=center;
    // The simple figures of bins 1 and 2 have their parts' centres there.
    let anatomical=center.z< -0.9;
    var o:V;
    let mat=tagged_mat & 31u;
    let mood=vec2f(vec2u((seat.index>>24u)&15u,seat.index>>28u))/15.;
    let mask=tagged_mat >> 5u;
    // Keep the silhouette when individual ribbons become subpixel.
    // The medium mesh has only an ellipsoid. Move its back below the
    // nape, leaving the forehead clear. The far impostor is a few pixels.
    let cut=hair_style(a.identity.z);
    if mat==7u && !anatomical && bin!=1u && cut>=4u {
        let back=1.-smoothstep(-.012,.045,rest.z);
        if cut==4u {
            p.x*=1.53;
            p.y+=.037-.098*back*(1.-smoothstep(.927,.995,rest.y));
            p.z*=1.47;
        } else {
            p.y-=.151*back*(1.-smoothstep(.92,.983,rest.y));
            p.z-=.026*back;
        }
    }
    var shell=0.;
    if cut>=4u && (mat==21u || mat==22u) {
        let head=camera.vp*vec4f(a.pos_yaw.xyz+vec3f(0.,.94*a.size_phase.y,0.),1.);
        shell=1.-smoothstep(42.,64.,.22*camera.settings.y/max(.08,head.w));
        if camera.game.x==2. {shell=1.;}
        if cut==4u && mat==22u {
            p+=shell*(rest-vec3f(0.,.942,0.))*vec3f(.78,.55,.49);
        }
        if cut>=5u && mat==21u {
            // The bob supplies a low-cost long layer over the scalp.
            let ends=1.-smoothstep(.851,.936,rest.y);
            p.y-=.082*ends;
            p.z+=.022*ends*sign(rest.z);
            p=mix(vec3f(0.,.94,0.),p,.5+.5*shell);
        }
    }
    if mat>=20u {
        // Approximate flow on the underlying groom between the fine ribbons.
        let dome=normalize(rest-vec3f(0.,.938,.002));
        let comb=select(vec3f(.45,-.65,.42),vec3f(sign(rest.x)*.46,-1.,-.12),mat==21u);
        axis_world=comb-dome*dot(dome,comb);
        n=dome;
    }
    // People store wardrobe + 1 in the low nine bits. Zero is a stand.
    let appearance=u32(max(0.,a.color.w-1.));
    let outfit=appearance & 3u;
    let shoe=bitcast<u32>(a.color.z);
    let fit=(shoe>>24u)&3u;
    let fabric=(shoe>>26u)&3u;
    if (mask!=0u && (mask & (1u<<outfit))==0u) || (mat>=20u && mat!=20u+hair_mesh(a.identity.z) && !(cut>=5u && mat==21u && shell>0.)) {
        o.pos=vec4<f32>(2.,2.,2.,1.);
        return o;
    }
    if bin!=0u {
        let shoulders=unpack2x16float(seat.joints.x);
        let elbows=unpack2x16float(seat.joints.y);
        let right_arm=select(arm>0.,rest.x>0.,anatomical);
        let angle=select(shoulders.x,shoulders.y,right_arm);
        let elbow_angle=select(elbows.x,elbows.y,right_arm);
        // As each shoulder lowers, let the wrist settle beside the thigh.
        let tuck=1.-smoothstep(0.18,0.78,-angle);
        let zones=1.-clamp(abs(vec3<f32>(rest.y)-vec3<f32>(0.78,0.615,0.46))/vec3<f32>(0.12,0.15,0.105),vec3<f32>(0.),vec3<f32>(1.));
        let sections=vec2<u32>(a.size_phase.zw*16777216.)&vec2<u32>(4095u);
        let packed=sections.x|(sections.y<<12u);
        let regions=(unpack4x8unorm(packed).xyz*255.-128.)*(0.15/127.);
        let offsets=zones*zones*(3.-2.*zones)*regions;
        let ribs=max(0.,regions.x-regions.z);
        let trunk=(0.42*ribs+0.30*max(regions.y,0.)-0.012)*(1.-smoothstep(0.,0.175,abs(rest.y-0.62)));
        let taper=0.08*(1.-smoothstep(0.,0.20,abs(rest.y-0.48)));
        let width=1.+dot(offsets,vec3<f32>(1.))+trunk-taper;
        let muscle=f32(u32(a.identity.y*131072.)&127u)/127.;
        let thigh=(muscle-0.5)*(1.-smoothstep(0.,0.12,abs(rest.y-0.365)));
        let depth=1.+dot(offsets,vec3<f32>(0.65,1.35,0.45))+0.18*thigh;
        let head=select(smoothstep(0.825,0.860,select(rest.y,center.y,bin==1u)),face3.w,anatomical);
        let limb=select(f32(arm!=0.),bones.x,anatomical);
        let breadth=mix(1.,width,(1.-head)*(1.-0.85*limb));
        let skull=mix(1.,a.size_phase.y/a.size_phase.x,head);
        let section=vec3<f32>(breadth*skull,1.,mix(1.,depth,(1.-head)*(1.-limb))*skull);
        if anatomical && mat==12u {
            // Garment::weights stores clearance and hem drop in spare lanes.
            let room=vec4f(0.,-.002,.007,.015)[fit];
            let loft=vec4f(0.,.002,.001,0.)[fabric];
            p+=n*(room+loft)*position.w;
            p.y-=room*direction.w;
        }
        let belly_y=(rest.y-0.60)/0.125;
        let belly=max(0.,1.-belly_y*belly_y);
        p.z+=belly*belly*max(regions.y,0.)*max(p.z,0.)*(1.-limb)*2.;
        if anatomical && limb>0. {
            let side=sign(rest.x);
            let start=vec3<f32>(side*0.1008,0.805,-0.012);
            let axis=vec3<f32>(side*0.087,-0.1056,-0.0012);
            let t=dot(p-start,axis)/dot(axis,axis);
            let u=(t-0.66)/0.66;
            p+=(p-start-t*axis)*(limb*max(0.,1.-u*u)*(muscle-0.4)*0.68);
        }
        if anatomical && mat==12u && min(shoulders.x,shoulders.y)< -0.32 {
            // Pull cloth towards the raised shoulder. Blend across the sternum
            // so two different arm angles never split the centre seam.
            let lifts=smoothstep(vec2f(.32),vec2f(2.2),-shoulders);
            let pull=mix(lifts.x,lifts.y,smoothstep(-.075,.075,rest.x));
            let compliance=vec4f(1.,.79,.49,1.)[fabric];
            let slack=compliance*vec4f(1.,.75,1.12,1.26)[fit];
            let panel=(1.-limb)*(1.-smoothstep(.72,.812,rest.y));
            let free=select(1.,smoothstep(.523,.59,rest.y),outfit==0u);
            let tension=pull*panel*slack*free;
            let rib=abs(rest.x);
            let line=rest.y-.64-.68*rib+.019*pull;
            let fold=exp(-430.*line*line)*smoothstep(.016,.09,rib);
            let phase=vec4f(174.,136.,108.,174.)[fabric]*line;
            p.y+=tension*(.006+.012*smoothstep(.02,.11,rib));
            p+=n*(.003*tension*fold*sin(phase));
            let gradient=vec3f(-.68*sign(rest.x),1.,0.)*(.52*tension*fold*cos(phase));
            n-=gradient-n*dot(n,gradient);
        }
        p*=section;
        n/=section;
        anchor*=section;
        if anatomical {
            let squared=face_identity(a.identity)*face_identity(a.identity);
            let raw=squared*squared+0.001;
            let weights=raw/dot(raw,vec4<f32>(1.));
            p+=section*0.055*(face0.xyz*weights.x+face1.xyz*weights.y+face2.xyz*weights.z+face3.xyz*weights.w);
            if (mat>=20u || mat==7u) && hair_style(a.identity.z)<4u {
                p+=section*groom_offset(p/section,hair_style(a.identity.z),a.identity.x,camera.settings.x);
            }
            if rest.y>0.79 && mat!=7u && mat<20u {
                let features=u32(a.identity.w*16777216.);
                let androgen=f32(features&63u)/31.5-1.;
                let angularity=f32((features>>6u)&63u)/31.5-1.;
                let years=18.+f32(u32(a.identity.y*16777216.)&127u);
                let maturity=clamp((years-40.)/40.,0.,1.);
                let jaw=face_band(rest.y,0.886,0.040);
                let neck=face_band(rest.y,0.843,0.047)*max(0.,1.-rest.x*rest.x/0.0036);
                let cheek=face_band(rest.y,0.911,0.011)-face_band(rest.y,0.898,0.015);
                let jaw_width=0.065*maturity+0.10*(muscle-0.5)+0.10*(a.identity.x-0.5)+0.105*androgen;
                let front=clamp(rest.z/0.05,0.,1.)*head;
                p.x*=1.+head*jaw*jaw_width+0.050*front*angularity*cheek+0.14*androgen*neck;
                p.z+=section.z*front*androgen*(0.004*face_band(rest.y,0.876,0.017)+0.0025*face_band(rest.y,0.936,0.009));
            }
            if (mat==11u || mat==13u) && rest.y>.87 && rest.y<.945 && rest.z>.028 {
                let closure=vec3f(face0.w,face1.w,face2.w);
                p+=section*expression(rest,a.identity.x,camera.settings.x,closure,mood);
            }
            let side=sign(rest.x);
            let shoulder=vec3<f32>(side*0.1008,0.805,-0.012);
            let elbow=vec3<f32>(side*0.1878,0.6994,-0.0132);
            // The anatomical bind already bends the forearm forward. Open that
            // bend at rest and let the upper arm hang in the plane of the ribs.
            let lower=rotate(elbow_angle+0.44*tuck);
            p=vec3<f32>(p.x,mix(p.yz,elbow.yz+lower*(p.yz-elbow.yz),bones.y));
            n=vec3<f32>(n.x,mix(n.yz,lower*n.yz,bones.y));
            let relax=rotate(-(0.61-0.045*tuck-0.26*max(0.,regions.z))*side);
            var rest_arm=vec3<f32>(shoulder.xy+relax*(p.xy-shoulder.xy),p.z);
            var arm_normal=vec3<f32>(relax*n.xy,n.z);
            // A bent elbow brings the palm back towards the chest.
            if bones.y>0. {
                let hinge=vec3f(shoulder.xy+relax*(elbow.xy-shoulder.xy),elbow.z);
                let inward=rotate(side*bones.y*(1.-tuck)*(.36+.26*smoothstep(.3,1.35,-elbow_angle)));
                rest_arm=hinge+turn_xz(rest_arm-hinge,inward);
                arm_normal=turn_xz(arm_normal,inward);
            }
            let swing=rotate(angle+0.27*tuck);
            p=mix(p,vec3<f32>(rest_arm.x,shoulder.yz+swing*(rest_arm.yz-shoulder.yz)),bones.x);

            n=mix(n,vec3<f32>(arm_normal.x,swing*arm_normal.yz),bones.x);
        } else if arm!=0. {
            let pivot=vec3<f32>(arm*0.118,0.770,0.);
            let rot=rotate(angle+0.09*tuck);
            if center.y<0.65 {
                let elbow=vec3<f32>(arm*0.13,0.646,0.008);
                let forearm=rotate(elbow_angle);
                var e=p-elbow; p=elbow+vec3<f32>(e.x,forearm*e.yz);
                e=anchor-elbow; anchor=elbow+vec3<f32>(e.x,forearm*e.yz);
                n=vec3<f32>(n.x,forearm*n.yz);
            }
            let inward=rotate(-0.040*tuck*arm);
            p=vec3f(pivot.xy+inward*(p.xy-pivot.xy),p.z);
            anchor=vec3f(pivot.xy+inward*(anchor.xy-pivot.xy),anchor.z);
            n=vec3f(inward*n.xy,n.z);
            var d=p-pivot; p=pivot+vec3<f32>(d.x,rot*d.yz);
            d=anchor-pivot; anchor=pivot+vec3<f32>(d.x,rot*d.yz);
            n=vec3<f32>(n.x,rot*n.yz);
        }
        // Lift the collarbone with the raising arm about its inner end.
        let arm_weight=select(f32(arm!=0.),bones.x,anatomical);
        // Settle the shoulder girdle into the upper chest, taking the outer
        // shirt and sleeve with it. Keep the neck and middle of the collar fixed.
        let shoulder_point=select(rest,center,bin==1u);
        let outer_chest=smoothstep(0.032,0.104,abs(shoulder_point.x))
            *smoothstep(0.70,0.78,shoulder_point.y)*(1.-smoothstep(0.81,0.85,shoulder_point.y));
        let shoulder_drop=0.018*tuck*max(arm_weight,outer_chest);
        p.y-=shoulder_drop;
        anchor.y-=shoulder_drop;
        if arm_weight>0. {
            let side=select(-1.,1.,right_arm);
            let collar=vec2<f32>(0.025*side,0.79);
            let lift=rotate(side*0.14*smoothstep(0.4,2.0,-angle)*arm_weight);
            p=vec3<f32>(collar+lift*(p.xy-collar),p.z);
            n=vec3<f32>(lift*n.xy,n.z);
            anchor=vec3<f32>(collar+lift*(anchor.xy-collar),anchor.z);
        }
        // Hierarchical hip, knee and ankle. Counter-rotate the ankle to
        // plant the shoe and lower the pelvis as the two leg segments flex.
        let right_leg=select(center.x>0.,rest.x>0.,anatomical);
        let joints=select(seat.legs.xy,seat.legs.zw,right_leg);
        let pitch=unpack2x16float(joints.x);
        let roll_drop=unpack2x16float(joints.y);
        let drop=roll_drop.y;
        let hip=vec3<f32>(select(-0.055,0.055,right_leg),0.527,0.);
        let ankle=vec3<f32>(hip.x,0.046,0.);
        let knee=vec2<f32>(0.269,0.);
        // A nonzero lateral centre distinguishes trouser rows from the pelvis.
        let leg=select(f32(mat==3u || (mat==2u && center.x!=0.)),bones.z,anatomical);
        let shin=select(leg*(1.-smoothstep(.235,.303,rest.y)),bones.w,anatomical);
        let foot=shin*select(f32(mat==3u),1.-smoothstep(0.042,0.084,rest.y),anatomical);
        if leg>0. {
            let foot_roll=rotate(-roll_drop.x*foot);
            let foot_pitch=rotate(-(pitch.x+pitch.y)*foot);
            let knee_pitch=rotate(pitch.y*shin);
            let hip_pitch=rotate(pitch.x*leg);
            let hip_roll=rotate(roll_drop.x*leg);
            // For impostors the animated centre moves the entire splat.
            let impostor=bin==1u && camera.settings.z==2.;
            let source=select(p,anchor,impostor);
            var point=vec3<f32>(ankle.xy+foot_roll*(source.xy-ankle.xy),source.z);
            point=vec3<f32>(point.x,ankle.yz+foot_pitch*(point.yz-ankle.yz));
            point=vec3<f32>(point.x,knee+knee_pitch*(point.yz-knee));
            point=vec3<f32>(point.x,hip.yz+hip_pitch*(point.yz-hip.yz));
            point=vec3<f32>(hip.xy+hip_roll*(point.xy-hip.xy),point.z);
            p=point;
            anchor=point;
            n=vec3<f32>(foot_roll*n.xy,n.z);
            n=vec3<f32>(n.x,hip_pitch*(knee_pitch*(foot_pitch*n.yz)));
            n=vec3<f32>(hip_roll*n.xy,n.z);
        }
        // The fitted mesh has a wide A-stance; the coarse mesh already stands
        // nearly under the hips. Bring in each leg from hip to ankle, translating
        // the entire sole equally so the planted shoe stays level.
        let bind_y=select(rest.y,center.y,bin==1u);
        let inset=select(0.005,0.058,anatomical)*leg*(1.-smoothstep(ankle.y,hip.y,bind_y));
        let inward=select(inset,-inset,right_leg);
        p.x+=inward;
        anchor.x+=inward;
        let pelvis_shift=0.42*unpack2x16float(seat.joints.z).x;
        p.x+=pelvis_shift; anchor.x+=pelvis_shift;
        p.y-=drop; anchor.y-=drop;
        // Neck first, then the spine parent. Skin, eyes and hair share the
        // same head motion; the upper body carries both shoulder joints.
        let spine=unpack2x16float(seat.joints.z);
        let neck=unpack2x16float(seat.joints.w);
        let blast_turn=unpack2x16float(seat.blue_turn).y;
        let rest_height=select(rest.y,center.y,bin==1u);
        let head_weight=select(smoothstep(0.81,0.87,rest_height),face3.w,anatomical);
        let chest_weight=max(smoothstep(0.46,0.70,rest_height),arm_weight);
        if head_weight>0. {
            let nod=rotate(neck.y*head_weight);
            let turn=rotate((neck.x+0.23*blast_turn)*head_weight);
            let pivot=vec3<f32>(0.,0.835-drop,0.);
            p=vec3<f32>(p.x,pivot.yz+nod*(p.yz-pivot.yz));
            p=turn_xz(p,turn);
            n=vec3<f32>(n.x,nod*n.yz);
            n=turn_xz(n,turn);
            axis_world=turn_xz(vec3f(axis_world.x,nod*axis_world.yz),turn);
            anchor=vec3<f32>(anchor.x,pivot.yz+nod*(anchor.yz-pivot.yz));
            anchor=turn_xz(anchor,turn);
        }
        // Feet keep their row heading; the pelvis pivots over the legs and
        // the shoulders and neck carry the rest of the turn.
        let hip_weight=max(smoothstep(0.08,0.46,rest_height),arm_weight);
        if chest_weight>0. || (blast_turn!=0. && hip_weight>0.) {
            let twist=rotate(spine.y*chest_weight+blast_turn*(0.34*hip_weight+0.43*chest_weight));
            let lean=rotate(spine.x*chest_weight);
            let waist=vec2<f32>(0.,0.49-drop);
            p=turn_xz(p,twist);
            p=vec3<f32>(waist+lean*(p.xy-waist),p.z);
            axis_world=turn_xz(axis_world,twist);
            axis_world=vec3f(lean*axis_world.xy,axis_world.z);
            n=turn_xz(n,twist);
            n=vec3<f32>(lean*n.xy,n.z);
            anchor=turn_xz(anchor,twist);
            anchor=vec3<f32>(waist+lean*(anchor.xy-waist),anchor.z);
        }
    }
    let scale=select(a.size_phase.xyz,vec3<f32>(a.size_phase.x,a.size_phase.y,a.size_phase.x),bin!=0u);
    let yaw=a.pos_yaw.w; let upright=mat3x3<f32>(vec3<f32>(cos(yaw),0,-sin(yaw)),vec3<f32>(0,1,0),vec3<f32>(sin(yaw),0,cos(yaw)));
    let rot=body_turn(seat.index&0xffffffu,upright);
    var world=a.pos_yaw.xyz+rot*(scale*p); var disc=vec2<f32>(0.);
    var splat=vec3f(0.);
    if bin==1u && camera.settings.z==2. {
        // A camera-facing elliptical splat for each articulated part.
        let d=(rest-center)*scale;
        world=a.pos_yaw.xyz+rot*(scale*anchor);
        splat=camera.right.xyz*d.x+camera.up.xyz*d.y;
        disc=sign(rest.xy-center.xy);
        // Keep the full width of the connected knee and soften the chest corners.
        if mat==2u && center.x!=0. {disc=vec2f(0.);}
        if mat==1u && arm==0. {disc.y*=.67;}
    }
    var world_n=rot*(n/scale);
    axis_world=rot*axis_world;
    if camera.physical_poses>0. {
        let base=physical_base(seat.index&0xffffffu);
        let contact_pose=actors[base];
        if contact_pose.pos_yaw.w>0. {
            let limb=select(f32(arm!=0.),bones.x,anatomical);
            let forearm=select(f32(center.y<.65),bones.y,anatomical);
            let leg=select(f32(mat==3u || (mat==2u && center.x!=0.)),bones.z,anatomical);
            let shin=select(1.-smoothstep(.235,.303,rest.y),bones.w,anatomical);
            let head=select(smoothstep(.81,.87,rest.y),face3.w,anatomical);
            let skin=physical_skin(base,rest,limb,forearm,leg,shin,head);
            world=(skin*vec4f(world-a.pos_yaw.xyz+contact_pose.size_phase.xyz,1.)).xyz;
            world_n=(skin*vec4f(world_n,0.)).xyz;
            axis_world=(skin*vec4f(axis_world,0.)).xyz;
        }
    }
    world+=splat;
    if bin==1u && camera.settings.z==2. {
        // Round, as the body it stands for. With the one normal of its part
        // everybody who faced away from the sun went dark at this distance.
        let edge=sign(rest.xy-center.xy);
        // Upright, also seen from above: tilted to the camera a whole crowd was
        // brighter than its bodies, and went dark at the zoom that draws those.
        let front=cross(camera.right.xyz,camera.up.xyz);
        world_n=normalize(vec3f(front.x,.12,front.z))+camera.right.xyz*edge.x*1.6+vec3f(0.,edge.y*.35,0.);
    }
    o.lamps=vec3<f32>(unpack2x16float(seat.rg),unpack2x16float(seat.blue_turn).x);
    o.direction_sun=unpack4x8snorm(seat.direction_sun);
    o.world=world; o.uv=center.xy; o.pos=camera.vp*vec4<f32>(world,1); o.n=world_n; o.local=rest;
    if mat==6u {
        // Keep attention on the action during a cheer. Look towards the
        // direction of the startled head turn when alarmed.
        let gaze=gaze_at(a.identity.x,camera.settings.x)*(1.-.8*mood.x);
        let look=vec2f(.13*sign(fract(23.*a.identity.x)-.5),.055);
        o.uv=normal.xy-mix(gaze,look,mood.y);
    }
    var dye=a.color.x;
    if mat==2u || mat==14u {dye=a.color.y;}
    if mat==3u {dye=f32(shoe&0xffffffu);}
    o.color=unpack4x8unorm(u32(dye)).rgb;
    if mat==7u || mat>=20u {o.color=axis_world;}
    if mat==12u {disc.x=pivot.w;}
    o.appearance=appearance|(fabric<<24u); o.mat=select(mat,1u,!anatomical && arm!=0. && mat==4u && outfit!=1u && rest.y>0.558); o.identity=a.identity; o.disc=disc; return o;
}
@vertex fn crowd_strand(@builtin(vertex_index) vertex:u32,@builtin(instance_index) idx:u32)->V {
    let count=u32(camera.settings.w);
    let start=6144u*FIBRE_VERTICES;
    let close=vertex>=start;
    let id=vertex%start;
    let seat=draw_ids[select(3u*count+idx,4u*count-1u-idx,close)];
    let a=actor(seat.index&0xffffffu); let sq=face_identity(a.identity)*face_identity(a.identity);
    let raw=sq*sq+.001; let w=raw/dot(raw,vec4<f32>(1.));
    let style=hair_style(a.identity.z);
    let distance=(camera.vp*vec4f(a.pos_yaw.xyz+vec3f(0.,.94*a.size_phase.y,0.),1.)).w;
    let extra=smoothstep(116.,210.,.22*camera.settings.y/max(.08,distance));
    let fibre=grow_strand(id,style,u32(a.identity.x*16777216.),w,camera.settings.x);
    let zero=vec4<f32>(0.);
    // The crowd has a deterministic neck animation. Delayed rotation
    // provides inertia without allocating simulation state per spectator.
    var centre=fibre.p;
    if style>=4u && (camera.game.x>0. || camera.game.y==0.) {
        let beat=camera.settings.x*(2.+1.4*a.size_phase.w)+6.2832*a.size_phase.z;
        let rate=.30*.31*cos(beat*.31+a.size_phase.z*12.)+.08*.64*cos(beat*.64);
        let free=select(1.-smoothstep(.75,.95,centre.y),smoothstep(.05,.101,length(centre-vec3f(0.,.943,-.005))),style==4u);
        centre=turn_xz(centre,rotate(-free*rate*select(select(.64,.83,style==5u),.30,style==4u)));
    }
    // Pose the centreline and tangent together. Expand perpendicular to
    // the projected hair so edge-on ribbons retain their coverage.
    var v=pose_vertex(vec4f(centre/1.2,0.),vec4f(fibre.normal,0.),vec4f(0.,0.,-1.,0.),
        vec4<u32>(7u,1u,4u,0u),zero,zero,zero,zero,vec4f(0.,0.,0.,1.),fibre.tangent,seat);
    let right=camera.right.xyz;
    let up=camera.up.xyz;
    let perpendicular=right*dot(up,v.color)-up*dot(right,v.color);
    let across=perpendicular*inverseSqrt(max(1e-8,dot(perpendicular,perpendicular)));
    let pixel=max(v.pos.w,0.01)/camera.settings.y;
    let detail=select(0.,extra,style>=4u);
    let width=select(.31,.67,style==4u);
    let radius=fibre.radius*a.size_phase.y*select(mix(1.,width,detail),width*detail,id>=1536u*FIBRE_VERTICES);
    let filtered=max(radius,0.78*pixel);
    v.world+=across*(fibre.side*filtered);
    v.pos=camera.vp*vec4f(v.world,1.);
    v.mat=23u;
    v.disc=vec2f(fibre.side,fibre.exposure);
    v.uv=vec2f(fibre.tint,radius/filtered*smoothstep(70.,106.,0.22/pixel*select(1.,1.67,style>=4u)));
    return v;
}
fn human_color(v:V, eye_dir:vec3<f32>)->vec4<f32>{
    if v.mat!=23u && dot(v.disc,v.disc)>1. {discard;}
    let id=face_identity(v.identity); let p=v.local; let n=normalize(v.n);
    let pigment=mix(vec3<f32>(0.28,0.125,0.076),vec3<f32>(0.85,0.55,0.409),id.y);
    let tile=u32(id.w*3.);
    // Median cheek colour sampled from the three source albedos. Use the
    // same pigmentation at the collar, wrists and across the detailed face.
    let cheeks=array<vec3<f32>,3>(vec3<f32>(0.855,0.659,0.541),vec3<f32>(0.894,0.741,0.639),vec3<f32>(0.353,0.224,0.149));
    let skin=mix(cheeks[tile],pigment,0.46);
    let hair_bits=(v.appearance&0xffffffu)>>9u;
    let base_hair=vec3<f32>(vec3<u32>(hair_bits>>8u,hair_bits>>4u,hair_bits) & vec3<u32>(15u))/15.;
    let years=18.+f32(u32(v.identity.y*16777216.)&127u);
    let grey=smoothstep(35.+16.*id.x,79.,years);
    var hair=mix(base_hair,vec3<f32>(0.68,0.67,0.64),grey);
    let style=hair_style(v.identity.z);
    var density=1.;
    if v.mat>=20u {
        // Use head-space coordinates so the hairline does not crawl when
        // the camera moves. Narrow locks break up the falloff at the temples.
        let temple=smoothstep(.012,.042,abs(p.x));
        let phase=dot(p,vec3f(640.,-210.,370.))+id.x*27.;
        let locks=.55*sin(phase)+.30*sin(phase*2.7)+.15*sin(phase*6.3);
        let silver=clamp(grey+grey*(1.-grey)*(.75*temple+.50*locks),0.,1.);
        hair=mix(base_hair,vec3f(.72,.71,.69),silver)*(.96+.12*locks);
        if style==0u {
            let recession=smoothstep(38.,76.,years)*smoothstep(.20,.82,id.x);
            let edge=.066-recession*(.059+.009*temple)-p.z+.003*locks;
            density=mix(1.,smoothstep(-.003,.005,edge),smoothstep(0.,.14,recession));
        }
        if style==0u || style==2u || (style>=4u && v.mat!=23u && v.mat!=21u) {
            let front=smoothstep(.013,.044,p.z);
            let edge=p.y-select(.963,.966,style==0u)+.014*temple+.002*locks;
            density*=mix(1.,smoothstep(-.006,.010,edge),front);
            // Feather the sideburn into the hair above the ear.
            let sideburn=(1.-smoothstep(.927,.959,p.y))*temple*smoothstep(.003,.029,p.z);
            density*=1.-sideburn*(.58+.22*locks);
        }
        if density<.04 {discard;}
    }
    let wardrobe=v.appearance & 511u;
    var alpha=1.;
    var color=v.color;
    var specular=0.;
    var gloss=32.;
    switch v.mat {
    case 3u: {color*=mix(0.71,1.,smoothstep(0.012,0.020,p.y));}
    case 4u: {color=skin;}
    case 11u: {

        let face=artifact_sample(tile,v.uv);
        let tex=face.rgb;
        let sheen=clamp(2.*face.a-1.,0.,1.);
        specular=0.045+0.15*sheen;
        gloss=18.+46.*sheen;

        color=mix(skin,clamp(skin*tex/cheeks[tile],vec3<f32>(0.),vec3<f32>(1.)),smoothstep(0.862,0.895,p.y));
        if style>=4u {
            let cover=smoothstep(.924,.975,p.y+.40*abs(p.x));
            color*=1.-cover*select(.26,.46,style==4u);
        }
        // Subtle orbital shadows and smile folds on the shared face tile.
        let age=smoothstep(32.,80.,years)*smoothstep(0.034,0.054,p.z);
        let x=abs(p.x);
        let orbit=length((vec2<f32>(x,p.y)-vec2<f32>(0.018,0.918))/vec2<f32>(0.014,0.005));
        let fold=abs(x-0.010-0.46*(0.904-p.y));
        let cheek=(1.-smoothstep(0.0004,0.0025,fold))*(1.-smoothstep(0.005,0.016,abs(p.y-0.894)));
        color*=1.-age*(0.20*(1.-smoothstep(0.,1.,orbit))+0.18*cheek);
    }
    case 12u,14u: {
        var outfit=wardrobe & 3u;
        if v.mat==14u && outfit>0u {outfit=1u;}
        color*=artifact_sample(6u,v.uv)[outfit];
        if v.mat==12u {
            // Rolled edges and contact shadow, measured along each pattern.
            let edge=v.disc.x;
            let seam=select(.235,.19,outfit==1u);
            let band=1.-smoothstep(seam-.045,seam+.045,edge);
            let stitch=1.-smoothstep(.012,.06,abs(edge-seam));
            let thread=select(vec3f(.71,.70,.69),vec3f(.82,.83,.80),outfit==1u);
            let underarm=smoothstep(.067,.119,abs(p.x))*(1.-smoothstep(.11,.17,abs(p.x)))
                *(1.-smoothstep(.0,.089,abs(p.y-.728)));
            let collar=1.-smoothstep(.034,.083,length(vec2f(p.x,p.y-.847)));
            color*=mix(vec3f(1.),thread,band)*(1.-.19*stitch-.23*underarm-.19*collar);
            // Keep the fabric grain attached to the cut pattern.
            let fibre=fract(52.982*fract(dot(floor(v.uv*1536.),vec2f(.06711,.00584))));
            let weave=vec4f(.084,.112,.14,.084)[(v.appearance>>24u)&3u];
            color*=1.+weave*(fibre-.5);
        }
        let print=wardrobe>>2u;
        let chest=vec2<f32>(p.x/0.19+0.5,(0.738-p.y)/0.14+0.5);
        if v.mat==12u && print!=0u && p.z>0.02 && all(chest>vec2<f32>(0.)) && all(chest<vec2<f32>(1.)) {
            var glyph=print-91u;
            var local=chest;
            if print<=100u {
                let number=print-1u;
                glyph=select(number/10u,number%10u,chest.x>=0.5);
                local.x=fract(2.*chest.x);
            }
            let uv=(vec2<f32>(f32(glyph%4u),f32(glyph/4u))+local)*0.25;
            let ink=select(0.88,0.14,dot(v.color,vec3<f32>(0.3,0.6,0.1))>0.58);
            color=mix(color,vec3<f32>(ink),0.89*artifact_sample(6u,uv).a);
        }
    }
    case 13u,20u,21u,22u: {
        let tile=select(7u,v.mat-20u+3u,v.mat>=20u);
        let strand=artifact_sample(tile,v.uv);
        if strand.a*density<0.43 {discard;}
        let brow=mix(mix(vec3<f32>(0.09,0.065,0.05),vec3<f32>(0.47,0.36,0.26),f32(hair_bits>>12u)/5.),skin,0.20);
        // Use the same source highlights as the fitted player grooms. In
        // particular the light bob texture must retain a dark selected tint.
        let highlights=array<f32,5>(45.,222.,27.,1.,24.);
        let luma=dot(strand.rgb,vec3<f32>(0.3,0.5,0.2));
        let fibre=0.22+0.72*sqrt(min(1.1,luma*(255./highlights[tile-3u])));
        color=select(hair,mix(brow,vec3<f32>(0.62),0.6*grey*grey),v.mat==13u)*fibre;
        if v.mat>=20u {
            // Let scalp colour show through the thin band next to the roots.
            color=mix(skin*.86,color,smoothstep(.28,.92,density));
        }
    }
    case 6u: {
        let iris=length(v.uv);
        let rim=1.-smoothstep(0.53,0.60,iris);
        let stroma=mix(vec3<f32>(0.26,0.16,0.095),vec3<f32>(0.29,0.34,0.27),id.z);
        color=mix(vec3<f32>(0.69,0.66,0.63),mix(stroma,stroma*0.44,smoothstep(0.43,0.56,iris)),rim);
        color=mix(vec3<f32>(0.027,0.024,0.021),color,smoothstep(0.18,0.24,iris));
        color*=1.-0.52*smoothstep(-0.15,0.55,v.uv.y);
        // The small corneal catchlight follows the light and view, while
        // the iris moves underneath it. Preserve it at portrait resolution.
        specular=0.95; gloss=95.;
        if camera.game.x==0. {
            let reflection_axis=normalize(eye_dir+vec3f(-.24,.32,.91));
            color+=vec3f(.70)*pow(max(0.,dot(n,reflection_axis)),320.);
        }
    }
    case 7u: {color=hair;}
    case 23u: {
        color=hair*v.uv.x;
        if style>=4u {color=mix(color,vec3f(dot(color,vec3f(.33))),.49);}
        alpha=density*v.uv.y*(1.-smoothstep(0.32,1.,abs(v.disc.x)));
    }
    default: {}
    }
    let sun=select(normalize(vec3<f32>(-0.65,0.85,0.5)),camera.sun.xyz,camera.game.x>0.);
    var sun_glint=0.;
    var lamp_glint=0.;
    if specular>0. {
        sun_glint=specular*pow(max(dot(n,normalize(eye_dir+sun)),0.),gloss)*max(dot(n,sun),0.);
        let lamp=v.direction_sun.xyz;
        lamp_glint=specular*pow(max(dot(n,normalize(eye_dir+lamp)),0.),gloss)*max(dot(n,lamp),0.);
    }
    var reflection=vec3f(0.);
    let exposure=select(1.,v.disc.y,v.mat==23u);
    if v.mat>=20u {
        let t=v.color*inverseSqrt(max(dot(v.color,v.color),1e-8));
        let sheen=density*select(.65,1.,v.mat==23u)*select(1.,.58,style==2u || style==4u || style==5u);
        reflection=exposure*sheen*hair_reflection(t,n,eye_dir,sun,color*color);
        if style>=4u && v.mat==23u {
            // Light scattered from the outer layer of tightly curled fibres.
            let sky=max(0.,.32+.42*n.y+.54*dot(n,sun));
            let rim=pow(1.-clamp(dot(n,eye_dir),0.,1.),2.);
            reflection+=exposure*sky*(.052+.095*rim)*select(.87,1.,style==4u);
            color*=sqrt(exposure);
        }
    }
    if camera.game.x>0. {
        let direct=camera.sun_color.rgb*camera.game.w*v.direction_sun.w*max(dot(n,camera.sun.xyz),0.);
        // Wrapped diffuse retains opposing lamps when their first moments cancel.
        let local=v.lamps*max(0.,0.25+0.75*dot(n,v.direction_sun.xyz));
        let irradiance=camera.game.z*(0.5+0.25*n.y)+direct+local;
        return vec4<f32>(pow(max(color,vec3<f32>(0.)),vec3<f32>(2.2))*irradiance/3.14159+
            ((sun_glint+reflection)*camera.sun_color.rgb*camera.game.w*v.direction_sun.w+lamp_glint*v.lamps)/3.14159,alpha);
    }
    let light=0.68+0.33*max(dot(n,sun),0.)+0.07*n.y;
    return vec4<f32>(clamp(color*light+sun_glint+reflection,vec3<f32>(0.),vec3<f32>(1.)),alpha);
}

@fragment fn fs_review(v:V)->@location(0) vec4<f32> {
    return human_color(v,normalize(cross(camera.right.xyz,camera.up.xyz)));
}

// How many pixels tall somebody is.
fn tall_px(a:Actor)->f32 {return a.size_phase.y*camera.settings.y/max((camera.vp*vec4f(a.pos_yaw.xyz,1.)).w,1e-3);}
// A shadow is at least this many pixels long and wide, and as much fainter as
// that makes it larger. So a crowd is as dark from afar as from nearby. It is
// all as far away: anything that comes with size comes for thousands at once
// when a camera zooms in.
const SHADOW_PX=2.;
// The ground under a shadow may be drawn this many pixels too high: far away a
// street is a coarser mesh. That hid the shadows of whole squares until a
// camera zoomed in.
const GROUND_PX=2.;
// How much to stretch something this long, `w` metres ahead, to that size.
fn to_pixels(span:vec3f,ray:vec3f,w:f32)->f32 {
    return max(1.,SHADOW_PX*w/max(length(span-ray*dot(span,ray))*camera.settings.y,1e-6));
}
// A soft shadow on the ground away from the sun, and a dark spot under the
// feet that stays in the shade: a crowd is too large for the sun's maps.
struct G { @builtin(position) pos:vec4<f32>, @location(0) at:vec2f, @location(1) @interpolate(flat) shape:vec4f, @location(2) world:vec3f }
@vertex fn ground_shadow(@builtin(vertex_index) k:u32,@builtin(instance_index) idx:u32)->G {
    let seat=draw_ids[idx];
    let a=actor(seat.index&0xffffffu);
    let pose=poses[u32(camera.game.y)+2u*(seat.index&0xffffffu)];
    let h=a.size_phase.y;
    let up=vec3f(pose.x.y,pose.y.y,pose.z.y)/h;
    // Where the head's shadow falls, seen from the feet.
    let sun=camera.sun.xyz;
    let top=h*up;
    var to=top.xz-sun.xz*(top.y/max(sun.y,.22));
    let far=max(length(to),.01);
    let way=select(vec2f(1.,0.),to/far,far>.02);
    let wide=.17*h;
    let c=vec2f(f32(k&1u)*2.-1.,f32(k>>1u)*2.-1.);
    let along=mix(-1.6*wide,far+wide,c.x*.5+.5);
    let across=c.y*1.6*wide;
    let long=far+2.6*wide;
    let middle=.5*long-1.6*wide;
    let ray=normalize(a.pos_yaw.xyz-view.cam.xyz);
    let w=max((camera.vp*vec4f(a.pos_yaw.xyz,1.)).w,1e-3);
    let longer=to_pixels(vec3f(way.x,0.,way.y)*long,ray,w);
    let wider=to_pixels(vec3f(-way.y,0.,way.x)*3.2*wide,ray,w);
    let q=a.pos_yaw.xz+way*(middle+(along-middle)*longer)+vec2f(-way.y,way.x)*across*wider;
    var o:G;
    o.world=vec3f(q.x,a.pos_yaw.y-(1.-clamp(up.y,0.,1.))*.11*h+.035,q.y);
    // Nearer along the line of sight: the same place on screen, over such ground.
    let sight=o.world-view.cam.xyz;
    let nearer=GROUND_PX*w/camera.settings.y/max(abs(sight.y),.1*length(sight));
    o.pos=camera.vp*vec4f(o.world-sight*min(nearer,.2),1.);
    o.at=vec2f(along,across)/wide;
    o.shape=vec4f(far/wide,unpack4x8snorm(seat.direction_sun).w,camera.game.w*max(sun.y,0.)/max(camera.game.w*max(sun.y,0.)+camera.game.z,1.),1./(longer*wider));
    return o;
}
@fragment fn fs_shadow(v:G)->@location(0) vec4<f32> {
    let along=v.at.x/max(v.shape.x,.01);
    // Legs, shoulders, head.
    let wide=.62+.38*smoothstep(.1,.55,along)-.45*smoothstep(.80,.9,along);
    let d=length(vec2f(v.at.x-clamp(v.at.x,0.,v.shape.x-.4),v.at.y));
    let sunless=(1.-smoothstep(wide-.38,wide+.22,d))*max(v.shape.y,0.)*v.shape.z;
    let under=.42*(1.-smoothstep(.2,1.5,length(v.at)));
    let ray=v.world-view.cam.xyz;
    let range=length(ray);
    let clear=apply_distance_fog(vec3f(1.),range,ray/max(range,1e-6))-apply_distance_fog(vec3f(0.),range,ray/max(range,1e-6));
    return vec4f(0.,0.,0.,max(sunless,under)*v.shape.w*clamp(clear.g,0.,1.)*select(1.,0.,camera.warm>0.));
}

@fragment fn fs_match(v:V)->@location(0) vec4<f32> {
    if camera.game.x==2. {
        let radiance=human_color(v,normalize(cross(camera.right.xyz,camera.up.xyz))).rgb;
        let exposed=max(radiance*camera.right.w,vec3f(0.));
        return vec4f(exposed/(1.+exposed),1.);
    }
    let ray = v.world - view.cam.xyz;
    if camera.warm>0. {
        // Bare skin is warmest, clothes less so, shoes and hair little.
        let bare=v.mat==4u || v.mat==6u || v.mat==11u || v.mat==13u;
        let cool=v.mat==3u || v.mat==7u || v.mat>=20u;
        let facing=.72+.28*max(0.,dot(normalize(v.n),-normalize(ray)));
        return vec4f(vec3f(camera.warm*select(select(.38,.26,cool),1.,bare)*facing),human_color(v,normalize(-ray)).a);
    }
    let shaded = human_color(v,normalize(-ray));
    let d = length(ray);
    return vec4<f32>(apply_distance_fog(shaded.rgb, d, ray / max(d, 1e-6)), shaded.a);
}

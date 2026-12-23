// A strip has ten pairs of edges. Duplicate the first and last vertex
// to connect adjacent ribbons with zero-area triangles, without indices.
const FIBRE_VERTICES=22u;
fn strip_edge(vid:u32)->u32 {return clamp(vid%FIBRE_VERTICES,1u,20u)-1u;}
fn strip_side(vid:u32)->f32 {return select(-1.,1.,strip_edge(vid)%2u==1u);}
fn strip_point(vid:u32)->u32 {return strip_edge(vid)/2u;}
// One periodic fitted field is shared by every head with the same cut.
struct GuideSample { xy:u32, z:u32, d0:u32, d1:u32, d2:u32, d3:u32 }
@group(0) @binding(8) var<storage,read> guides:array<GuideSample>;
fn guide_point(style:u32, col:u32, row:u32, w:vec4<f32>)->vec3<f32> {
    let v=guides[style*1024u+(col%64u)*16u+row];
    return vec3<f32>(0.,.9,0.)+.25*vec3<f32>(unpack2x16snorm(v.xy),unpack2x16snorm(v.z).x)
        +.055*(unpack4x8snorm(v.d0).xyz*w.x+unpack4x8snorm(v.d1).xyz*w.y
               +unpack4x8snorm(v.d2).xyz*w.z+unpack4x8snorm(v.d3).xyz*w.w);
}
fn groom_surface(style:u32, a:f32, h:f32, w:vec4<f32>)->vec3<f32> {
    let x=fract(a)*64.; let col=u32(x);
    let y=clamp(h,0.,.99999)*15.; let row=u32(y);
    let low=mix(guide_point(style,col,row,w),guide_point(style,col+1u,row,w),fract(x));
    let high=mix(guide_point(style,col,row+1u,w),guide_point(style,col+1u,row+1u,w),fract(x));
    return mix(low,high,fract(y));
}
fn strand_hash(id:u32)->f32 {
    var v=(id^(id>>16u))*0x7feb352du;
    v=(v^(v>>15u))*0x846ca68bu;
    return f32((v^(v>>16u))>>8u)/16777216.;
}
struct Fibre { p:vec3<f32>, normal:vec3<f32>, across:vec3<f32>, tangent:vec3<f32>, tint:f32, side:f32, radius:f32, exposure:f32 }
// Interpolate neighbouring locks and their inner/outer guide layers first.
// A Hermite segment then supplies both the curve and its shading tangent.
fn bob_control(c:u32, u:f32, depth:f32, row:u32, weights:vec4<f32>)->vec3<f32> {
    let outer=mix(guide_point(1u,c,row,weights),guide_point(1u,c+1u,row,weights),u);
    let inner=mix(guide_point(1u,c,row+8u,weights),guide_point(1u,c+1u,row+8u,weights),u);
    return mix(outer,inner,depth);
}
fn bob_fibre(id:u32, t:f32, side:f32, seed:u32, weights:vec4<f32>, clock:f32)->Fibre {
    let salt=seed+151u*id;
    let panel=(id%2u)*32u;
    let angle=fract(.618033989*f32(id/2u)+strand_hash(seed));
    // A lock shares its bend and pigment. Neighbouring fine hairs approach
    // its centre towards the tip, leaving both dense locks and open space.
    let cell=u32(angle*47.);
    let lock=seed+cell*177u+panel*137u;
    let r=strand_hash(lock+71u);
    let centre=(f32(cell)+.23+.54*r)/47.;
    let a=f32(panel)+mix(angle,centre,t*t*(.48+.35*r))*30.999;
    let c=u32(a); let u=fract(a);
    let depth=pow(strand_hash(salt+1u),1.6);
    let length=.82+.10*strand_hash(lock+6u)+.08*strand_hash(salt+2u);
    let v=t*length*7.; let row=min(u32(v),6u); let f=v-f32(row);
    let p0=bob_control(c,u,depth,row-min(row,1u),weights);
    let p1=bob_control(c,u,depth,row,weights);
    let p2=bob_control(c,u,depth,row+1u,weights);
    let p3=bob_control(c,u,depth,min(row+2u,7u),weights);
    let b=.5*(p2-p0); let e=.5*(p3-p1);
    let curve_a=b+e-2.*(p2-p1); let curve_b=3.*(p2-p1)-2.*b-e;
    var p=((curve_a*f+curve_b)*f+b)*f+p1;
    let tangent=normalize((3.*curve_a*f+2.*curve_b)*f+b);
    let n=normalize(vec3<f32>(p.x,1.2*(p.y-.942),p.z-.002));
    let cross_axis=cross(tangent,n);
    let across=cross_axis*inverseSqrt(max(dot(cross_axis,cross_axis),1e-9));
    let phase=strand_hash(salt+4u)*6.283185;
    let fly=smoothstep(.91,1.,strand_hash(salt+14u));
    let roll=7.*t+2.*sin(.58*a)+.8*phase;
    let bend=6.5*t+6.283185*r;
    p+=n*(.0022*t*sin(bend)+.0010*t*sin(roll)+fly*.0065*t*t);
    p+=across*.0036*t*sin(bend+.7);
    p+=across*(fly*.0045*t*sin(6.*t+phase)+.0015*t*sin(roll));
    p+=across*(.00065*t*sin(5.*t+phase)+.00135*t*t*sin(clock*2.2+6.283185*a/64.));
    let radius=mix(.00009,.00020,strand_hash(salt+3u))*(1.-.92*t*t);
    let shade=(.68+.58*strand_hash(lock+8u))*(1.-.28*depth);
    return Fibre(p,n,across,tangent,shade*mix(.65,1.30,strand_hash(salt+5u)),side,radius,1.);
}
// Rooted coils fill a slightly irregular dome. The spring displacement
// is shared by neighbouring curls and vanishes at the scalp.
fn afro_fibre(id:u32,t:f32,side:f32,seed:u32,clock:f32)->Fibre {
    let salt=seed+151u*id;
    let group=(id%1536u)/6u;
    let key=seed+group*193u;
    let a=6.283185*fract(.618034*f32(group)+strand_hash(seed));
    let across=vec3f(cos(a),0.,-sin(a));
    let y=mix(1.,-.79+1.02*smoothstep(.05,.81,cos(a)),strand_hash(key+1u));
    let axis=vec3f(sin(a),0.,cos(a))*sqrt(1.-y*y)+vec3f(0.,y,0.);
    let up=cross(axis,across);
    let angle=6.283185*strand_hash(salt+2u);
    let dir=normalize(axis+.16*(cos(angle)*across+sin(angle)*up));
    let curl=angle+12.7*t;
    let ring=cos(curl)*across+sin(curl)*up;
    let size=.94+.15*strand_hash(seed+9u);
    let reach=size*(.87+.19*strand_hash(key+3u)+.09*strand_hash(salt+4u)+.046*sin(6.*a+9.*y));
    let phase=clock*5.2+dir.x+1.3*y+.55*strand_hash(key+5u);
    let spring=smoothstep(.1,.8,t)*vec3f(.003*sin(phase),.004*cos(phase*1.17),.002*sin(phase+.7));
    // Short spiral sections lie across the surface above a dense undercoat.
    let outer=id>=1536u;
    let layer=select(sin(t*2.48),.50+.18*sin(2.9*t)+.39*strand_hash(salt+12u),outer);
    let span=mix(vec3f(.042,.046,.052),vec3f(.097,.097,.101)*reach,layer);
    let p=vec3f(0.,.943,-.005)+span*dir+ring*(.002+.004*t)+spring
        +select(vec3f(0.),(.5-t)*.021*up+.004*sin(curl)*dir,outer);
    let tangent=normalize(1.7*cos(t*2.48)*dir+cos(curl)*up-sin(curl)*across);
    let shade=.74+.56*strand_hash(salt+4u);
    let exposure=.15+.85*smoothstep(.51,1.01,reach*layer);
    return Fibre(p,normalize(dir+.87*ring),across,tangent,shade,side,select(.00140,.00115,outer)*(1.-.55*layer*layer)*(1.-.74*t*t*t),exposure);
}

// The first five segments turn over the crown. After that gravity
// dominates. All fibres of a loc follow the same moving centreline.
fn long_fibre(id:u32,t:f32,side:f32,seed:u32,clock:f32,locs:bool)->Fibre {
    let salt=seed+151u*id;
    let lock=id%48u;
    let key=select(salt,seed+lock*167u,locs);
    let sign_x=select(-1.,1.,id%2u==0u);
    let u=select(fract(.618034*f32(id/2u)+strand_hash(seed)),(f32(lock/2u)+.5)/24.,locs);
    let front=select(.68,.42+.14*strand_hash(key+18u),locs);
    let a=sign_x*mix(front,3.14159,u);
    let radial=vec3f(sin(a),0.,cos(a));
    let across=vec3f(cos(a),0.,-sin(a));
    let depth=strand_hash(key+1u);
    let r=.054+.010*depth+select(0.,.011*depth,locs);
    let start=select(0.,.68*strand_hash(key+15u),locs);
    let bend=mix(start,1.570796,min(t*1.8,1.));
    let fall=max(0.,(9.*t-5.)*.25);
    let lift=vec3f(0.,1.,0.);
    let n=sin(bend)*radial+cos(bend)*lift;
    let tangent=cos(bend)*radial-sin(bend)*lift;
    let part=vec3f(.009*(strand_hash(seed)-.5),0.,.056*cos(3.14159*u));
    let drop=mix(.14,.19,strand_hash(seed+29u))*mix(select(.91,.53,locs),1.,strand_hash(key+2u));
    var p=vec3f(0.,.933,0.)+part*(1.-sin(bend))
        +sin(bend)*radial*vec3f(r,0.,r+.013)+lift*((.064+.009*depth+.003*sin(2.*bend))*cos(bend)-drop*fall);
    // Anchor to the skull along the part. Front roots sit below the crown.
    let front_root=pow(abs(cos(3.14159*u)),4.);
    let hairline=vec3f(part.x+.031*sin(start)*sign_x,.999-.026*front_root-.017*start,part.z);
    p.y-=.022*front_root*cos(bend);
    p=mix(hairline,p,smoothstep(0.,.22,t));
    p.z+=.006*smoothstep(.78,1.,cos(3.14159*u))*(1.-smoothstep(.15,.55,t));
    // Split around the shoulder rather than continuing through the chest.
    p.z+=smoothstep(.02,.84,fall)*mix(-.037,.041,smoothstep(-.25,.25,cos(a)));
    let phase=6.283185*strand_hash(key+6u);
    if locs {
        p+=n*(.003*sin(12.*t+phase)*t+.003*sin(3.14*t));
        p.y+=.007*fall*(strand_hash(salt+21u)-.5);
        p+=across*.004*sin(9.*t+phase);
        p+=across*fall*(.012*sin(clock*1.55+phase-.65*fall)+.006*sin(5.*t+phase));
        let twist=6.283185*strand_hash(salt+8u)+7.*t;
        let ring=cos(twist)*across+sin(twist)*n;
        let width=(.0026+.0015*strand_hash(key+7u))*(1.-.35*pow(t,18.))*(1.+.11*sin(t*24.+phase));
        let core=id%1536u<48u;
        p+=ring*select(width*(.62+.72*strand_hash(salt+4u)+.14*sin(23.*t+twist)),0.,core);
        let shade=(.88+.67*strand_hash(key+9u))*(.75+.39*strand_hash(salt+3u));
        return Fibre(p,select(ring,n,core),across,tangent,shade,side,select(.00035,width,core),.42+.58*depth);
    }
    let wind=2.8*clock-2.1*fall+.65*radial.x;
    p.x+=fall*fall*(.018*sin(wind)+.0023*sin(6.1*clock-4.*fall+phase));
    p+=across*fall*.002*sin(phase);
    p+=n*(.002*sin(6.*u+fall)*fall+.006*smoothstep(.95,1.,strand_hash(salt+17u))*sin(3.14159*t));
    let shade=(.62+.69*strand_hash(salt+4u))*(.69+.31*depth);
    return Fibre(p,n,across,tangent,shade,side,.00051*(1.-.94*pow(t,6.)),.48+.52*depth);
}
// Loose waves. The first four segments sweep out from the part. The
// remaining five follow a lock, with shorter layers around the cheekbones.
// Each prefix of the strand IDs covers both sides and the back for LOD.
fn waves_fibre(id:u32,t:f32,side:f32,seed:u32,clock:f32)->Fibre {
    let salt=seed+151u*id;
    let sx=select(-1.,1.,id%2u==0u);
    let u=fract(.618034*f32(id/2u)+strand_hash(seed));
    let cell=u32(u*23.);
    let key=seed+197u*cell+53u*(id%2u);
    let curl=strand_hash(key+1u);
    let depth=strand_hash(salt+2u);
    let fly=smoothstep(.94,1.,strand_hash(salt+3u));
    // Distribute segment boundaries over the round of the crown so the
    // ten-point strips do not all hinge along the same contour.
    let jitter=strand_hash(salt+17u)-.5;
    let v=t+.119*jitter*smoothstep(0.,.11,t)*(1.-smoothstep(.76,1.,t));
    let turn=.42+.069*(curl-.5);
    let bend=1.570796*min(v/turn,1.);
    let fall=max(0.,(v-turn)/(1.-turn));
    let centre=(f32(cell)+.2+.6*curl)/23.;
    let a=sx*mix(.74,3.14159,mix(u,centre,.50*smoothstep(.22,1.,v)));
    let around=vec3f(cos(a),0.,-sin(a));
    let radial=vec3f(sin(a),0.,cos(a));
    let up=vec3f(0.,1.,0.);
    let n=sin(bend)*radial+cos(bend)*up;
    let tangent=cos(bend)*radial-sin(bend)*up;
    let part=.021*(strand_hash(seed+9u)-.5);
    let front=1.-smoothstep(.0,.28,u);
    let line=vec3f(part+sx*.008*depth,.996-.034*front-.03*smoothstep(.7,1.,u),
                   .058*cos(3.14159*u)+.003*front);
    let r=.052+.010*depth+.002*curl;
    let sweep=sin(2.*bend);
    var p=vec3f(0.,.933,0.)+sin(bend)*radial*vec3f(r,0.,r+.013)
        +vec3f(line.x,0.,line.z)*(1.-sin(bend))
        +up*((line.y-.933+.005*depth)*cos(bend)+(.002+.006*front)*sweep);
    // Close the hairline from part to temple. Irregular short roots sit
    // on the brow, then lift away to leave the eyes clear.
    p.z+=front*(.003*sweep+.0015*jitter);
    p.y+=front*(.006*jitter-.003*depth)*cos(bend);
    // Let the locks divide over the shoulder. The very few directly above
    // it end at the collar, the others flow in front or down the back.
    let flank=smoothstep(-.05,.18,radial.z);
    let collar=4.*flank*(1.-flank);
    let frame=1.-smoothstep(.0,.13,u);
    let drop=mix(.202,.231,strand_hash(seed+7u))-.045*frame
        -.043*strand_hash(key+4u)-.022*strand_hash(salt+5u);
    p.y-=fall*mix(drop,.078,collar);
    let drape=smoothstep(-.08,.72,fall);
    let z=mix(min(p.z-.017,-.082),max(p.z+.024,.073),flank);
    p.z=mix(p.z,z,drape);
    // Adjacent hairs share phase and bend. Change the shading tangent
    // with the wave so highlights turn with the locks.
    let phase=6.9*fall+5.1*u+4.7*curl+sx;
    let size=mix(.004,.009,strand_hash(key+6u));
    let wave=sin(phase)*radial+.67*cos(phase)*around;
    let slope=cos(phase)*radial-.67*sin(phase)*around;
    let loose=smoothstep(.27,.72,v);
    p+=size*loose*wave;
    p+=n*(.001*sweep+.004*fly*sin(3.14159*v));
    p+=around*(.002*sin(6.283185*depth+5.*v)*v);
    p.x+=.004*fall*fall*sin(2.1*clock-2.*fall+1.4*radial.x);
    let axis=normalize(tangent+slope*(size*6.9*loose/max(.09,drop)));
    let tint=(.77+.52*strand_hash(key+7u))*(.78+.49*strand_hash(salt+8u));
    let radius=.00048*(1.-.91*pow(t,5.))*(1.-.45*fly);
    return Fibre(p,n,around,axis,tint,side,radius,.52+.48*depth);
}
fn grow_strand(vid:u32,style:u32,seed:u32,weights:vec4<f32>,clock:f32)->Fibre {
    let id=vid/FIBRE_VERTICES;
    let side=strip_side(vid);
    let t=f32(strip_point(vid))/9.;
    if style==4u {return afro_fibre(id,t,side,seed,clock);}
    if style==7u {return waves_fibre(id,t,side,seed,clock);}
    if style>=5u {return long_fibre(id,t,side,seed,clock,style==5u);}
    if style==1u {return bob_fibre(id,t,side,seed,weights,clock);}
    // Neighbours share a comb direction, with independent emergence and tips.
    let key=(id/5u)*149u+seed; let salt=id*151u+seed;
    let a0=fract(.618033989*f32(id/5u)+strand_hash(seed))+.009*(strand_hash(salt+37u)-.5);
    let start=.36+.59*strand_hash(key+2u)+.05*strand_hash(salt+11u);
    let loose=strand_hash(salt+8u);
    let end=max(-.022-.06*loose,start-(.24+.69*strand_hash(key+1u)+.15*strand_hash(salt+13u)));
    let h=mix(start,end,t);
    let sweep=strand_hash(seed+118u);
    let dir=sin(6.283185*a0+1.05+.5*sweep)+.62*sweep;
    let curl=6.283185*((1.7+.7*loose)*t+strand_hash(key+9u));
    let a=a0+t*dir*select(.116,.033,style==2u)+.006*t*(loose-.5)
        +select(0.,.013*sin(curl),style==2u);
    let theta=(a-.5)*6.283185;
    let radial=vec3<f32>(sin(theta),0.,cos(theta));
    let across=vec3<f32>(cos(theta),0.,-sin(theta));
    let normal=normalize(radial+vec3<f32>(0.,.08+2.4*max(h,0.)*max(h,0.),0.));
    var p=groom_surface(style,a,h,weights);
    let wave=sin(clock*2.7+f32(seed%157u)*.05+theta);
    // Shape the silhouette in locks, with a sparse layer of escaping tips.
    let lift=strand_hash(key+83u);
    let fly=smoothstep(.92,1.,loose);
    let arch=sin(3.14159*t)*(.001+.0035*lift*lift);
    p+=normal*(.0002+arch+(.0016*loose+.004*fly)*t*t
              +select(0.,.0019*t*cos(curl),style==2u));
    p+=across*(.0016*wave*t*t+.0013*sin(4.*t+theta)*t);
    p.y+=min(h,0.)*.075;
    // Fade tips as they enter the brow/eye opening. The fitted side hair
    // can still grow well below the jaw, where lateral clearance is ample.
    let clearance=max(p.y-.942,max(abs(p.x)-.041,.021-p.z));
    let radius=mix(.00014,.00027,strand_hash(salt+5u))*(1.-.90*t*t)*smoothstep(0.,.010,clearance);
    let tangent=normalize(cross(across,normal)+(.42*dir+select(0.,.65*cos(curl),style==2u))*across);
    let lock_shade=mix(.72,1.17,strand_hash(key+3u));
    let shade=lock_shade*mix(.72,1.20,strand_hash(salt+6u))*mix(.74,1.10,t);
    return Fibre(p,normal,across,tangent,shade,side,radius,1.);
}

// Two shifted longitudinal lobes: a tight surface reflection and a broader
// return through pigmented fibres. Inputs and output use linear light.
fn hair_reflection(t:vec3f, n:vec3f, eye:vec3f, light_dir:vec3f, pigment:vec3f)->vec3f {
    let h=eye+light_dir;
    let along=dot(t,h)*inverseSqrt(max(dot(h,h),1e-6));
    let offset=vec2f(along+0.075,along-0.18);
    let lobe=pow(max(vec2f(0.),1.-offset*offset),vec2f(52.,15.));
    let rim=1.-clamp(dot(n,eye),0.,1.);
    let facing=clamp(0.28+0.72*dot(n,light_dir),0.,1.);
    let back=max(0.,-dot(eye,light_dir))*rim*rim;
    // The second lobe has been through the hair: next to nothing of it comes
    // back out of a black one, or black brows turn grey in the sun.
    return facing*(vec3f(0.044*lobe.x)+0.16*lobe.y*pow(max(pigment,vec3f(1e-4)),vec3f(.85)))
        +back*(0.014+0.16*sqrt(pigment));
}

struct Seat {
    // position, yaw
    pos_yaw: vec4<f32>,
    // scale, phase, tempo, hop amplitude
    params: vec4<f32>,
    // body first cluster, count; arms first cluster, count (or a walk: crowd_walk.wgsl)
    meshes: vec4<u32>,
    // shoulder width relative to the height, helmet + sign radius (0 for ordinary seats), a walk x2
    shape: vec4<f32>,
};
// Distances are fractions of standing height. Keep the CPU seat sampler in
// humans/standing.rs in sync for players who start among the spectators.
struct CheerJump { height:f32, compression:f32, tuck:f32, arm_swing:f32 }
// The jump at t seconds after takeoff; `settled` is when the knees are straight again.
fn jump_at(t:f32,flight:f32,settled:f32,strength:f32)->CheerJump {
    let peak=0.32*strength;
    let arc=clamp(t/flight,0.,1.);
    let air=4.*arc*(1.-arc);
    let load=smoothstep(-0.24,-0.10,t)*(1.-smoothstep(-0.10,0.,t));
    let landing=smoothstep(0.,0.09,t-flight)*(1.-smoothstep(0.09,settled,t-flight));
    let reach=smoothstep(-0.10,0.09,t)*(1.-smoothstep(0.28*flight,flight+0.16,t));
    return CheerJump(peak*air,strength*(0.16*load+0.21*landing),
        0.085*strength*air*air,strength*(0.60*load-2.4*reach));
}
// Everyone jumps at their own tempo. With music (`beat`: beats so far,
// seconds per beat, how much of the dance there is 0..1) they jump every
// other beat instead and land on it, half the crowd on the beats between.
fn cheer_jump(params:vec4<f32>,time:f32,mood:vec2<f32>,stride:f32,beat:vec4<f32>)->CheerJump {
    let energy=smoothstep(0.05,0.90,mood.x);
    let still=(1.-mood.y)*(1.-stride);
    let cheer=params.w*(0.55+0.45*energy)+0.07*energy;
    let dance=clamp(beat.z,0.,1.);
    let own=cheer*still*(1.-dance);
    let period=mix(2.0,1.14,params.z);
    let free=jump_at(fract(time/period+params.y)*period-0.24,
        max(0.05,sqrt(8.*0.32*own*params.x/9.81)),0.30,own);
    if dance<=0. { return free; }
    let bounce=(cheer+0.05)*still*dance;
    let cycle=2.*max(beat.y,0.25);
    let flight=clamp(sqrt(8.*0.32*bounce*params.x/9.81),0.05,cycle-0.36);
    let side=floor(fract(params.y*13.7)*2.);
    let late=(fract(params.y*29.3)-0.5)*0.07;
    let t=fract((beat.x+side)*0.5+(flight-late+0.24)/cycle)*cycle-0.24;
    let on=jump_at(t,flight,min(0.30,cycle-0.24-flight),bounce);
    return CheerJump(free.height+on.height,free.compression+on.compression,free.tuck+on.tuck,free.arm_swing+on.arm_swing);
}

// Joint response shared by live and baked trees. Reach includes planting
// scale in metres. The joint phase and travelling wind phase are in radians.
fn branch_angle(reach: f32, max_angle: f32, phase: f32, local: f32, strength: f32) -> f32 {
    // growth_angle maps stiffness to a maximum bend of 0.6*(1-stiffness).
    // Long branches swing more slowly. Whole cycles in 120 seconds keep
    // the loop seamless and even the shortest flexible twigs below 1 Hz.
    let flex = clamp(max_angle / 0.6, 0.0, 1.0);
    let cycles = clamp(floor((18.0 + 48.0 * flex) / sqrt(max(reach, 0.10)) + 0.5), 7.0, 96.0);
    let response = mix(sin(9.0 * local), sin(cycles * local + phase), 0.32 + 0.4 * flex);
    // A moderate breeze gains about 50% more travel. This curve increases
    // monotonically from zero to one, keeping the cooked full-wind bounds.
    let drive = strength * (1.0 + 0.75 * (1.0 - strength));
    return max_angle * drive * response;
}

// The cell mesher places flat, solid fronts at z = 0.5 m. Water, the
// exposed sides, cave walls and parallax scenery sit behind that plane.
// Mark the two depths so the paper finish follows even a freshly dug hole.
fn game_lighting(s: LightingSample) -> StyledLight {
    if s.kind < 1 || s.kind > 6 { return StyledLight(s.radiance, 0u); }
    let front = abs(s.position.z - 0.5) < 0.002 && s.normal.z > 0.9;
    return StyledLight(s.radiance, select(2u, 1u, front));
}

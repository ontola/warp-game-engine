# Procedural buildings in Luau

Use `kit/building` with a [finished floor plan](kit.md#kitfootprint) in world
XZ metres. Build static geometry in `init`. The elevations below are in metres
along +Y. The Y coordinates of endpoints are ignored.

```lua
local F = require("kit/footprint")
local B = require("kit/building")
local v = vector.create

local function init()
    local plan = F.finish(F.add(F.new(), F.rect(0, 0, 8, 6), "hall"))
    state.house = B.new()
    B.level(state.house, plan, 0, 3)
    B.slab(plan, 0, 0.2, {color = "#bd9e75"})
    for _, edge in plan.edges do
        if edge.normal.z > 0.99 then
            B.opening(edge, 0, 3, 0.2, nil, 1.4, 0, 2.2)
        else
            B.wall(edge.a, edge.b, 0, 3, 0.2)
        end
    end
    B.steps(v(0, 0, 4.5), v(0, 0, 3), -0.6, 0, 1.6)
end

return {init = init}
```

## Geometry

Options are copied. The defaults are `tag = "city"` and `solid = true`.
The kit sets the transform. Boxes accept ordinary [entity options](warp-cli.md)
such as `color` and `surface`.

- `B.wall(a, b, base, height, depth, opts)` returns one box ID. Its
  centreline follows the edge from `a` to `b`, with half the depth on each side.
- `B.opening(edge, base, height, depth, offset, width, sill, head, opts)`
  returns the wall IDs around a clear opening. Measure the centre offset
  from `edge.a`, or pass `nil` to centre it. Measure the sill and head from
  `base`. A sill of zero makes a doorway.
- `B.steps(a, b, bottom, top, width, opts)` returns one box ID per tread
  in ascending order. The first tread starts at `a` one rise above `bottom`.
  The last ends at `b` flush with `top`. The maximum rise is `opts.riser`
  (default 0.15). To climb, use `controller.walker(body, {step_height = 0.18})`.
  Leave headroom for the walker and its full step height.
- `B.slab(plan, top, thickness, opts)` returns all IDs for a floor or roof
  whose upper surface is at `top`. Keep the full list for removal. A
  rectangular cell uses one box at its actual yaw. Other cells share one
  visual mesh with `color`, `surface`, `roughness` and `metal` as material
  options. Create these slabs during `init` because `world.mesh` rebuilds
  the renderer.

Along sloping edges the kit fits invisible solid strips inside the plan.
This keeps stairwells and courtyards open. A ray near a sloping edge can
miss the narrow margin between a strip and the visible surface. Set
`contact_spacing` in metres (default 0.12) to trade accuracy for fewer
entities. Adjacent strips with matching boundaries share a box. For a
decorative slab, `solid = false` skips these contacts.

## Finding a room

`B.level(building, plan, base, height)` registers and returns a
`{plan, base, height}` record. Registration is independent of geometry.
Call `local level, zone = B.at(state.house, feet)` with a world-space feet
position. It selects the highest containing level whose base is at most
0.10 m above the feet and whose ceiling is above them. It returns two
`nil` values outside all levels. Cut stairwells from upper plans with
`F.cut` before calling `F.finish` so both collision and room lookup
respect the openings.

-- The roof is permanent city geometry. The landing slab, parapet and lift
-- headhouse belong in the same height index as the other landing surfaces.
local room = require("room")
local roof = {}
local v = vector.create
local STONE, METAL, TARMAC = "#e1d4ae", "#42626c", "#4b6260"
local PAD = 6

function roof.build(s,x,y,z,w,d,box,obstacle)
    -- The tail reaches 8.4 m to the east. Keep a clear strip along the
    -- back of the pad for the lift, outside the 6.2 m rotor sweep.
    w, d = math.max(w,19.5), math.max(d,26)
    room.slab(w,d,function(dx,dz,width,depth)
        obstacle(s,x+dx,y-.3,z+dz,width,.6,depth,STONE)
    end)
    local padZ = z+d/2-8.5
    box(x,y+.008,padZ,16,.016,16,TARMAC,PAD)
    for _,side in {-1,1} do
        local edgeX, edgeZ = x+side*(w/2-.12), z+side*(d/2-.12)
        obstacle(s,edgeX,y+.36,z,.24,.72,d,METAL)
        obstacle(s,x,y+.36,edgeZ,w-.48,.72,.24,METAL)
        for _,corner in {-1,1} do
            box(edgeX,y+.79,z+corner*(d/2-.12),.26,.14,.26,"#a1f0d6",nil,false,{emissive=.7})
        end
    end

    -- Keep the original beacon height. Facing the cabin broadside leaves
    -- a straight walk from the lift and an unobstructed departure camera.
    local shaftZ = z+room.shaftZ
    local doorZ = z+room.front
    obstacle(s,x,y+3.35,shaftZ,4.3,.3,3.9,STONE)
    obstacle(s,x,y+7.5,shaftZ,.55,8,.55,METAL)
    box(x,y+11.6,shaftZ,.6,.35,.6,"#ff805c",nil,false,{emissive=1.1})
    local leaves=room.liftDoors(function(dx,dy,dz,width,height,depth,look,solid)
        return box(x+dx,y+dy,z+dz,width,height,depth,look.color,look.surface,solid~=false,{emissive=look.emissive})
    end,3.2)
    local endZ = padZ-6.1
    for _,side in {-1,1} do
        box(x+side*1.1,y+.018,(doorZ+endZ)/2,.1,.012,endZ-doorZ,"#d8bf80")
    end
    return {door=v(x,y,doorZ), pos=v(x,y,padZ), yaw=math.pi/2, w=w, d=d, leaves=leaves}
end

return roof

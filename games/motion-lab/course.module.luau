-- Physical scale in metres. Drawing and footholds use the same slab heights.
local v = vector.create
local function box(x,y,z,dx,dy,dz,color)
	world.spawn("cube",{pos=v(x,y,z),size=v(dx,dy,dz),color=color,solid=false})
end

local function build()
	box(0,-0.38,0,500,0.7,500,"#b7b4ab")
	box(-60,-0.2,0,90,0.4,90,"#d4d0bf")
	for i=-4,4 do
		box(-60+i*10,0.001,0,0.025,0.002,90,"#938d7e")
		box(-60,0.001,i*10,90,0.002,0.025,"#938d7e")
	end
	-- Three testing lanes. A double border and metre marks make slipping visible.
	for n=1,3 do
		local x = n*32 + 48
		box(x,-0.12,0,28,0.24,52,"#d3d0c4")
		-- Matte panels separate the three lanes in the tracking camera.
		box(x-6.55,1.8,0,0.22,3.6,52,"#526472")
		for panel=-6,6 do
			box(x-6.42,1.97,panel*4,0.08,3.18,3.96,"#91a7ab")
			box(x-6.36,0.53,panel*4,0.045,0.075,3.96,"#c9d6d3")
			box(x-6.36,0.53,panel*4-1.42,0.05,0.08,0.64,"#f47935")
		end
		for side=-1,1,2 do
			box(x+side*3.1,0.002,0,0.074,0.004,19,"#305360")
			box(x+side*3.21,0.002,0,0.018,0.004,19,"#305360")
			for i=-9,9 do
				box(x+side*2.88,0.002,i,if i%5==0 then 0.35 else 0.15,0.004,0.038,"#305360")
			end
			for i=-2,2 do
				box(x+side*5,0.17,i*4,0.24,0.34,3.8,"#a4a69e")
				box(x+side*5,0.345,i*4,0.25,0.018,0.6,"#ff6929")
			end
		end
	end

	local slabs = {}
	local function slab(x,z,w,d,h,col)
		box(x,h*0.5,z,w,h,d,col)
		table.insert(slabs,{x=x,z=z,w=w/2,d=d/2,h=h})
	end
	-- Staggered rock shelves and a stepped bridge. Vary height across the body.
	local shades={"#828788","#acaba0","#929987","#777f82"}
	for i=-4,4 do
		for j=-1,1 do
			local layer = ((i+1)*7+j*3+i*j)%4
			slab(80+j*1.35,i*1.16,1.35,1.16,0.045+layer*0.057,shades[layer+1])
		end
	end
	for i=-4,4 do
		local h = 0.135*(5-math.abs(i))
		slab(112,i*1.05,4.52,1.05,h,if i%2==0 then "#8a989c" else "#a5b1b1")
		for s=-1,1,2 do box(112+s*2.07,h+0.002,i*1.05,0.17,0.004,0.92,"#ff6929") end
	end
	-- Pad face at z=4.24. Allow 0.44 m for the runner's extended stride.
	box(144,1,4.44,4,2,0.32,"#354955")
	for i=-3,3 do
		box(144+i*0.53,1.05,4.26,0.48,1.75,0.04,if i==0 then "#e16630" else "#607378")
	end
	for i=-4,4 do box(144,0.002,i,4.9,0.004,0.025,"#eeeeee") end
	return function(x,z)
		for _,s in slabs do
			if math.abs(x-s.x)<=s.w and math.abs(z-s.z)<=s.d then return s.h end
		end
		return 0
	end
end

return { build = build }

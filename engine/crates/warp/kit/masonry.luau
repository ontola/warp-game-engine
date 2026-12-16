-- Batch static detailing by material. No entity or collision box per leaf,
-- shutter slat, arch stone or roof tile.
local v=vector.create
local X,Y,Z=v(1,0,0),v(0,1,0),v(0,0,1)
local M={up=Y}
local parts,byLook,count,emit
local function reset() parts,byLook,count={},{},0 end
reset()

function M.flush()
	if count>0 then
		local id=assert(world.mesh(parts,{solid=false,tag="craft"}))
		reset()
		if emit then emit(id) end
	end
end

-- A removable facade can own several meshes if a batch fills up.
function M.begin(callback)
	assert(not emit,"finish the current masonry batch first")
	M.flush()
	emit=callback
end

function M.finish()
	M.flush()
	emit=nil
end

local function face(color,surface,a,b,c,d)
	local key=color..(surface or 0)
	local p=byLook[key]
	if count>=60000 or (not p and #parts==32) then M.flush(); p=nil end
	if not p then
		p={color=color,surface=surface,positions={},normals={},indices={},roughness=.83}
		byLook[key]=p
		table.insert(parts,p)
	end
	local normal=vector.normalize(vector.cross(b-a,c-a))
	local k=#p.positions
	for i,point in {a,b,c,d} do
		p.positions[k+i],p.normals[k+i]=point,normal
		count+=1
	end
	local ids=p.indices
	local n=#ids
	ids[n+1],ids[n+2],ids[n+3]=k+1,k+2,k+3
	if d then ids[n+4],ids[n+5],ids[n+6]=k+1,k+3,k+4 end
end
M.face=face

function M.box(at,x,y,z,color,surface)
	x,y,z=x*.5,y*.5,z*.5
	local function side(p,u,t)
		face(color,surface,p-u-t,p+u-t,p+u+t,p-u+t)
	end
	for _,s in {-1,1} do
		side(at+z*s,x*s,y)
		side(at+x*s,y*s,z)
		side(at+y*s,z*s,x)
	end
end

function M.block(at,w,h,d,color,surface)
	M.box(at,X*w,Y*h,Z*d,color,surface)
end

function M.beam(a,b,width,color)
	local axis=b-a
	local ref=if math.abs(axis.y)>.9*vector.magnitude(axis) then Z else Y
	local x=vector.normalize(vector.cross(ref,axis))
	local y=vector.normalize(vector.cross(axis,x))
	M.box((a+b)*.5,x*width,y*width,axis,color)
end

-- Turn a profile around the vertical axis, with optional pointed ends.
function M.turn(at,r,h,top,color,sides)
	local high=at+Y*h
	for i=1,sides do
		local a,b=(i-1)*math.pi*2/sides,i*math.pi*2/sides
		local p,q=v(math.cos(a),0,math.sin(a)),v(math.cos(b),0,math.sin(b))
		if top>0 then
			face(color,nil,at+p*r,high+p*top,high+q*top,at+q*r)
			face(color,nil,high,high+q*top,high+p*top)
		else
			face(color,nil,at+p*r,high,at+q*r)
		end
	end
end

local leaves={"#42632c","#779044","#637e3d","#93a24b"}
function M.foliage(p,size,i,bloom)
	local r=size
	local axis=v(math.sin(i*2.4),0,math.cos(i*2.4))
	local a=axis*r
	local b=vector.cross(Y,axis)*r*.72
	local tip=p+Y*r
	for _,s in {-1,1} do
		face(leaves[1+i%4],nil,p-s*a,tip,p+s*b)
		face(leaves[1+(i+1)%4],nil,p+s*b,tip,p+s*a)
	end
	if bloom then M.block(tip,r*.64,r*.54,r*.52,bloom) end
end

function M.pot(at,size)
	M.turn(at,.21*size,.44*size,.32*size,"#b45937",10)
	M.turn(at+Y*.4*size,.345*size,.08*size,.35*size,"#dc8752",10)
	for i=1,10 do
		local dir=v(math.cos(i*2.4),.15+.09*math.sin(i*3),math.sin(i*2.4))
		M.foliage(at+(Y*.48+dir*.24)*size,.18*size,i,if i%3==0 then "#ef6552" else "#ffbd4c")
	end
end

function M.cypress(at,h)
	M.turn(at,.085*h,.27*h,.04*h,"#574435",7)
	for i=0,5 do
		local p=at+v(math.cos(i*4.3)*.035,.13+.113*i,math.sin(i*4.3)*.035)*h
		local r=h*(.123-.008*i)
		local color=({"#253f31","#33533a","#476342"})[1+i%3]
		M.turn(p,r*.66,h*.085,r,color,9)
		M.turn(p+Y*h*.085,r,h*.235,0,color,9)
	end
end

-- The span between spring points remains completely open.
function M.arch(at,right,out,r,depth)
	for i=1,15 do
		local a,b=(i-1)*math.pi/15+.006,i*math.pi/15-.006
		local function point(t,radius)
			return at+(right*math.cos(t)+Y*math.sin(t))*radius
		end
		local outer=r+(if i==8 then .36 else .235)
		local d=out*depth
		local p,q,u,w=point(a,r),point(a,outer),point(b,outer),point(b,r)
		local color=if i%3==0 then "#d7b698" else "#f2dbaf"
		face(color,nil,p,q,u,w)
		face(color,nil,w-d,u-d,q-d,p-d)
		face(color,nil,q,q-d,u-d,u)
		face(color,nil,p,w,w-d,p-d)
		face(color,nil,p,p-d,q-d,q)
		face(color,nil,u,u-d,w-d,w)
	end
end

return M

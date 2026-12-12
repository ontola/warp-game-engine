-- Work in the player's viewport, scaled to the height of a 720p sheet.
-- A handful of skewed cuts and registration marks make the layering visible
-- even when the scenery behind a piece is moving.
local M = {}
local shadow = { .14,.07,.07,.44 }
local edge, kraft, ivory, ink = "#533430", "#af7347", "#fff0cb", "#432b2b"
local box, circle, turn = hud.box, hud.circle, hud.tilt

local function pin(x,y,u)
	circle(x,y+u,4.2*u,edge)
	circle(x,y,3.8*u,"#e2a649")
	circle(x-u,y-u,1.9*u,"#ffe7a0")
	turn(x,y,-37)
	box(x-2.6*u,y-.62*u,5.2*u,1.3*u,edge)
	turn()
end

-- Irregular backing, exposed flutes, chipped top edge and scotch tape.
function M.sheet(x,y,w,h,stock,u)
	box(x+3*u,y+5*u,w,h,shadow)
	box(x-u,y+2*u,w+2*u,h+u,edge)
	box(x-u,y+u,w+2*u,h+u,kraft)
	box(x,y,w,h,stock)
	box(x+2*u,y,w*.66,1.4*u,ivory)
	for i=1,7 do
		local t=i/8
		turn(x+w*t,y,-3+(i%3)*3)
		box(x+w*t-w/15,y-(i%3)*u,w/8,5*u,stock)
		box(x+w*t-w/18,y+h-4*u,w/9,(4+i%2)*u,stock)
		turn()
	end
	if h>52*u then
		for i=1,21 do
			local px,py=x+w*((i*41)%73)/74,y+h*((i*11)%23)/24
			box(px,py,(2+i%8)*u,u,{.43,.2,.11,.08})
		end
		for _,side in {-1,1} do
			local tx=x+w*.5+side*(w*.5-17*u)
			turn(tx,y,side*23)
			box(tx-22*u,y-4*u,44*u,12*u,{.96,.79,.53,.80})
			box(tx-17*u,y-2*u,28*u,1.5*u,{1,.96,.78,.70})
			turn()
		end
	end
end

-- Two lobes folded over a diamond. Turn over each half separately as the
-- Keeper loses health. On a hit the damaged hearts briefly jump on the cord.
local function heart(x,y,u,fill)
	local left = if fill>0 then "#f1574b" else "#70514c"
	local right = if fill>.5 then "#bf3336" else "#533b3a"
	turn(x,y,45)
	box(x-8.8*u,y-7*u,18*u,18*u,edge)
	box(x-8.8*u,y-8.8*u,17.6*u,17.6*u,ivory)
	box(x-7.5*u,y-7.5*u,15*u,15*u,right)
	turn()
	for _,side in {-1,1} do
		local px=x+side*5.7*u
		circle(px,y-3*u,8.35*u,edge)
		circle(px,y-4*u,8.12*u,ivory)
		circle(px,y-4*u,6.65*u,if side==-1 then left else right)
	end
	turn(x,y,45)
	box(x-6.7*u,y-6.7*u,13.4*u,13.4*u,right)
	turn()
	for i=0,4 do
		local w=(10-i*2)*u
		box(x-w,y+(i*2-1)*u,w+u,2.1*u,left)
	end
	box(x-u,y-6*u,1.5*u,14*u,if fill>0 then "#ff8670" else "#937669")
	turn(x-7*u,y-7*u,-29)
	box(x-9*u,y-8*u,5*u,2.2*u,if fill>0 then "#ffb59a" else "#977c67")
	turn()
end

function M.hearts(k,x,y,u)
	for i=1,5 do
		local hp=(k.hp-(i-1)*20)/20
		local hurt=if hp<1 then math.max(0,k.hurt_t or 0) else 0
		heart(x+(i*30-12)*u,y+(16+i%2*2-10*hurt)*u,u,hp)
	end
end

function M.vitals(k,x,y,u,multi)
	M.hearts(k,x,y,u)
	-- A folded sky-blue ribbon held shut by a brass clasp.
	local mx,my=x+10*u,y+39*u
	local fill=math.clamp(k.mana/100,0,1)
	turn(mx,my,-1.3)
	box(mx,my,137*u,12*u,edge)
	box(mx,my-u,136*u,10*u,ivory)
	box(mx,my+.5*u,134*u,7*u,"#544655")
	if fill>0 then
		box(mx,my+.5*u,134*u*fill,7*u,"#3697b5")
		box(mx,my+.5*u,134*u*fill,2.3*u,"#8adce3")
		for i=1,6 do
			local p=i*19*u
			if p<134*u*fill then box(mx+p,my+u,1.4*u,6.5*u,"#256385") end
		end
	end
	turn()
	turn(mx,my+4*u,45)
	box(mx-6*u,my-2*u,12*u,12*u,edge)
	box(mx-6*u,my-3*u,11*u,11*u,"#f1bd52")
	box(mx-4*u,my-u,7*u,7*u,"#477aa8")
	box(mx-3*u,my,3*u,3*u,"#d1fcff")
	turn()
	if multi then
		box(x+4*u,y+56*u,6*u,14*u,k.color)
		hud.text(k.name,x+15*u,y+52*u,{size=16*u,color=ivory,outline=2*u,outline_color=ink,width=160*u})
	end
end

-- The sun or moon is a small hanging prop with a two-part baggage label.
function M.location(name,hour,night,right,y,u)
	local time=string.format("%02d:%02d",math.floor(hour),math.floor((hour%1)*6)*10)
	local cx,cy=right-19*u,y+17*u
	local tw=math.max(65*u,hud.measure(name,18*u)+19*u)
	local x=right-33*u-tw
	turn(cx,cy,3)
	box(x+tw-61*u,y+26*u,57*u,25*u,shadow)
	box(x+tw-63*u,y+23*u,57*u,25*u,edge)
	hud.text(time,x+tw-62*u,y+28*u,{size=15*u,color=ivory,align="center",width=55*u})
	turn()
	turn(cx,cy,-2)
	box(x+2*u,y+3*u,tw,25*u,edge)
	box(x,y,tw+5*u,25*u,"#efcf94")
	box(x,y,tw*.70,2*u,ivory)
	hud.text(name,x+8*u,y+u,{size=18*u,color=ink,width=tw-9*u})
	turn()
	box(cx-u,y-14*u,2*u,22*u,edge)
	if night then
		circle(cx,cy+2*u,17*u,edge)
		circle(cx,cy,16*u,"#464767")
		circle(cx,cy,12*u,ivory)
		circle(cx+4*u,cy-4*u,10*u,"#464767")
		circle(cx+5*u,cy-4*u,2*u,"#ffcf74")
	else
		for i=0,3 do
			turn(cx,cy,i*45+8)
			box(cx-2*u,cy-21*u,4*u,42*u,edge)
			box(cx-1.6*u,cy-20*u,3.2*u,39*u,"#ffc558")
		end
		turn()
		circle(cx,cy+2*u,16*u,edge)
		circle(cx,cy,15*u,"#ee9537")
		circle(cx-u,cy-u,12.5*u,"#ffcf63")
		circle(cx-6*u,cy-5*u,3.1*u,"#ffea99")
	end
end

function M.marquee(name,ratio,phase,cx,top,y,u)
	local w=math.max(237*u,hud.measure(name,19*u)+85*u)
	local x=cx-w*.5
	for _,side in {-1,1} do
		local px=cx+side*(w*.5-18*u)
		box(px-u,top,2.8*u,y-top+11*u,ink)
		box(px-u,top,1.4*u,y-top+11*u,"#eed199")
	end
	-- The two cords share a single cut board.
	M.sheet(x,y,w,43*u,"#efd298",u)
	for i=1,7 do
		local dx=x+w*(i*.126)
		turn(dx,y,(-1)^i*16)
		box(dx,y+(if i%2==0 then 3 else 20)*u,(2+i)*u,1.3*u,{.62,.31,.16,.17})
	end
	turn()
	-- Printed lettering and a torn strip of lacquer-red paper.
	hud.text(name,x+27*u,y+2*u,{width=w-54*u,size=19*u,align="center",color=ink})
	local track=w-31*u
	box(x+16*u,y+28*u,track,10*u,edge)
	local red=if phase==2 then "#ea6634" else "#c13a37"
	if ratio>0 then
		local length=track*math.min(1,ratio)
		box(x+16*u,y+28*u,length,7.8*u,red)
		box(x+16*u,y+28*u,length,1.5*u,"#f38c63")
		for i=1,9 do
			local px=x+16*u+track*i/10
			turn(px,y+32*u,14)
			box(px,y+28*u,1.5*u,9*u,edge)
		end
		turn()
	end
	pin(x+16*u,y+12*u,u)
	pin(x+w-16*u,y+10*u,u)
	if phase then
		local px,py=x+w-3*u,y+27*u
		circle(px,py+2*u,14*u,edge)
		circle(px,py,14*u,"#fcdb8c")
		circle(px,py,11.8*u,red)
		hud.text(if phase==2 then "II" else "I",px-11*u,py-10*u,{size=16*u,width=22*u,color=ivory,align="center"})
	end
	return y+52*u
end

-- Each item is a loose ticket with a bit of tape over the upper edge.
function M.ticket(cx,cy,u,on,i,stock)
	local w,h=46*u,50*u
	local x,y=cx-w*.5,cy-h*.5
	turn(cx,cy,if on then -5 else (i*13)%11-5)
	box(x+3*u,y+5*u,w,h,shadow)
	box(x-u,y+u,w+2*u,h+2*u,edge)
	box(x-u,y-u,w+2*u,h+2*u,if on then "#ffce62" else kraft)
	box(x,y,w,h,stock)
	box(x,y,w*.81,1.5*u,ivory)
	box(x,y+h-2*u,w,2*u,if on then "#ce5535" else "#b98757")
	box(x+2*u,y+3*u,2*u,h*.56,{1,.96,.81,.45})
	box(x+w-6*u,y+h*.61,4*u,1.4*u,"#bd8455")
	box(x+w-8*u,y+h*.64,6*u,1.2*u,"#bd8455")
	turn()
	turn(cx,y,if on then 4 else (i*17)%19-9)
	box(cx-10*u,y-3*u,20*u,8*u,if on then "#b7382c" else "#ceb47e")
	box(cx-8*u,y-u,14*u,1.3*u,if on then "#f38960" else "#f2dbab")
	turn()
end

return M

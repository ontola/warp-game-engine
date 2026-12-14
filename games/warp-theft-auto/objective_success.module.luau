-- Capture the completed objective before its marker and instructions change.
-- The whole crew shares the events. Each view draws them at its own scale.
local success = {}
local duration = 1.3

function success.mark(progress,label)
	if not label or label=="" then return end
	local notices = progress.success or {}
	progress.success = notices
	-- Rapid checkpoints can overlap. Bound the stack for small viewports.
	table.insert(notices,1,{label=label,at=game.time()})
	if #notices>3 then table.remove(notices) end
end

function success.tick(progress)
	local notices = progress and progress.success
	if not notices then return end
	local now = game.time()
	while #notices>0 and now-notices[#notices].at>=duration do table.remove(notices) end
	if #notices==0 or progress.status=="failed" then progress.success=nil end
end

-- Trace the two strokes instead of relying on the font having a check glyph.
local function check(x,y,s,age,alpha)
	local mint = {.40,.97,.77,alpha}
	local ink = {.05,.16,.17,alpha}
	local pop = math.sin(math.pi*math.min(1,age/.27))
	hud.circle(x,y,(10+2*pop)*s,mint)
	local a = math.min(1,age/.08)*4*s
	local b = math.clamp((age-.08)/.14,0,1)*8*s
	local x0,y0 = x-6*s,y
	-- Older playtest hosts expose circles but no general HUD polygons.
	if not hud.polygon then
		for i=0,math.floor(a/s) do hud.circle(x0+i*s,y0+i*s,1.4*s,ink) end
		for i=1,math.floor(b/s) do hud.circle(x0+a+i*s,y0+a-i*s,1.4*s,ink) end
		return
	end
	if a>0 then
		hud.polygon({x0-s,y0+s, x0+s,y0-s, x0+a+s,y0+a-s, x0+a-s,y0+a+s},ink)
	end
	if b>0 then
		local x1,y1 = x0+a,y0+a
		hud.polygon({x1-s,y1-s, x1+b-s,y1-b-s, x1+b+s,y1-b+s, x1+s,y1+s},ink)
	end
end

function success.draw(progress,left,top,width,s)
	if not progress or not progress.success then return 0 end
	local now = game.time()
	for i,event in progress.success do
		local age = now-event.at
		local alpha = math.clamp((duration-age)/.29,0,1)
		local y = top+((i-1)*35+4)*s
		local x = left+12*s*math.max(0,1-age/.17)^2
		local size = 16*s
		local textWidth = hud.measure(event.label,size)
		local w = math.min(width-12*s,textWidth+47*s)
		size *= math.min(1,(w-47*s)/textWidth)
		hud.box(x,y,w,31*s,{.045,.16,.16,.95*alpha})
		hud.box(x,y,3*s,31*s,{.40,.97,.77,alpha})
		check(x+19*s,y+15.5*s,s,age,alpha)
		hud.text(event.label,x+36*s,y+(31*s-size)/2,{size=size,color={.86,1,.91,alpha}})
	end
	return #progress.success*35*s
end

return success

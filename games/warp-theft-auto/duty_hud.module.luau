-- The dispatch card doubles as the shared case log. Scale to the seat.
local patrol = {}
local arrestShot = require("arrest_shot")
local navy,pink,blue,cream="#101e30f5","#ff91af","#78e1ed","#fffae9"

local function line(label,x,y,w,font,color)
	local size=math.min(font,font*w/math.max(1,hud.measure(label,font)))
	hud.text(label,x,y,{size=size,color=color})
end

local function brief(job,p,goal)
	if job.custody then return "Under arrest","Being taken to the Commissioner." end
	if job.wanted then return "Internal Affairs","Patrol is pursuing unit "..(403+job.wanted).."." end
	if job.pause>0 then
		if job.leaveUntil and game.time()<job.leaveUntil then
			return "Two days later","Full pay. Clean record. Same parking spot."
		end
		if job.nextCase=="air" then return "Robbery cleared","The accomplices are heading for the docks." end
		if job.nextCase=="beat" then return "Backup has the suspects","Report to the sidewalk. Bring the ticket book." end
		return "Beat complete","More case notes at the station."
	end
	if job.shift=="watch" then
		if job.call then return job.call.label,if job.call.suspect then "Find the pink marker and make an arrest."
			elseif job.call.park then "Ticket the marked car." else "Follow for 4 seconds or confiscate the car." end
		if p.atStation then return "Port Meridian Police","Read the case notes or head out on patrol." end
		return "On patrol","Listen for calls. Return to HQ for a new case."
	end
	if job.shift=="beat" then
		local count=math.min(2,job.patrolArrests)
		local title="Patrol   "..count.."/2 suspects   "..math.min(1,job.patrolTickets).."/1 fine"
		if goal and goal.kind=="meter" then return title,"Walk up to the marked car and ticket it." end
		if goal and goal.kind=="traffic" then return title,"Follow for 4 seconds or confiscate the car." end
		if goal then return title,goal.name.." reported. Arrest on foot." end
		return title,"Look for pink dots on the street map."
	end
	local title=if job.shift=="bank" then "Bank robbery" else "Air support   /   Dock crew"
	if goal and goal.kind=="heli" then return title,"Get to the marked Apache. Follow the red wagon." end
	if p.mode=="walk" and job.shift=="bank" then
		if p.atStation then return title,"Your cruiser is outside the south entrance." end
		return title,if game.time()-job.issued<6 then "Glaze, put the donut down. Get in the car!" else "Take a car. Stay close to the red wagon."
	end
	local chase=job.chase
	if chase.progress>=1 then return title,"Pulling over. Backup is on the way." end
	if chase.tracking then return title,"Stay with the red wagon until it pulls over." end
	return title,if p.mode=="fly" then "Keep the red wagon in sight. Fly within 42 m." else "Keep the red wagon in sight. Get within 22 m."
end

function patrol.draw(job,seat,goal,x,y,w,s)
	local title,hint=brief(job,seat,goal)
	local log=job.ledger
	local h=103*s
	hud.box(x,y,w,h,navy,7*s)
	local cx,cy=x+22*s,y+19*s
	hud.circle(cx,cy,12*s,"#c07c4a")
	hud.circle(cx,cy-s,11*s,pink)
	hud.circle(cx,cy,4.2*s,navy)
	for i=0,5 do
		hud.box(cx+(math.cos(i*1.04)*7.5-1)*s,cy+(math.sin(i*1.04)*7.5-2)*s,2.4*s,3*s,if i%2==0 then cream else blue)
	end
	line("DONUT PATROL   /   "..(403+seat.id).."     DAY "..log.days,x+43*s,y+9*s,w-55*s,15*s,pink)
	line(title,x+12*s,y+33*s,w-24*s,22*s,cream)
	line(if seat.radio and game.time()<seat.radioUntil then seat.radio else hint,x+12*s,y+60*s,w-24*s,16*s,blue)
	local stats=string.format("%d arrests     %d fines     %d complaints     %d donuts",log.busts,log.tickets,log.complaints,log.donuts)
	line(stats,x+12*s,y+81*s,w-24*s,13*s,"#b8cbd9")
	if job.chase then
		hud.box(x+6*s,y+h-2*s,w-12*s,3*s,"#355267")
		if job.chase.progress>0 then
			hud.box(x+6*s,y+h-2*s,(w-12*s)*job.chase.progress,3*s,if job.chase.tracking then blue else pink)
		end
	end
	return h
end

-- Draw a ten-point outline so every font and controller has the same stars.
local points={}
for i=0,9 do
	local angle=i*math.pi/5
	local r=if i%2==0 then 1 else .46
	table.insert(points,{math.sin(angle)*r,-math.cos(angle)*r})
end

function patrol.stars(level,right,top,s)
	local shape={}
	for i=1,5 do
		local cx=right-(12+(5-i)*25)*s
		local cy=top+13*s
		for _,radius in {13,10.5} do
			for j,p in points do
				shape[2*j-1],shape[2*j]=cx+p[1]*radius*s,cy+p[2]*radius*s
			end
			hud.polygon(shape,if radius==13 then "#0b1727f5" elseif i<=level then "#ffce55" else "#657285")
		end
	end
end

function patrol.custody(id,t,x,y,w,h,s)
	local line=arrestShot.subtitle(id,t)
	if line then
		local size=math.min(21*s,21*s*w*.88/math.max(1,hud.measure(line,21*s)))
		local dx=x+(w-hud.measure(line,size))/2
		local dy=y+h*.94
		hud.text(line,dx+s,dy+s,{size=size,color="#0a1120"})
		hud.text(line,dx,dy,{size=size,color=cream})
	end
	local fade=math.clamp((t-arrestShot.duration+1.25)/1.10,0,1)
	if fade<=0 then return end
	hud.box(x,y,w,h,{0,0,0,fade*fade*(3-2*fade)})
end

-- One short line of radio dialogue. No standing assignment card in play.
function patrol.radio(seat,job,x,y,w,h,s)
	local event=job.call
	local msg
	if seat.radio and game.time()<seat.radioUntil then msg=seat.radio
	elseif event and event.left>160 then msg="Dispatch   /   "..event.label
	elseif job.shift=="bank" and job.chase and game.time()-job.issued<3.8 then msg="Glaze, put the donut down. The bank's been hit!"
	elseif job.shift=="air" and job.chase and game.time()-job.issued<4.2 then msg="Dispatch   /   Take the Apache to the docks."
	elseif job.pause>0 and job.leaveUntil and game.time()<job.leaveUntil-1.6 then msg="Two days later. Same parking spot." end
	if not msg then return end
	local size=math.min(18*s,18*s*w*.66/math.max(1,hud.measure(msg,18*s)))
	local dx=x+(w-hud.measure(msg,size))/2
	local dy=y+h*.85
	hud.text(msg,dx+s,dy+s,{size=size,color="#0a1120"})
	hud.text(msg,dx,dy,{size=size,color=cream})
end

function patrol.report(seat,event,x,y,w,h,s,below)
	if seat.building then return end
	local c=seat.report
	local target=if event then event.pos elseif c and not c.dead and not c.bookedUntil and seat.mode=="walk" then c.pos else nil
	if not target then return end
	local distance=vector.magnitude(seat.pos-target)
	if distance>(if event then 90 else 22) then return end
	local px,py=hud.project(target+vector.create(0,2.2,0),seat.id)
	if not px or py<below+20*s or py>y+h-60*s or px<x+6*s or px>x+w-6*s then return end
	hud.circle(px,py,4*s,navy)
	hud.circle(px,py,2.6*s,pink)
end

return patrol

-- Civilian reports belong to one local officer. Combat scores include
-- suspects and unseen incidents and must never be treated as a case file.
local misconduct={}
local callTime=3
local dispatchTime=6

function misconduct.clear(p)
	p.pending,p.reportedInjuries,p.complaints,p.wanted=0,0,0,0
	p.callAt,p.dispatchAt=nil,nil
end

function misconduct.report(p,lethal,officerDown)
	if lethal then p.pending=(p.pending or 0)+1
	else p.reportedInjuries=(p.reportedInjuries or 0)+1 end
	if officerDown then
		p.callAt=nil
		p.dispatchAt=p.dispatchAt or game.time()+dispatchTime
		p.radio,p.radioUntil="Officer down. Backup requested.",game.time()+3
	elseif not (p.callAt or p.dispatchAt) then
		p.callAt=game.time()+callTime
		p.radio,p.radioUntil="A witness is calling the police.",p.callAt
	end
end

function misconduct.ready(p)
	-- A wrongful arrest comes with a complaint from the person booked.
	if not p.dispatchAt then
		if (p.complaints or 0)>0 or (p.callAt and game.time()>=p.callAt) then
			if p.callAt then
				p.radio,p.radioUntil="Report received. A unit is on the way.",game.time()+3
			end
			p.callAt=nil
			p.dispatchAt=game.time()+dispatchTime
		else return false end
	end
	local deaths=p.pending or 0
	local level=if deaths>0 then deaths+2 else 0
	p.wanted=math.min(5,level+(p.reportedInjuries or 0)*2+(p.complaints or 0))
	return p.wanted>0 and game.time()>=p.dispatchAt
end

return misconduct

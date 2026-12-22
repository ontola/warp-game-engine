-- Dispatch identifies people, not vehicles, actor slots or bystanders standing
-- beside a suspect. Keep this identity through the handoff to a ragdoll.
local calls=require("street_calls")
local success=require("objective_success")
local suspects={}
local BONUS=250

local function assignment(state,p)
	local job=state.job
	if not job.shift or not p or p.bookedUntil then return end
	if job.chase and job.chase.suspect==p then return "getaway" end
	if job.chase and job.chase.partner==p then return "partner" end
	local e=job.call
	if e and (e.suspect==p or e.driver==p) then return "call" end
	if p.offense then return "report" end
	for _,rival in state.combat.cast.people do
		if rival==p then return "rival" end
	end
end

function suspects.isTarget(state,p)
	return p~=nil and not p.dead and assignment(state,p)~=nil
end

-- Only player-attributed deaths reach this point. A resident may return to
-- the street later, so deduplicate against this death's retirement deadline.
function suspects.defeat(state,p)
	if not p or not p.dead or (p.rewardedDeath and p.rewardedDeath==p.shotUntil) then return false end
	local kind=assignment(state,p)
	if not kind then return false end
	p.rewardedDeath=p.shotUntil
	local job=state.job
	job.cash+=BONUS
	local reward="   +$"..BONUS.." BONUS"
	if kind=="getaway" then
		-- Duty closes the pursuit once, including its normal case transition.
		job.chase.caught,job.chase.defeated=true,"GETAWAY STOPPED"..reward
		return true
	end
	local label=if kind=="rival" then "RIVAL DOWN" else "SUSPECT STOPPED"
	if kind=="call" then
		label=string.upper(job.call.label).." CLOSED"
		job.ledger.calls+=1
		calls.stop(state)
	end
	job.ledger.solved+=1
	job.patrolArrests+=1
	success.mark(job,label..reward)
	sound.play("dispatch",{db=-8})
	return true
end

return suspects

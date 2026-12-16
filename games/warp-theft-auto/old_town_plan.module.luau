-- Survey in metres. The old road grid still supplies lot numbers and
-- spatial buckets, but the streets and property lines can cross either.
local plan = {}
local v = vector.create

function plan.quarter(ix,iz)
	if ix==0 then
		if iz==1 then return "market" elseif iz==2 then return "harbor" end
	elseif ix==1 then
		if iz==1 then return "craft" elseif iz==2 then return "hill" end
	end
end

-- Each row starts at a street inn. Its smaller properties face into the
-- lane. Columns are centre X/Z, type, yaw, width, depth and storeys.
-- The last house in each longer row occupies an old stretch of asphalt.
plan.rows = {
	harbor={
		{{16.7,152.6,1,0,11.8,11.6,2}, {18.9,139.5,2,-.33,10.4,8.2,1},
			{15.2,126,3,.29,10.8,8,2}, {28.1,114,3,.48,9.7,7.8,2}},
		{{39.3,152.1,1,0,12.1,11.6,3}, {40.4,138.6,3,.30,10.1,8.6,2},
			{38.2,125,3,-.25,10,8.5,3}, {55.3,144.8,3,-.46,10.6,8.3,1}},
	},
	craft={
		{{73.5,94.3,1,0,11.8,11.6,3}, {69.5,82,3,-.17,10.3,8.4,1},
			{70.8,69.6,3,.16,10.8,8,2}, {54.3,82,2,.34,9.3,8,2}},
		{{94,97.3,1,0,11.9,11.6,1}, {92.7,84,2,.38,10.8,8.7,2},
			{96.1,70.9,3,-.29,10.6,8.2,3}},
	},
	hill={
		{{72.3,152.2,1,0,12,11.6,2}, {72.2,138.3,2,.33,10.4,8.6,3},
			{75.3,124.5,3,.4,10.9,8.5,1}},
		{{94.8,151.5,1,0,11.8,11.6,3}, {94.9,136.7,3,.23,10.3,8.5,1},
			{95,123.9,3,-.32,10.9,8.5,2}, {84.4,111.7,3,-.37,9.8,8.2,2}},
	},
}

-- Curbs meet at the campanile. Outlying lanes wind around the old inns
-- and lead back to the coast, Exchange Clock and the market gate.
plan.lanes = {
	{{7.5,111},{16,112},{22,108},{28,104},{35,107.5},{41,110},{49,112},{56,112},
		{65,112},{73,115.5},{81,118.6},{89,117.7},{96,112.5},{104.5,111}},
	{{56,63.5},{56,70},{59,74.9},{61.8,82},{59.8,89.8},{55,99},{56,112},
		{54,122},{53,131},{47.9,140.6},{47.9,149.5},{55.5,156},{56,160.5}},
	{{80,63.5},{78.3,73},{80.5,82},{84.7,92},{83.4,100.8},{77,105.5},{66,110.8}},
	{{28.5,160.5},{27.6,152.5},{30,141},{26.8,131},{21,121},{16,112}},
	{{84.5,160.5},{83,151},{83.6,138},{86,127.5},{86.8,118}},
	{{41,110},{46.1,118.3},{47.4,127},{53,131},{60,133},{63.6,141},{63.3,152},{66,160.5}},
	{{7.5,89},{16,89},{25,88.8}},
	{{33.5,89},{45.2,89},{50,92},{59.8,89.8}},
	{{73,115.5},{66.5,122},{63.4,131.8},{60,133}},
}

-- Local residents circulate through the squares. Routes can have more
-- corners than the regular pavement circuits outside the historic centre.
local loops = {
	market={{28.8,103},{29.4,89},{45.9,89},{53,94},{51,109.8},{39,109.2}},
	harbor={{35.6,108},{46.8,118.5},{47.6,131},{31.2,132.1},{26.8,121},{36.5,117.8}},
	craft={{57.1,96},{62,85},{62.9,75.7},{78.4,75.7},{83.6,88.4},{83.7,100.5},{72.5,108.8},{58.3,106.4}},
	hill={{60.3,115.8},{72.6,115.1},{86.5,118.9},{84,132},{82.5,145.6},{87,158.7},{64.3,159.1},{63.3,143.5},{62.2,131}},
}

function plan.walk(name,y)
	local path={}
	for _,p in loops[name] do table.insert(path,v(p[1],y,p[2])) end
	return path
end

-- Map strokes follow the paving. Store both edges once for every view.
function plan.strokes()
	local strokes = {}
	local function segment(a,b)
		local d=vector.normalize(b-a)
		local right=v(-d.z,0,d.x)*1.44
		table.insert(strokes,{a-right,b-right,b+right,a+right})
	end
	for _,lane in plan.lanes do
		for i=2,#lane do
			local a,b=lane[i-1],lane[i]
			segment(v(a[1],0,a[2]),v(b[1],0,b[2]))
		end
	end
	segment(v(28,0,66.6),v(28,0,104))
	return strokes
end

return plan

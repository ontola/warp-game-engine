-- Printed cardstock for the Hearthkeepers. Hinges stay at the local
-- origin of every card; the keeper rig places and animates the assembled figure.
local Cut = require("lib/cut-paper")
local Hats = require("lib/hats")
local M = {}
local ink, stock, gold, straw = "#312934", "#bc8d63", "#efbd64", "#fff0bc"
local sets = {
	{ card="#f0b879", coat="#68538c", lit="#9073a2", shade="#423653", hat="#79578f", peak="#ad81b6", hem="#d4ab78" },
	{ card="#d99960", coat="#357e79", lit="#69a59a", shade="#294d54", hat="#3c8582", peak="#7cb6a1", hem="#ddbb81" },
	{ card="#f4c989", coat="#a64e58", lit="#cf7880", shade="#673d4f", hat="#ac555d", peak="#dc8990", hem="#e7b77d" },
	{ card="#e6a56c", coat="#3d5986", lit="#6486a5", shade="#293952", hat="#416394", peak="#80a1c5", hem="#cdb58a" },
}

local function paint(b,color,p,z,edge,metal)
	local idx=Cut.triangles(p)
	if edge then
		Cut.face(b,ink,p,idx,.008,-.020,z-.007,b.surface,false)
		Cut.face(b,stock,p,idx,.005,-.011,z-.004,b.surface,false)
	end
	Cut.face(b,color,p,idx,0,0,z,b.surface,metal)
end

local function oval(b,color,x,y,rx,ry,z,metal)
	local p={}
	-- A little octagonal stud still reads as round at play scale. Keep
	-- the full curve for the large eyes and spend the rest on headpieces.
	local n=if rx<.025 then 6 elseif rx<.08 then 8 else 14
	for i=0,n-1 do
		local a=i*math.pi*2/n
		local r=1+.022*math.sin(3.0*a+.7)
		table.insert(p,x+rx*math.cos(a)*r)
		table.insert(p,y+ry*math.sin(a)*r)
	end
	paint(b,color,p,z,false,metal)
end

local function star(b,x,y,r,z)
	local p={}
	for i=0,9 do
		local a=math.pi*(.48+i*.2)
		local radius=if i%2==0 then r else r*.42
		table.insert(p,x+math.cos(a)*radius)
		table.insert(p,y+math.sin(a)*radius)
	end
	paint(b,gold,p,z)
end

local function fastener(b,x,y,r,z)
	oval(b,"#473542",x+.006,y-.006,r,r,z,true)
	oval(b,gold,x,y,r*.84,r*.84,z+.0017,true)
	paint(b,"#79513c",{x-.54*r,y-.25*r,x+.41*r,y+.38*r,x+.53*r,y+.19*r,x-.42*r,y-.41*r},z+.0032,false,true)
	paint(b,straw,{x-.60*r,y+.24*r,x-.40*r,y+.59*r,x-.05*r,y+.66*r,x-.26*r,y+.44*r},z+.0045,false,true)
end

local function eye(b,x,y,rx,ry)
	oval(b,"#291f2b",x+.001,y-.003,rx+.012,ry+.011,.019)
	oval(b,"#fff2d6",x,y,rx,ry,.021)
	oval(b,"#392c35",x+rx*.31,y+ry*.01,rx*.47,ry*.64,.024)
	oval(b,"#fff4cf",x+rx*.19,y+ry*.27,rx*.17,ry*.16,.026)
end

local function head(b,c)
	-- A small ear, an asymmetric chin and a bead nose turn the face toward
	-- the wand; both eyes remain visible when the entire figure is mirrored.
	paint(b,"#ce8252",{-.405,.28,-.427,.35,-.398,.40,-.33,.41,-.24,.35,-.26,.24,-.34,.21},.008,true)
	paint(b,c.card,{-.366,.30,-.332,.435,-.246,.474,-.020,.484,.194,.461,.325,.396,.365,.286,.381,.220,.407,.181,.369,.135,.346,.065,.253,.010,.115,-.016,-.048,-.018,-.179,.014,-.287,.088},.010,true)
	paint(b,"#bf7949",{-.333,.254,-.282,.190,-.249,.108,-.120,.045,.100,.019,.223,.060,.123,.002,-.060,-.010,-.196,.038,-.293,.120},.014)
	-- Exposed cream fibre along the cut, with the russet fold under the chin.
	paint(b,"#ffde9a",{-.363,.303,-.327,.415,-.297,.448,-.328,.320,-.323,.254},.013)
	eye(b,-.080,.258,.115,.134)
	eye(b,.161,.267,.100,.118)
	paint(b,"#834431",{-.225,.373,-.183,.414,-.077,.426,-.049,.406,-.127,.406},.027)
	paint(b,"#834431",{.111,.399,.153,.421,.218,.411,.254,.378,.202,.394},.027)
	oval(b,"#ed7852",-.22,.157,.075,.04,.026)
	oval(b,"#e66b4b",.274,.155,.05,.03,.027)
	paint(b,"#cd6338",{.289,.246,.343,.256,.404,.214,.414,.182,.374,.163,.315,.174},.029)
	paint(b,"#ffd78a",{.342,.235,.367,.225,.384,.207,.359,.213},.030)
	paint(b,"#613237",{.007,.115,.075,.087,.156,.090,.219,.123,.193,.079,.114,.052,.045,.066},.027)
end

local function hat(b,c)
	-- The bent crown folds back on itself. The notched brim is a separate
	-- silhouette, its dark underside framing the eyes in three-quarter view.
	paint(b,c.hat,{-.474,.405,-.373,.548,-.339,.674,-.430,.803,-.528,.823,-.643,.766,-.616,.839,-.502,.899,-.363,.915,-.223,.873,-.137,.791,.043,.735,.151,.621,.221,.560,.331,.478,.360,.396},.031,true)
	paint(b,c.shade,{-.610,.823,-.472,.872,-.349,.873,-.244,.817,-.292,.783,-.393,.818,-.502,.807,-.631,.768},.032)
	paint(b,c.peak,{-.321,.864,-.189,.810,-.124,.752,.031,.700,.116,.592,.004,.654,-.169,.705},.0325)
	paint(b,c.shade,{-.354,.578,-.234,.593,-.061,.554,.123,.516,.241,.518,.316,.456,.125,.441,-.041,.450,-.274,.503,-.394,.501},.033)
	-- Hand-cut crescent and spattered gilt stars remain readable at game scale.
	paint(b,gold,{-.240,.765,-.281,.748,-.300,.707,-.291,.669,-.260,.641,-.215,.643,-.179,.668,-.168,.695,-.194,.681,-.224,.680,-.245,.699,-.252,.727},.034)
	star(b,-.090,.615,.042,.034)
	star(b,-.437,.852,.026,.034)
	paint(b,"#cf926c",{.051,.620,.140,.566,.174,.521,.092,.523,.027,.558},.034)
	for i=0,2 do local x=.056+i*.034;local y=.592-i*.022
		paint(b,straw,{x,y,x+.011,y+.011,x+.023,y-.013,x+.012,y-.020},.035)
	end
	paint(b,c.shade,{-.690,.511,-.539,.510,-.362,.527,-.169,.525,.035,.489,.262,.470,.407,.484,.563,.519,.670,.561,.640,.500,.504,.446,.306,.406,.102,.400,-.105,.427,-.324,.448,-.554,.437,-.682,.464},.036,true)
	paint(b,c.hat,{-.690,.511,-.562,.550,-.349,.558,-.107,.546,.082,.508,.254,.488,.424,.504,.605,.556,.680,.563,.624,.524,.456,.474,.261,.449,.039,.461,-.190,.492,-.420,.493,-.594,.480},.039)
	paint(b,c.peak,{-.603,.529,-.370,.545,-.166,.539,-.051,.516,-.281,.525,-.497,.519},.040)
end

local function body(b,c)
	paint(b,c.coat,{-.232,.375,-.119,.449,.102,.460,.232,.404,.307,.288,.280,.117,.340,-.078,.466,-.268,.376,-.275,.305,-.323,.119,-.288,-.012,-.309,-.181,-.286,-.334,-.323,-.462,-.260,-.351,-.084,-.302,.067,-.303,.249},.008,true)
	paint(b,c.shade,{-.256,.303,-.164,.331,-.131,.175,-.159,.006,-.074,-.262,-.197,-.264,-.327,-.303,-.434,-.253,-.285,-.168,-.226,.008},.012)
	paint(b,c.lit,{.067,.364,.152,.381,.230,.322,.200,.133,.250,-.139,.290,-.258,.186,-.234,.126,-.094,.088,.132},.012)
	paint(b,c.hem,{-.434,-.239,-.321,-.265,-.161,-.238,-.010,-.263,.127,-.243,.313,-.276,.419,-.236,.450,-.260,.305,-.305,.136,-.273,-.015,-.293,-.173,-.270,-.323,-.300},.016)
	paint(b,"#5f4340",{-.304,.014,-.089,-.002,.137,.011,.296,.056,.308,-.007,.100,-.057,-.122,-.067,-.308,-.053},.019)
	paint(b,gold,{.061,.019,.164,.028,.169,-.044,.067,-.055},.021)
	paint(b,"#684b43",{.083,.004,.145,.010,.147,-.028,.086,-.035},.022)
	paint(b,"#a76756",{-.269,-.090,-.147,-.082,-.117,-.194,-.249,-.210,-.285,-.162},.020)
	paint(b,c.hem,{-.276,-.092,-.198,-.080,-.145,-.079,-.144,-.099,-.221,-.111},.022)
	star(b,.292,-.175,.039,.023)
	-- The knot belongs to the collar so the free tail can fly independently.
	paint(b,"#bb504b",{-.268,.395,-.202,.460,.010,.427,.167,.444,.292,.416,.238,.348,.061,.302,-.125,.312,-.282,.353},.028,true)
	paint(b,"#ed9075",{-.246,.410,-.168,.424,.010,.390,.216,.397,.125,.368,-.044,.359,-.168,.384},.031)
	paint(b,"#9f4046",{-.231,.366,-.176,.298,-.081,.251,-.062,.314,-.134,.371},.033)
end

local function scarf(b)
	paint(b,"#c95350",{.026,.040,-.094,.094,-.230,.073,-.393,.129,-.550,.217,-.709,.234,-.837,.178,-.978,.189,-.884,.091,-.906,.022,-.772,.083,-.679,.089,-.580,.071,-.439,-.011,-.270,-.059,-.111,-.037},.011,true)
	paint(b,"#973f47",{-.085,-.009,-.244,-.022,-.408,.011,-.574,.096,-.705,.127,-.842,.105,-.762,.151,-.655,.162,-.524,.134,-.367,.058,-.197,.015},.015)
	paint(b,"#ed8871",{-.392,.105,-.540,.192,-.686,.208,-.787,.177,-.660,.180,-.554,.160},.017)
	paint(b,"#fac491",{-.839,.167,-.818,.173,-.805,.092,-.826,.087},.020)
	paint(b,"#fac491",{-.873,.163,-.852,.165,-.843,.092,-.863,.090},.020)
end

local function arm(b,c,far)
	local sleeve=if far then c.shade else c.coat
	paint(b,sleeve,{-.083,-.080,-.109,.021,-.074,.095,.006,.136,.096,.110,.204,.070,.305,.071,.366,.030,.352,-.071,.274,-.108,.114,-.115,.030,-.134},.008,true)
	paint(b,if far then c.coat else c.lit,{-.062,.072,-.009,.105,.068,.088,.184,.042,.254,.044,.229,.013,.105,.025},.013)
	paint(b,c.hem,{.257,.073,.313,.075,.335,-.068,.285,-.091,.262,-.023},.015)
	local glove=if far then "#aa7559" else "#e2a56f"
	paint(b,glove,{.315,.026,.350,.075,.399,.087,.406,.131,.438,.153,.472,.143,.484,.101,.485,.076,.532,.064,.558,.034,.563,-.016,.543,-.055,.474,-.079,.383,-.072,.331,-.040},.019,true)
	paint(b,if far then "#785344" else "#ad745a",{.424,.076,.467,.076,.495,.061,.485,.048,.449,.055,.420,.046},.022)
	fastener(b,0,0,if far then .060 else .071,.029)
end

local function boot(b,c,far)
	paint(b,if far then "#433b48" else "#564957",{-.105,.067,.033,.091,.119,.052,.131,-.090,.058,-.254,.102,-.377,.042,-.438,-.091,-.414,-.156,-.277,-.129,-.166,-.136,-.027},.008,true)
	paint(b,if far then c.shade else c.coat,{-.132,-.016,.120,.007,.123,-.079,-.128,-.113},.012)
	paint(b,if far then "#66504a" else "#8c5b4b",{-.149,-.248,-.011,-.272,.077,-.242,.115,-.292,.088,-.398,.129,-.441,.242,-.444,.307,-.407,.334,-.423,.321,-.499,.279,-.545,.177,-.573,-.031,-.563,-.169,-.534,-.158,-.437,-.170,-.363},.016,true)
	paint(b,"#493c40",{-.168,-.499,-.033,-.527,.159,-.538,.273,-.513,.319,-.472,.320,-.525,.275,-.565,.175,-.585,-.047,-.579,-.167,-.550},.021)
	paint(b,if far then "#9a7559" else "#ce976a",{-.165,-.294,-.038,-.320,.085,-.292,.091,-.327,-.035,-.357,-.163,-.332},.023)
	paint(b,"#ddab73",{.118,-.472,.227,-.468,.291,-.444,.254,-.476,.191,-.490},.024)
	fastener(b,-.014,-.013,.051,.030)
end

function M.new(slot:number, clock:number): { [string]:number }
	local c=sets[(slot-1)%#sets+1]
	local ids={}
	local cards={body=body,head=head,hat=hat,scarf=scarf,arm=arm,back=arm,boot=boot,farBoot=boot}
	for name,draw in cards do
		local b={surface=94+clock,byColor={},layers={}}
		draw(b,c,name=="back" or name=="farBoot")
		local id,err=world.mesh(b.layers,{visible=false,solid=false,tag="keeper-card"})
		assert(id,err)
		ids[name]=id
	end
	return ids
end

-- Small overlaid pieces share the underlying joint. Clip them to the
-- original mitten and shoe so neither the grip nor the stride changes.
local function mitt(b,t)
	paint(b,ink,{.27,.1,.38,.1,.43,.18,.5,.15,.61,.064,.61,-.085,.49,-.127,.29,-.116},.027)
	paint(b,"#f8872b",{.30,.086,.402,.083,.433,.159,.486,.131,.591,.058,.581,-.07,.49,-.108,.298,-.092},.029)
	paint(b,"#b44927",{.33,-.03,.58,-.06,.53,-.093,.326,-.095},.031)
	paint(b,"#157980",{.246,.092,.35,.10,.362,-.115,.245,-.124},.032)
	paint(b,"#66debf",{.26,.092,.28,.092,.29,-.11,.268,-.11},.034)
	for i=1,t do
		local y=.065-(i-1)*.059
		paint(b,gold,{.512,y,.584,y-.004,.605,y-.037,.53,y-.043},.036)
	end
	if t>=2 then paint(b,gold,{.375,.043,.46,.066,.505,-.019,.404,-.06},.037) end
	if t==3 then star(b,.436,.004,.064,.039) end
end

local function post(b,t)
	paint(b,"#ad2f3c",{-.192,-.168,.111,-.164,.114,-.37,.285,-.39,.347,-.464,.29,-.548,-.173,-.536},.027)
	paint(b,"#e33e39",{-.139,-.19,.087,-.203,.082,-.37,.274,-.393,.339,-.462,.255,-.503,-.107,-.506},.029)
	paint(b,if t==3 then gold else "#873537",{-.187,-.498,.263,-.505,.341,-.465,.326,-.539,.26,-.58,-.167,-.57},.031)
	paint(b,straw,{-.17,-.17,.116,-.16,.114,-.186,-.158,-.201},.032)
	paint(b,"#ff995f",{.104,-.392,.234,-.395,.299,-.429,.163,-.424},.032)
	if t>=2 then paint(b,if t==3 then gold else "#66debf",{-.069,-.349,-.37,-.34,-.32,-.44,-.14,-.411},.033) end
	paint(b,"#fff4d1",{-.071,-.382,-.285,-.323,-.408,-.162,-.189,-.212,-.084,-.293},.035)
	if t==3 then paint(b,gold,{-.111,-.346,-.26,-.20,-.276,-.068,-.142,-.164,-.074,-.303},.037) end
	paint(b,gold,{-.174,-.36,-.137,-.296,-.072,-.325,-.086,-.39,-.147,-.40},.039)
end

function M.outfits(clock)
	local sets={}
	for _,draw in {mitt,post} do
		local tiers={}
		for rank=1,3 do
			local b={surface=94+clock,byColor={},layers={}}
			draw(b,rank)
			tiers[rank]=b.layers
		end
		table.insert(sets,tiers)
	end
	sets.hats=Hats.patterns(clock,paint)
	return sets
end

return M

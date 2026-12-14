"""Bake Port Meridian's small furnishings and Gnocchi's articulated parts."""
import math
import sys
from pathlib import Path

GAME = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(GAME.parents[1] / "engine/tools"))
from plant_glb import Geometry, Material, Model, scale, unit

OUT = GAME / "assets/lounge"
FABRICS = {"teal":"438c87", "rust":"b85d46", "indigo":"566f88", "velvet":"842c47"}
COLORS = dict(
    walnut="623e34", gold="d29e53", bone="f3d9ae", dark="283242",
    ginger="e39350", stripe="984328", cream="ffecd3", ear="ffad99", nose="893536",
    black="292332", sea="4aa49e", froth="faf6db", ink="112535",
)


def tint(hex_color):
    return tuple((x/255)**2.2 for x in bytes.fromhex(hex_color))


def model(**extra):
    return Model({k: Material(tint(v), roughness=.35 if k=="gold" else .85)
                  for k,v in (COLORS | extra).items()})


def save(m, name):
    # Quantize at sub-millimetre resolution for whiskers and eye highlights.
    for mesh in m.meshes:
        for points,_,_ in mesh.groups.values():
            points[:] = [scale(p,16) for p in points]
    for node in m.nodes:
        node["translation"] = scale(node["translation"],16)
    m.save(OUT / (name+".glb"), (1/16,)*3)


def soft(m, color, pos, size, radius=None, **rotation):
    """Round a cuboid on all sides, or use a smooth ellipsoid."""
    g = Geometry()
    if radius is None:
        samples = [-1,0,1] if max(size)<.09 else [-1,-.5,0,.5,1]
    elif radius<.016:
        # A few millimetres of rounding on a keycap or a book spine
        # would occupy less than a pixel at ordinary viewing distances.
        samples = [-1,1]
    else:
        samples = [-1,-.001,.001,1]
    width = len(samples)
    for k in range(3):
        i,j=(k+1)%3,(k+2)%3
        for sign in (-1,1):
            points,normals,faces = [],[],[]
            for b in samples:
                for a in samples:
                    q=[0,0,0]
                    q[i],q[j],q[k] = a,sign*b,sign
                    n=unit(q)
                    if radius is None:
                        p=[u*d/2 for u,d in zip(n,size)]
                        normal=unit(tuple(u/d for u,d in zip(n,size)))
                    elif radius<.016:
                        p=[u*d/2 for u,d in zip(q,size)]
                        normal=[0,0,0]
                        normal[k]=sign
                    else:
                        p=[math.copysign(d/2-radius,u)+u*radius for u,d in zip(n,size)]
                        normal=n
                    index=len(points)
                    points.append(p)
                    normals.append(normal)
                    if a!=samples[0] and b!=samples[0]:
                        l=index-width-1
                        faces.extend(((l,l+1,index),(l,index,l+width)))
            g.patch(color,points,normals,faces)
    m.place(m.part(g),pos,**rotation)


def sofa(tone, fabric):
    m=model(fabric=fabric)
    # Three sprung cushions, a raked back with bolsters, rolled arms and
    # two loose pillows. The base is 1.03 by 3.40 m and faces local -X.
    soft(m,"walnut",(0,.159,0),(.97,.105,3.32),.035)
    soft(m,"gold",(-.01,.213,0),(.98,.024,3.31),.009)
    soft(m,"fabric",(0,.26,0),(1,.095,3.34),.043)
    soft(m,"fabric",(.394,.629,0),(.238,.90,3.35),.105)
    for seat in (-.96,0,.96):
        soft(m,"fabric",(-.118,.402,seat),(.788,.216,.948),.093)
        soft(m,"fabric",(.198,.782,seat),(.232,.619,.947),.111,roll=-.145)
        for z in (-.21,.21):
            soft(m,"gold",(.078,.785,seat+z),(.015,.032,.032))
    for side in (-1,1):
        for x in (-.364,.364):
            soft(m,"walnut",(x,.069,side*1.50),(.095,.135,.11),.02)
        soft(m,"fabric",(0,.488,side*1.57),(1.025,.60,.26),.125)
        soft(m,"fabric",(-.006,.751,side*1.57),(1.018,.194,.303),.095)
        soft(m,"bone",(-.122,.721,side*1.22),(.26,.444,.421),.12,
             pitch=side*.19,roll=-.25,yaw=side*.35)
    save(m,"sofa-"+tone)


def cat():
    m=model()
    soft(m,"ginger",(0,0,0),(.478,.221,.231))
    soft(m,"cream",(.079,-.04,.025),(.375,.164,.208))
    for x in (-.117,-.052,.01):
        soft(m,"stripe",(x,.050,.003),(.03,.126,.184))
    for z in (-.057,.069):
        soft(m,"cream",(.188,-.072,z),(.185,.078,.088))
        soft(m,"ginger",(-.145,-.023,z),(.19,.178,.139))
    soft(m,"sea",(.163,.035,.02),(.132,.126,.206))
    soft(m,"gold",(.175,.01,.129),(.042,.046,.023))
    save(m,"cat-body")

    m=model()
    soft(m,"ginger",(0,0,0),(.244,.21,.206))
    for side in (-1,1):
        # Tapered ears and a smaller inset on the inside.
        ear=Geometry()
        pts=[(side*x,y,z) for x,y,z in
             ((.024,.065,.044),(.108,.033,.055),(.104,.159,-.008),(.076,.056,-.045))]
        for a,b,c in ((0,1,2),(2,1,3),(0,2,3),(1,0,3)):
            u,v=([pts[j][k]-pts[a][k] for k in range(3)] for j in (b,c))
            n=unit(tuple(side*(u[k-2]*v[k-1]-v[k-2]*u[k-1]) for k in range(3)))
            face=(0,1,2) if side>0 else (0,2,1)
            ear.patch("ginger",[pts[a],pts[b],pts[c]],[n]*3,[face])
        m.place(m.part(ear),(0,0,0))
        soft(m,"ear",(.076*side,.089,.033),(.043,.079,.014),pitch=-.49,roll=-side*.32)
        soft(m,"cream",(.026*side,-.032,.089),(.078,.06,.060))
        soft(m,"black",(.054*side,.012,.094),(.029,.033,.020))
        soft(m,"froth",(.055*side,.019,.104),(.009,.009,.006))
        for line in (-1,1):
            soft(m,"cream",(.092*side,-.032+.01*line,.111),(.109,.003,.003),roll=.12*side*line)
    soft(m,"nose",(0,-.021,.12),(.027,.017,.013))
    for i in (-1,0,1):
        soft(m,"stripe",(i*.029,.076,.058),(.015,.064,.044),pitch=-.39)
    save(m,"cat-head")

    m=model()
    for i in range(14):
        t=i/13
        color="cream" if i>=11 else "stripe" if i%4==2 else "ginger"
        soft(m,color,(-.30*t,-.093*math.sin(math.pi*t),.093*t),(.063,.06,.063))
    save(m,"cat-tail")


def workstation(twin):
    # Local +Z points from the worker into the screen.
    m=model(blue="4981a2", paper="c5dfd9", steel="839497")
    soft(m,"bone",(0,.756,0),(1.64,.065,.8),.025)
    for sign in (-1,1):
        soft(m,"dark",(sign*.743,.37,0),(.069,.732,.70),.022)
    soft(m,"steel",(0,.62,.31),(1.474,.19,.038),.014)
    for x in ((-.327,.327) if twin else (0,)):
        soft(m,"dark",(x,.808,.165),(.26,.034,.186),.014)
        soft(m,"dark",(x,.948,.19),(.06,.274,.06),.016)
        soft(m,"dark",(x,1.128,.14),(.626,.384,.054),.02)
        soft(m,"ink",(x,1.129,.111),(.584,.336,.009),.003)
        if x>0:
            for i,h in enumerate((.11,.14,.08,.105,.18,.23,.157,.21)):
                soft(m,"sea" if i%2 else "blue",(x-.23+i*.066,1+h/2,.104),(.046,h,.008),.003)
        else:
            soft(m,"blue",(x-.219,1.13,.104),(.11,.33,.008),.003)
            for i,width in enumerate((.31,.155,.20,.27,.12,.19,.264)):
                soft(m,"sea" if i%3==0 else "paper",
                     (x-.126+width/2,1.25-i*.036,.104),(width,.014,.007),.002)
    soft(m,"steel",(0,.806,-.223),(.444,.032,.162),.012)
    for row in (-1,0,1):
        soft(m,"black",(0,.821,-.223+.045*row),(.419,.012,.03),.005)
    soft(m,"dark",(.313,.813,-.208),(.068,.048,.119))
    soft(m,"sea",(-.567,.859,-.155),(.11,.14,.11),.042)
    soft(m,"walnut",(-.567,.926,-.155),(.08,.013,.08))
    soft(m,"paper",(.576,.799,.041),(.245,.019,.286),.007,yaw=-.14)
    save(m,"desk-twin" if twin else "desk-single")


def chair():
    m=model()
    soft(m,"dark",(0,.256,0),(.113,.392,.113),.045)
    for i in range(5):
        angle=i*math.tau/5
        s,c=math.sin(angle),math.cos(angle)
        soft(m,"dark",(.126*s,.084,.126*c),(.064,.046,.262),.021,yaw=angle)
        soft(m,"black",(.24*s,.045,.24*c),(.077,.086,.092))
    soft(m,"sea",(0,.451,0),(.558,.118,.537),.056)
    soft(m,"dark",(0,.738,-.24),(.475,.545,.095),.043, pitch=.12)
    soft(m,"sea",(0,.778,-.19),(.438,.399,.113),.053, pitch=.12)
    for s in (-1,1):
        soft(m,"dark",(.277*s,.527,-.042),(.036,.265,.049),.015)
        soft(m,"dark",(.277*s,.665,-.027),(.061,.046,.314),.02)
    save(m,"chair")


def bookcase():
    m=model(red="a35240", leather="bd9061")
    soft(m,"walnut",(0,.937,0),(1.62,1.867,.388),.025)
    for shelf in range(4):
        y=.114+shelf*.43
        soft(m,"bone",(0,y,.045),(1.652,.042,.442),.016)
        for i in range(10):
            height=.19+.042*((i*17+shelf*13)%5)
            color=("dark","red","leather","sea","bone")[(i*3+shelf)%5]
            soft(m,color,(-.668+i*.148,y+.02+height/2,.191),(.136,height,.121),.01)
    save(m,"case")


def planter():
    m=model(fern="347754", leaf="76a447")
    soft(m,"bone",(0,.295,0),(.602,.582,.602),.167)
    soft(m,"gold",(0,.512,0),(.61,.055,.61),.021)
    soft(m,"walnut",(0,.575,0),(.528,.067,.528))
    for i in range(13):
        a=i*2.400
        r=.167 if i%2==0 else .094
        h=.755 if i%2==0 else 1.15
        soft(m,"leaf" if i%3==0 else "fern",
             (r*math.sin(a),.505+h*.426,r*math.cos(a)),
             (.22,h,.065),yaw=a,pitch=-.58 if i%2==0 else -.214)
    save(m,"planter")


def backdrop():
    # Gilt lettering on a fluted walnut screen facing local -X.
    m=model(flute="7c4736",wine="62293d")
    soft(m,"walnut",(0,1.31,0),(.163,2.61,5.51),.031)
    for i in range(-18,19):
        soft(m,"flute",(-.095,1.31,i*.145),(.061,2.58,.084),.011)
    for side in (-1,1):
        for z in (2.27,2.53):
            soft(m,"gold",(-.125,1.31,z*side),(.076,2.62,.043),.011)
        soft(m,"gold",(-.127,1.31+side*1.14,0),(.063,.045,5.53),.011)
    soft(m,"gold",(-.144,1.942,0),(.074,.813,1.84),.033)
    soft(m,"wine",(-.179,1.942,0),(.061,.733,1.75),.03)
    for sign in (-1,1):
        soft(m,"gold",(-.216,1.942,-.477),(.036,.655,.067),.011,pitch=sign*.59)
    for z in (-.06,.233,.526):
        soft(m,"gold",(-.216,1.942,z),(.036,.535,.073),.011)
        for side in (-1,1):
            soft(m,"gold",(-.216,1.942+.252*side,z),(.036,.04,.191),.01)
    save(m,"panel-xiii")


def pantry():
    m=model(silver="9db0ac",milk="e7f2ef")
    soft(m,"walnut",(0,.454,0),(2.176,.895,.65),.027)
    soft(m,"bone",(0,.924,0),(2.24,.076,.704),.032)
    for i in range(-2,3):
        soft(m,"dark",(i*.426,.46,.324),(.411,.811,.054),.013)
        soft(m,"gold",(i*.426,.777,.359),(.138,.025,.026),.01)
    # Espresso machine with twin spouts, stacked cups and a grinder.
    soft(m,"silver",(-.53,1.215,-.129),(.715,.515,.26),.057)
    soft(m,"dark",(-.53,1.37,.057),(.722,.22,.331),.039)
    soft(m,"dark",(-.53,.988,.12),(.72,.055,.305),.021)
    for x in (-.69,-.391):
        soft(m,"gold",(x,1.38,.222),(.066,.066,.027))
        soft(m,"silver",(x,1.212,.141),(.036,.137,.036),.011)
        soft(m,"milk",(x,1.067,.141),(.124,.107,.116),.034)
    for i in range(3):
        for j in range(2+i):
            soft(m,"milk",(.064+i*.181,.997+j*.078,.107),(.126,.108,.126),.029)
    soft(m,"silver",(.786,1.087,-.048),(.345,.266,.371),.04)
    soft(m,"dark",(.786,1.34,-.048),(.302,.281,.305),.07)
    save(m,"pantry")


if __name__=="__main__":
    OUT.mkdir(exist_ok=True)
    for tone,fabric in FABRICS.items():
        sofa(tone,fabric)
    cat()
    workstation(False)
    workstation(True)
    chair()
    bookcase()
    planter()
    backdrop()
    pantry()

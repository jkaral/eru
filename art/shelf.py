import sys; sys.path.insert(0,'.'); from kit import *
w,h,n,out=int(sys.argv[1]),int(sys.argv[2]),int(sys.argv[3]),sys.argv[4]
start(w,h,n,'#d8c3b0',.5); random.seed(3)
wall=mat('wall','#dba67f',.95,.35,3,vary=.05); box('wall',0,1.45,4,40,.2,24,wall); shelf=mat('sh','#8a5a3a',.5,.3,2,vary=.25,stretch=(1,10,10)); box('shelf',0,.1,-.17,40,2.7,.34,shelf,.03)
pg=mat('pg','#f3ead8',.95,.8,200,stretch=(8,.1,.1)); foil=mat('foil','#f2dfb4',.45)
def book(x,name,col,t,H,D=2.0,lean=0,ink=None):
    g=bpy.data.objects.new('b',None); bpy.context.collection.objects.link(g); m=mat('c'+name,col,.85,.55,150,vary=.05); k=.05
    parts=[box('sp',0,-D/2+.04,H/2,t,.08,H,m,.035),box('l',-t/2+k/2,0,H/2,k,D,H,m,.015),box('r',t/2-k/2,0,H/2,k,D,H,m,.015),box('pages',0,.02,H/2,t-2*k-.01,D-.14,H-.14,pg)]
    f=ink or foil; parts.append(text(name,min(.36,t*.62),f,(0,-D/2-.012,H*.56),(math.radians(90),math.radians(-90),0),ex=.003))
    for z in(.32,.42,H-.36): parts.append(box('band',0,-D/2+.036,z,t+.004,.082,.022,f))
    for o in parts: o.parent=g
    g.location=(x,random.uniform(-.06,.06),0); g.rotation_euler[1]=lean; return g
S=[('Art','#8a5a86',.48,3.3),('Biology','#3f6a50',.62,3.5),('History','#a8402c',.74,3.75),('Maths','#e0a234',.5,3.3),('Chemistry','#2f4a6d',.66,3.6),('Literature','#d98f86',.56,3.4),('Economics','#6b7a43',.52,3.65),('Physics','#efe3cc',.6,3.45),('Geography','#7a3c4d',.62,3.7),('Philosophy','#c8683a',.5,3.35)]
x=-7.75; dark=mat('dk','#4a3426',.7)
for i,(a,c,t,H) in enumerate(S):
    x+=t/2; book(x,a,c,t,H,ink=dark if a in('Physics','Maths') else None); x+=t/2+.012
lean=math.radians(-13); book(x+1.06,'Statistics','#51758a',.5,3.4,lean=-lean*-1)
# a notebook standing with its cover to us
def front(x,z0,col,W,H,title,rot,draw):
    g=bpy.data.objects.new('f',None); bpy.context.collection.objects.link(g); m=mat('f'+title,col,.85,.55,150,vary=.05); o=[box('a',0,0,H/2,W,.05,H,m,.02),box('p',.02,.17,H/2,W-.1,.28,H-.12,pg),box('b',0,.34,H/2,W,.05,H,m,.02),box('s',-W/2+.02,.17,H/2,.06,.39,H,m,.02),text(title,.34,foil,(0,-.031,H*.2),(math.radians(90),0,0),ex=.004)]
    for p in draw: 
        c=bpy.data.curves.new('d','CURVE'); c.dimensions='3D'; c.bevel_depth=.014; sp=c.splines.new('POLY'); sp.points.add(len(p)-1)
        for q,(a,b) in zip(sp.points,p): q.co=(a,-.03,b,1)
        c.materials.append(foil); d=bpy.data.objects.new('d',c); bpy.context.collection.objects.link(d); o.append(d)
    for q in o: q.parent=g
    g.location=(x,.15,z0); g.rotation_euler=(math.radians(-9),0,math.radians(rot)); return g
L=[]
for k in range(9):
    s=1-k*.1; L.append([(s*.62*math.sin(t/40*math.tau)*(1-.35*math.cos(t/40*math.tau)),2.15+s*.78*math.cos(t/40*math.tau)) for t in range(41)])
front(2.75,0,'#c25b35',2.35,3.3,'Geography',0,L)
G=[[(-.75,1.35),(-.75,2.8)],[(-.85,1.5),(.85,1.5)],[(a/20*.8,1.62+(a/20)**2*1.05) for a in range(-18,21)],[(-.55,1.42),(.8,2.62)]]
front(5.35,0,'#2f5d52',2.2,3.05,'Maths',5,G)
# a small vase with twigs
v=lathe('v',[(0,.02),(.3,.02),(.46,.4),(.42,.8),(.16,1.15),(.17,1.4),(.13,1.4),(.12,1.1),(0,1)],mat('vz','#efe5d2',.4,.2,12)); v.location=(7.5,-.2,0); lf=mat('lf','#6d7f4a',.7,.1,20)
for q in range(4):
    a=[-.5,-.12,.22,.6][q]; pts=[(7.5+a*t*1.6+a*.5*t*t,-.2,1.2+t*2.5) for t in[i/9 for i in range(10)]]; c=bpy.data.curves.new('tw','CURVE'); c.dimensions='3D'; c.bevel_depth=.017; sp=c.splines.new('POLY'); sp.points.add(9)
    for z,p in zip(sp.points,pts): z.co=(*p,1)
    c.materials.append(dark); o=bpy.data.objects.new('tw',c); bpy.context.collection.objects.link(o)
    for i in range(3,10):
        for s in(-1,1): leaf(random.uniform(.38,.56),lf,pts[i],(math.radians(82+random.uniform(-25,25)),s*random.uniform(.6,1.2)+a*.5,random.uniform(-.5,.5)))
D=Vector((-9,-9,10)); sun=lamp('SUN',D,(0,0,2),'#ffd09a',4.6,.03); bar=mat('bar','#5a4636',.8); d=D.normalized(); X=d.cross(Vector((0,0,1))).normalized(); Y=X.cross(d)
for a,b,u,vv in((30,6,0,9.4),(5,30,-12.2,0),(.35,30,-4.4,0),(.35,30,1.4,0),(30,.35,0,3.6)):
    o=box('bar',0,0,0,a,b,.08,bar); o.location=d*34+X*u+Y*vv+Vector((0,0,2)); o.rotation_euler=sun.rotation_euler
view=sys.argv[5] if len(sys.argv)>5 else 'whole'
if view=='spines': cam((-4.6,-11,3.3),(-4.6,0,2.75),42)
elif view=='covers': cam((5.0,-11,2.6),(4.9,0,2.25),46)
else: cam((0,-19,4.3),(0,0,4.37),39.8)
render(os.path.abspath(out))

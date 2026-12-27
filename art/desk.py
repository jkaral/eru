import sys; sys.path.insert(0,'.'); from kit import *; TMP=os.environ.get('ART_TMP','tex')
w,h,n,out=int(sys.argv[1]),int(sys.argv[2]),int(sys.argv[3]),sys.argv[4]
start(w,h,n,'#c9b7a4',.42); random.seed(4)
desk=mat('desk','#d3ab82',.6,.2,2.2,vary=.13,stretch=(1,9,1)); box('desk',0,0,-.1,30,20,.2,desk)
paper=mat('p','#fbf6ea',.9); cover=mat('cv','#31513f',.75,.5,140); edge=mat('e','#efe6d3',.95,.6,300,stretch=(.1,.1,8))
# open notebook: two curved page surfaces above page blocks
bk=bpy.data.objects.new('bk',None); bpy.context.collection.objects.link(bk)
PW,PH=3.0,4.0
def hgt(t): return .10+.17*math.sin(min(1,t*1.9)*math.pi/2)*(1-.45*t)-.10*math.exp(-t*14)
for s,img in((-1,'left'),(1,'right')):
    N=40; v=[];uv=[];f=[]
    for i in range(N+1):
        t=i/N
        for y in(0,1): v.append((s*t*PW,(y-.5)*PH,hgt(t))); uv.append((t if s>0 else 1-t,y))
    for i in range(N): a=2*i; f.append((a,a+2,a+3,a+1) if s>0 else (a,a+1,a+3,a+2))
    o=mesh('pg',v,f,mat('pg'+img,'#ffffff',.92,.05,30,img=os.path.abspath(f'{TMP}/{img}.png')),uv,True); o.parent=bk
    v2=[(x,y,z) for x,y,z in v]+[(x,y,.03) for x,y,z in v]; m=len(v); f2=[]
    for i in range(N): a=2*i; f2+=[(a,a+2,m+a+2,m+a),(a+1,m+a+1,m+a+3,a+3)]
    f2.append((2*N,2*N+1,m+2*N+1,m+2*N)); e=mesh('ed',v2,f2,edge); e.parent=bk
c=box('cover',0,0,.015,PW*2+.22,PH+.2,.05,cover,.02); c.parent=bk
rb=box('ribbon',.03,-2.35,.03,.13,1.1,.01,mat('rb','#b4452f',.7)); rb.parent=bk
bk.location=(2.55,-.1,0); bk.rotation_euler[2]=math.radians(-7)
# pencil
wood=mat('w','#e0b98a',.7); pc=bpy.data.objects.new('pc',None); bpy.context.collection.objects.link(pc)
def seg(prof,m,k=6):
    o=lathe('pen',prof,m,k); o.parent=pc
    for p in o.data.polygons: p.use_smooth=False
seg([(.085,0),(.085,2.5)],mat('pn','#d9a02e',.35)); seg([(.085,2.5),(.03,2.82)],wood,24); seg([(.03,2.82),(.0,2.92)],mat('gr','#2a2a2a',.5),24); seg([(.0,-.42),(.085,-.4),(.09,-.2)],mat('er','#c97a6d',.8),24); seg([(.092,-.2),(.092,0)],mat('fe','#c9b27a',.3),24)
pc.location=(-.2,-2.75,.09); pc.rotation_euler=(math.radians(90),0,math.radians(-104))
# cup
glaze=mat('gl','#e9e0cf',.35,.1,20); cup=lathe('cup',[(0,.03),(.46,.03),(.52,.1),(.62,.9),(.6,.92),(.56,.88),(.48,.2),(0,.16)],glaze); cof=lathe('cof',[(0,.72),(.545,.72)],mat('co','#3a1d0e',.12)); sc=lathe('sau',[(0,.0),(.6,.0),(1.0,.13),(.98,.16),(.6,.05),(0,.05)],glaze)
bpy.ops.mesh.primitive_torus_add(major_radius=.24,minor_radius=.055,location=(-1.0+.70,3.02-.25,.52),rotation=(math.radians(90),0,math.radians(-20))); bpy.context.object.data.materials.append(glaze); [setattr(p,'use_smooth',True) for p in bpy.context.object.data.polygons]
for o in(cup,cof,sc): o.location=(-1.0,3.02,0)
# light through a window with a plant in front of it
D=Vector((-9,6.2,7.4)); sun=lamp('SUN',D,(0,0,0),'#ffd3a0',5.4,.022); lf=mat('lf','#3f5a3a',.8)
d=D.normalized(); X=d.cross(Vector((0,0,1))).normalized(); Y=X.cross(d)
def at(u,v,k=17): return d*k+X*u+Y*v
bar=mat('bar','#5a4636',.8)
def plank(u,v,a,b):
    o=box('bar',0,0,0,a,b,.08,bar); o.location=at(u,v); o.rotation_euler=sun.rotation_euler
for u in(-6.6,-2.0,2.6,7.2): plank(u,0,.26,16)
plank(0,3.2,16,.26)
def twig(u,v,a,k):
    for i in range(k):
        for s in(-1,1):
            p=at(u+math.cos(a)*i*.42,v+math.sin(a)*i*.42,17); o=leaf(random.uniform(.8,1.15),lf,p,(0,0,0)); q=sun.rotation_euler.to_quaternion(); from mathutils import Quaternion; o.rotation_euler=(q@Quaternion((0,0,1),a-math.pi/2+s*random.uniform(.7,1.1))@Quaternion((0,1,0),random.uniform(-.5,.5))).to_euler()
for u,v,a,k in((-5.6,4.2,-1.0,9),(-3.6,5,-1.5,7),(.4,5.0,-1.9,7),(4.6,4.4,-2.2,8),(-6.6,-1.4,.2,5)): twig(u,v,a,k)
lamp('AREA',(6,-7,9),(0,0,0),'#cfe0f0',160,6)
if len(sys.argv)>5: cam((1.6,-4.6,4.6),(1.35,-.1,.1),42)
else: cam((-.35,-3.7,13.6),(-.35,.12,0),40)
render(os.path.abspath(out))

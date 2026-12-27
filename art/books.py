# The blank notebooks and the empty shelf in eru's window. eru prints the names on them itself.
import sys; sys.path.insert(0,'.'); from kit import *
what,w,h,n,out=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),int(sys.argv[4]),sys.argv[5]
s=start(w,h,n,'#d8c3b0',.5); random.seed(3); rad=math.radians
D=Vector((-9,-9,10)); sun=lamp('SUN',D,(0,0,2),'#ffd09a',4.6,.03)
if what=='room':
    wall=mat('wall','#dba67f',.95,.35,3,vary=.05); box('wall',0,1.45,4,60,.2,24,wall); box('shelf',0,.1,-.17,60,2.7,.34,mat('sh','#8a5a3a',.5,.3,2,vary=.25,stretch=(1,10,10)),.03)
    v=lathe('v',[(0,.02),(.3,.02),(.46,.4),(.42,.8),(.16,1.15),(.17,1.4),(.13,1.4),(.12,1.1),(0,1)],mat('vz','#efe5d2',.4,.2,12)); VX=9.7; v.location=(VX,-.2,0); lf=mat('lf','#6d7f4a',.7,.1,20); dark=mat('dk','#4a3426',.7)
    for q in range(4):
        a=[-.5,-.12,.22,.6][q]; pts=[(VX+a*t*1.6+a*.5*t*t,-.2,1.2+t*2.5) for t in[i/9 for i in range(10)]]; c=bpy.data.curves.new('tw','CURVE'); c.dimensions='3D'; c.bevel_depth=.017; sp=c.splines.new('POLY'); sp.points.add(9)
        for z,p in zip(sp.points,pts): z.co=(*p,1)
        c.materials.append(dark); o=bpy.data.objects.new('tw',c); bpy.context.collection.objects.link(o)
        for i in range(3,10):
            for sg in(-1,1): leaf(random.uniform(.38,.56),lf,pts[i],(rad(82+random.uniform(-25,25)),sg*random.uniform(.6,1.2)+a*.5,random.uniform(-.5,.5)))
    bar=mat('bar','#5a4636',.8); d=D.normalized(); X=d.cross(Vector((0,0,1))).normalized(); Y=X.cross(d)
    for a,b,u,vv in((40,6,0,9.2),(5,30,-13.5,0),(.35,30,-4.2,0),(.35,30,3.4,0),(40,.35,0,3.4)):
        o=box('bar',0,0,0,a,b,.08,bar); o.location=d*40+X*u+Y*vv+Vector((0,0,2)); o.rotation_euler=sun.rotation_euler
    c=cam((0,-19,4.3),(0,0,4.3),40); c.data.type='ORTHO'; c.data.ortho_scale=22; c.location=(0,-19,3.43+2.67); look(c,(0,0,3.43))
else:
    s.render.film_transparent=True; s.render.image_settings.color_mode='RGBA'
    pg=mat('pg','#f3ead8',.95,.8,200,stretch=(8,.1,.1)); foil=mat('foil','#f2dfb4',.45); dark=mat('dk','#4a3426',.7)
    C=['#d98f86','#3f6a50','#e0a234','#a8402c','#6b7a43','#efe3cc','#2f4a6d','#7a3c4d','#c8683a','#51758a','#8a5a86','#2f5d52']
    for i,c in enumerate(C):
        m=mat('c%d'%i,c,.85,.55,150,vary=.05); f=dark if i in(2,5) else foil
        if what=='spines':
            x=(i-5.5)*1.0; t=.62;H=3.6;D2=2.0;k=.05
            box('sp',x,-D2/2+.04,H/2,t,.08,H,m,.035);box('l',x-t/2+k/2,0,H/2,k,D2,H,m,.015);box('r',x+t/2-k/2,0,H/2,k,D2,H,m,.015);box('pg',x,.02,H/2,t-.11,D2-.14,H-.14,pg)
            for z in(.32,.42,H-.36): box('b',x,-D2/2+.036,z,t+.004,.082,.022,f)
        else:
            x=(i-5.5)*3.0;W=2.5;H=3.6; box('a',x,0,H/2,W,.05,H,m,.02);box('p',x+.02,.17,H/2,W-.1,.28,H-.12,pg);box('b',x,.34,H/2,W,.05,H,m,.02);box('s',x-W/2+.02,.17,H/2,.06,.39,H,m,.02)
            for a,b,cx,cz in((W-.5,.02,0,.25),(W-.5,.02,0,H-.25),(.02,H-.5,-W/2+.25,H/2),(.02,H-.5,W/2-.25,H/2)): box('fr',x+cx,-.026,cz,a,.006,b,f)
    c=cam((0,-19,0),(0,0,2),40); c.data.type='ORTHO'; c.data.ortho_scale=12.0 if what=='spines' else 36.0; c.location=(0,-19,2+2.67); look(c,(0,0,2))
render(os.path.abspath(out))

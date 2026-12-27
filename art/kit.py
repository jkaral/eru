import bpy,math,random,sys,os
sys.dont_write_bytecode=True
from mathutils import Vector
EXP=.25
H=os.path.dirname(os.path.abspath(__file__))
def lin(h):
    h=h.lstrip('#'); c=[int(h[i:i+2],16)/255 for i in(0,2,4)]; return [x/12.92 if x<=.04045 else((x+.055)/1.055)**2.4 for x in c]+[1]
def start(w,h,samples,bg,strength):
    bpy.ops.wm.read_factory_settings(use_empty=True); s=bpy.context.scene; s.render.engine='CYCLES'; s.cycles.samples=samples; s.cycles.use_denoising=True; s.cycles.max_bounces=6; s.cycles.use_adaptive_sampling=True; s.cycles.adaptive_threshold=.04
    s.render.resolution_x=w; s.render.resolution_y=h; s.view_settings.view_transform='AgX'; s.view_settings.look='AgX - Medium High Contrast'; s.view_settings.exposure=EXP
    W=bpy.data.worlds.new('w'); s.world=W; W.use_nodes=True; n=W.node_tree.nodes.get('Background') or W.node_tree.nodes.new('ShaderNodeBackground'); n.inputs[0].default_value=lin(bg); n.inputs[1].default_value=strength; return s
def mat(name,col,rough=.8,bump=0,scale=60,img=None,vary=0,emit=0,stretch=(1,1,1)):
    m=bpy.data.materials.new(name); m.use_nodes=True; t=m.node_tree; b=t.nodes['Principled BSDF']; b.inputs['Roughness'].default_value=rough; b.inputs['Base Color'].default_value=lin(col); b.inputs['Specular IOR Level'].default_value=.25
    if img:
        i=t.nodes.new('ShaderNodeTexImage'); i.image=bpy.data.images.load(img); t.links.new(i.outputs[0],b.inputs['Base Color'])
    if bump or vary:
        c=t.nodes.new('ShaderNodeTexCoord'); mp=t.nodes.new('ShaderNodeMapping'); mp.inputs['Scale'].default_value=stretch; t.links.new(c.outputs['Object'],mp.inputs[0]); z=t.nodes.new('ShaderNodeTexNoise'); z.inputs['Scale'].default_value=scale; z.inputs['Detail'].default_value=8; t.links.new(mp.outputs[0],z.inputs['Vector'])
        if bump:
            u=t.nodes.new('ShaderNodeBump'); u.inputs['Strength'].default_value=bump; u.inputs['Distance'].default_value=.01; t.links.new(z.outputs[0],u.inputs['Height']); t.links.new(u.outputs[0],b.inputs['Normal'])
        if vary and not img:
            r=t.nodes.new('ShaderNodeValToRGB'); r.color_ramp.elements[0].position=.3; r.color_ramp.elements[1].position=.7; a=lin(col); r.color_ramp.elements[0].color=[x*(1-vary) for x in a[:3]]+[1]; r.color_ramp.elements[1].color=[min(1,x*(1+vary)) for x in a[:3]]+[1]; t.links.new(z.outputs[0],r.inputs[0]); t.links.new(r.outputs[0],b.inputs['Base Color'])
    return m
def mesh(name,v,f,m,uv=None,smooth=False):
    me=bpy.data.meshes.new(name); me.from_pydata(v,[],f); 
    if uv:
        l=me.uv_layers.new()
        for p in me.polygons:
            for li in p.loop_indices: l.data[li].uv=uv[me.loops[li].vertex_index]
    o=bpy.data.objects.new(name,me); bpy.context.collection.objects.link(o); me.materials.append(m)
    if smooth:
        for p in me.polygons: p.use_smooth=True
    return o
def box(name,x,y,z,sx,sy,sz,m,bev=0):
    v=[(a*sx/2,b*sy/2,c*sz/2) for a in(-1,1) for b in(-1,1) for c in(-1,1)]; o=mesh(name,v,[(0,1,3,2),(4,6,7,5),(0,4,5,1),(2,3,7,6),(0,2,6,4),(1,5,7,3)],m); o.location=(x,y,z)
    if bev: d=o.modifiers.new('b','BEVEL'); d.width=bev; d.segments=4
    return o
def lathe(name,prof,m,n=72):
    v=[];f=[]
    for r,z in prof: v+=[(r*math.cos(i/n*math.tau),r*math.sin(i/n*math.tau),z) for i in range(n)]
    for j in range(len(prof)-1): f+=[(j*n+i,j*n+(i+1)%n,(j+1)*n+(i+1)%n,(j+1)*n+i) for i in range(n)]
    return mesh(name,v,f,m,smooth=True)
def look(o,p): o.rotation_euler=(Vector(p)-o.location).to_track_quat('-Z','Y').to_euler()
def cam(loc,at,lens):
    c=bpy.data.cameras.new('c'); c.lens=lens; o=bpy.data.objects.new('c',c); bpy.context.collection.objects.link(o); o.location=loc; look(o,at); bpy.context.scene.camera=o; return o
def lamp(kind,loc,at,col,e,size):
    l=bpy.data.lights.new('l',kind); l.energy=e; l.color=lin(col)[:3]
    if kind=='SUN': l.angle=size
    else: l.size=size
    o=bpy.data.objects.new('l',l); bpy.context.collection.objects.link(o); o.location=loc; look(o,at); return o
def text(s,size,m,loc,rot,font='bit',align='CENTER',ex=.002):
    c=bpy.data.curves.new('t','FONT'); c.body=s; c.size=size; c.align_x=align; c.align_y='CENTER'; c.extrude=ex; c.font=bpy.data.fonts.load(f'{H}/{font}.ttf'); o=bpy.data.objects.new('t',c); bpy.context.collection.objects.link(o); c.materials.append(m); o.location=loc; o.rotation_euler=rot; return o
def leaf(size,m,loc,rot):
    n=12; v=[(0,0,0)]; 
    for i in range(1,n): t=i/n; w=math.sin(math.pi*t**.8)*.3; v+=[(-w*size,t*size,.06*size*math.sin(t*3)),(w*size,t*size,.06*size*math.sin(t*3))]
    v+=[(0,size,0)]; f=[(0,1,2)]+[(1+2*i,3+2*i,4+2*i,2+2*i) for i in range(n-2)]+[(2*n-3,2*n-1,2*n-2)]
    o=mesh('leaf',v,f,m); o.location=loc; o.rotation_euler=rot; return o
def render(p): bpy.context.scene.render.image_settings.file_format='PNG'; bpy.context.scene.render.filepath=p; bpy.ops.render.render(write_still=True)

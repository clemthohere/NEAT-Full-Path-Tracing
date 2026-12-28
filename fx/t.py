import ctypes as C,sys,time,subprocess,glob
names='FACE_AT GLOW_AT STUFF_AT LAYER_AT RAISE_LIGHT RAISE_SUN RAISE_FROM SEA_AT CAMERAS_AT SHOWN_AT PANES_AT SPARKS_AT'.split()
h='#define PATHS 1\n#define larp_rr_decode x\n#define PATH_LOOKS 28u\n#define SEA_PIXELS 2097152u\n#define PANE_PIXELS 2097152u\n'+''.join('#define %s %du\n'%(n,65536+i*(1<<25)) for i,n in enumerate(names))
def one(f):
    s=open(f).read().replace('#include "paths/raise.hlsli"',open('raise.hlsli').read())
    e='sparks_back' if 'sparks' in f else 'x'
    b=(s if 'sparks' in f else h+s).encode()
    D=C.WinDLL('d3dcompiler_47'); o=C.c_void_p();r=C.c_void_p();t=time.time()
    hr=D.D3DCompile(b,C.c_size_t(len(b)),b'a',None,None,e.encode(),b'cs_5_1',0,0,C.byref(o),C.byref(r)); m=''
    if r:
        vt=C.cast(C.cast(r,C.POINTER(C.c_void_p))[0],C.POINTER(C.c_void_p)); m=C.string_at(C.WINFUNCTYPE(C.c_void_p,C.c_void_p)(vt[3])(r)).decode()[:600]
    size=0
    if o:
        vt=C.cast(C.cast(o,C.POINTER(C.c_void_p))[0],C.POINTER(C.c_void_p)); size=C.WINFUNCTYPE(C.c_size_t,C.c_void_p)(vt[4])(o)
    print('==',f,hex(hr&0xffffffff),round(time.time()-t,1),'s',size,'bytes',m,flush=True)
if len(sys.argv)>1: one(sys.argv[1])
else:
    ps=[(f,subprocess.Popen([sys.executable,__file__,f])) for f in sorted(glob.glob('*.hlsl'))]
    t=time.time()
    for f,p in ps:
        try: p.wait(max(1,150-(time.time()-t)))
        except subprocess.TimeoutExpired: p.kill(); print('==',f,'NOT DONE after 150 s',flush=True)

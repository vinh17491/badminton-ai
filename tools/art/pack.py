from PIL import Image; import glob,os,sys
from concurrent.futures import ProcessPoolExecutor
out='out'
def one(j):
    n,ms,q=j; F=[Image.open(p) for p in sorted(glob.glob(f'f/{n}/*.png'))]; F=[f.convert('RGB' if n=='rally' else 'RGBA') for f in F]
    if n!='rally':
        bx=None
        for f in F: b=f.getchannel('A').getbbox(); bx=b if bx is None else (min(bx[0],b[0]),min(bx[1],b[1]),max(bx[2],b[2]),max(bx[3],b[3]))
        if n.startswith('tier'): bx=(0,0,F[0].width,F[0].height)
        F=[f.crop(bx) for f in F]
    if n=='shuttle': F=[f.resize((f.width*3//4,f.height*3//4),Image.LANCZOS) for f in F]
    F[0].save(f'{out}/{n}.webp',save_all=True,append_images=F[1:],duration=ms,loop=0,quality=q,method=4,minimize_size=False,allow_mixed=False)
    return n,F[0].size,len(F),os.path.getsize(f'{out}/{n}.webp')//1024
if __name__=='__main__':
    os.makedirs(out,exist_ok=True)
    with ProcessPoolExecutor(4) as ex:
        for r in ex.map(one,[('rally',42,56),('shuttle',42,62),('trophy',50,62)]+[(f'tier{i}',62,62) for i in range(9)]): print(*r)

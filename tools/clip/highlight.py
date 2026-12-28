"""Cắt clip banner từ video trận đấu thật (nguồn và giấy phép: apps/app/assets/clips/CREDITS.md).
Máy dò người từng đoạn (YOLOX) rồi cho khung cắt bám theo tay vợt; ghép vài pha thành một clip lặp.
Dùng: python highlight.py <video nguồn> <thư mục ra> [tên...]"""
import sys, json, subprocess, cv2, numpy as np
from pathlib import Path
SRC, OUT = Path(sys.argv[1]), Path(sys.argv[2]); OUT.mkdir(parents=True, exist_ok=True)
# Mỗi pha: (khung đầu, khung cuối, x người cần bám lúc đầu 0..1)
CUTS = {
 "lindan":      [(1052,1096,.72),(692,776,.40),(2830,2885,.42),(1096,1130,.75)],
 "leechongwei": [(560,640,.18),(386,470,.25),(640,686,.15)],
 "shida":       [(4141,4215,.35),(3740,3826,.40),(3832,3900,.45)],
 "axelsen":     [(3700,3735,.80),(3598,3650,.85),(3740,3800,.70),(384,440,.25)],
 "momota":      [(3654,3696,.30),(3409,3470,.33),(3500,3592,.25)],
 "tienminh":    [(1440,1530,.10),(480,556,.50),(1160,1200,.60)],
 "yamaguchi":   [(1707,1770,.25),(2002,2100,.45),(2242,2280,.50)],
 "chenlong":    [(2135,2235,.40),(2650,2720,.45),(1831,1890,.30)],
 "gade":        [(3917,4000,.70),(4006,4060,.35),(560,600,.45)],
 "smash":       [(1056,1090,.72),(2345,2420,.25),(1707,1750,.25),(740,778,.25)],
 "arena":       [(3306,3358,None),(232,328,.20),(3169,3238,None)],
}
ACC = dict(lindan="d3221c", leechongwei="ffb400", shida="d81e5b", axelsen="c81b3a", momota="1455d9", tienminh="0a9fe0", yamaguchi="f0621c", chenlong="e01d5e", gade="2a4fd8", smash="7a2fe0", arena="08a06c")
class Det:
    def __init__(s):
        import onnxruntime as ort
        o = ort.SessionOptions(); o.intra_op_num_threads = 6; s.n = ort.InferenceSession("models/yolox_m_humanart.onnx", o, providers=[p for p in ort.get_available_providers() if p in ("CUDAExecutionProvider","DmlExecutionProvider","CPUExecutionProvider")])
        s.i = s.n.get_inputs()[0]; s.z = s.i.shape[2]
    def __call__(s, img):
        h, w = img.shape[:2]; r = s.z/w; c = np.full((s.z,s.z,3),114,np.float32); q = cv2.resize(img,(s.z,int(h*r))); c[:q.shape[0]] = q
        o = s.n.run(None,{s.i.name:c.transpose(2,0,1)[None]}); B = o[0].reshape(-1,o[0].shape[-1])[:,:5].copy(); B = B[B[:,4]>.35]; B[:,:4] /= r*np.array([w,h,w,h]); R = []
        for x0,y0,x1,y1,p in B:
            t = img[int(max(y0,0)*h+(y1-y0)*h*.2):int(y0*h+(y1-y0)*h*.5), int(max(x0,0)*w+(x1-x0)*w*.3):int(x0*w+(x1-x0)*w*.7)]
            if not t.size: continue
            H = cv2.cvtColor(t,cv2.COLOR_BGR2HSV); tim = ((H[...,0]>125)&(H[...,0]<160)&(H[...,1]>90)).mean()
            if tim < .45 and y1 > .5: R.append((x0,y0,x1,y1))         # áo tím ngồi ghế cao là trọng tài
        return R
def frames(a, b):
    v = cv2.VideoCapture(str(SRC)); v.set(1,a); F = []
    for _ in range(b-a):
        ok, i = v.read()
        if not ok: break
        F.append(i)
    return F
def track(D, F, x):
    K = []; cur = None
    for i in range(0,len(F),7):
        R = D(F[i]); c = None
        if R:
            if cur is None: c = min(R, key=lambda b: abs((b[0]+b[2])/2-x)-1.2*(b[3]-b[1]))
            else: c = min(R, key=lambda b: abs((b[0]+b[2])/2-cur[0])+.8*abs((b[1]+b[3])/2-cur[1])+.6*abs((b[3]-b[1])-cur[2])); c = c if abs((c[0]+c[2])/2-cur[0]) < .22 else None
        if c: cur = ((c[0]+c[2])/2,(c[1]+c[3])/2,c[3]-c[1])
        K.append((i,*(cur or (x,.6,.35))))
    K = np.array(K); t = np.arange(len(F)); P = np.stack([np.interp(t,K[:,0],K[:,j]) for j in (1,2,3)],1); k = np.hanning(33); k /= k.sum()
    return np.stack([np.convolve(np.pad(P[:,j],16,"edge"),k,"valid") for j in range(3)],1)
def crop(F, P, ar, w, h, sx):
    """Khung cắt tỉ lệ ar bám người, người đứng ở sx; né chữ của đài ở hai góc."""
    W, H = 1920, 1080; tall = float(np.median(P[:,2])) if P is not None else 1
    ch = np.clip(tall*H*(1.75 if ar<1.2 else 1.6), 500, 676)
    if ch*ar > 1900: ch = 1900/ar
    cw = ch*ar; R = []
    for i in range(len(F)):
        x, y = (P[i,0]*W, P[i,1]*H) if P is not None else (W*(.5+.03*(i/len(F)-.5)), H*.5); R.append([np.clip(x-cw*sx,0,W-cw), y-ch*.52])
    R = np.array(R); logo = (R[:,0]+cw > .765*W).any() and (R[:,0] < .915*W).any(); top = 174; bot = (.79 if logo else .865)*H
    R[:,1] = np.clip(R[:,1], top, max(bot-ch, top)); z = np.linspace(1,1.05,len(F)); O = []
    for i,f in enumerate(F):
        c2, w2 = ch/z[i], cw/z[i]; M = np.float32([[w/w2,0,-(R[i,0]+(cw-w2)*sx)*w/w2],[0,h/c2,-(R[i,1]+(ch-c2)/2)*h/c2]]); O.append(cv2.warpAffine(f,M,(w,h),flags=cv2.INTER_AREA if w<cw else cv2.INTER_CUBIC,borderMode=cv2.BORDER_REPLICATE))
    return O
def grade(f, acc, i, first):
    x = f.astype(np.float32)/255; l = x.mean(2,keepdims=True); x = l+(x-l)*1.22; x = np.clip((x-.5)*1.08+.495,0,1); x = 1-(1-x)*(1-acc*.13*(1-l)**2)
    if i < 5: x = x+(.20 if first else .13)*(1-i/5)
    return (np.clip(x,0,1)*255).astype(np.uint8)
def main():
    D = Det(); print(D.n.get_providers()); names = sys.argv[3:] or list(CUTS); MEM = OUT/"track.json"; mem = json.loads(MEM.read_text()) if MEM.exists() else {}
    for n in names:
        acc = np.float32([int(ACC[n][j:j+2],16) for j in (4,2,0)])/255; seg = []
        for a,b,x in CUTS[n]:
            F = frames(a,b); k = f"{a}-{b}-{x}"
            if x is not None and k not in mem: mem[k] = track(D,F,x).round(4).tolist()
            seg.append((F, np.array(mem[k]) if x is not None else None))
        MEM.write_text(json.dumps(mem)); out = [n]
        for tag,w,h,ar,sx,jobs in (("",640,640,1,.5,(("",640,28),("-s",320,30))),("-w",1280,540,1280/540,.67,(("-w",1280,29),))):
            pr = [subprocess.Popen(["ffmpeg","-v","error","-y","-f","rawvideo","-pix_fmt","bgr24","-s",f"{w}x{h}","-r","25","-i","-","-vf",f"hqdn3d=2:1.5:4:4,scale={z}:-2:flags=lanczos,format=yuv420p","-c:v","libx264","-preset","slow","-crf",str(q),"-maxrate",f"{z*1.35:.0f}k","-bufsize",f"{z*2.7:.0f}k","-profile:v","main","-g","75","-movflags","+faststart","-an",str(OUT/f"{n}{t}.mp4")],stdin=subprocess.PIPE) for t,z,q in jobs]
            for F,P in seg:
                for i,f in enumerate(crop(F,P,ar,w,h,sx)):
                    o = grade(f,acc,i,F is seg[0][0]).tobytes()
                    for p in pr: p.stdin.write(o)
            for p in pr: p.stdin.close(); p.wait()
            out += [f"{t or 'v'}={ (OUT/f'{n}{t}.mp4').stat().st_size//1024}KB" for t,_,_ in jobs]
        print(*out, f"{sum(len(s[0]) for s in seg)/25:.1f}s", flush=True)
if __name__ == "__main__": main()

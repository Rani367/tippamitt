import subprocess,glob,os,sys,re,numpy as np,soundfile as sf,torch,pickle
from feats import *
from near import cost
SR=16000
def model(p):
    n=Net(48);n.load_state_dict(torch.load(p));n.eval();return n
def score(n,x):
    with torch.no_grad():z=n(norm(logmel(torch.tensor(x[None],dtype=torch.float32))))[0,0].numpy()
    return np.convolve(np.concatenate([[-20,-20],z]),np.ones(3)/3,"valid")
HEY={'hey','hay','hi','heya','ey','hate','ok','okay','hae','haye','k'}
def best(ws):
    """smallest cost of the name after a greeting, and where it ends"""
    o=(9.,None)
    for i in range(min(5,len(ws))):
        if re.sub('[^a-z]','',ws[i][0].lower()) not in HEY:continue
        for k in range(1,min(6,len(ws)-i)+1):
            c=cost(" ".join(w for w,_ in ws[i:i+k]));full=c
            if full<o[0]-1e-6:o=(full,ws[i+k-1][1])
    return o
out={}
for name,p in(("w1","w1.pt"),("w5","w5.pt"),("wA","wA.pt")):
    if not os.path.exists(p):continue
    n=model(p);S=[];D={}
    for k in("new","hey","like","nat","acc"):
        for f in sorted(glob.glob(f"full_{k}/*.wav")):
            x,_=sf.read(f,dtype="float32");z=score(n,x);D[(k,f)]=[];last=-999
            idx=np.where(z>-4)[0];
            for i in idx:
                if i-last>100:
                    t=i*.02;pk=float(z[i:i+40].max());a=max(0,int((t-1.7)*SR));q=f"seg_sw/{name}_{len(S):05d}.wav";os.makedirs("seg_sw",exist_ok=True);sf.write(q,x[a:int((t+2.5)*SR)],SR,subtype="PCM_16");S.append(q);D[(k,f)].append((q,pk,t-a/SR))
                last=i
    T={}
    for i in range(0,len(S),300):
        for l in subprocess.run(["../swift/times",*S[i:i+300]],capture_output=True,text=True).stdout.splitlines():
            a=l.split("\t");T[a[0]]=[(m[1],float(m[2])) for w in a[1:] for m in[re.match(r"(.*)=[\d.]+-([\d.]+)$",w)] if m]
    out[name]={k:[(pk,at,*best(T.get(q,[]))," ".join(w for w,_ in T.get(q,[]))) for q,pk,at in v] for k,v in D.items()}
    pickle.dump(out,open("sweep.pkl","wb"));print(name,len(S),flush=True)

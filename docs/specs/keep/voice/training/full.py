# the whole chain as shipped: Rust detector -> SpeechTranscriber with word times -> Rust name check
import subprocess,glob,os,sys,re,numpy as np,soundfile as sf
from scipy.signal import fftconvolve
from train import load,trim,rir,color
SR=16000;r=np.random.default_rng(31);W="../target/release/wake";B="../keep/hey-tippamitt.bin"
def prep(files,tag,pad):
    d=f"full_{tag}";os.makedirs(d,exist_ok=True);o=[]
    for f in files:
        if os.path.getsize(f)<8000:continue
        a=load(f)
        if pad:a=np.concatenate([np.zeros(int(1.5*SR),"f4"),trim(a),np.zeros(SR,"f4")])
        s=np.sqrt((a[a!=0]**2).mean())
        if pad or r.random()<.5:a=fftconvolve(a,rir(r))[:len(a)]
        a=a+color(len(a),r)*s*10**(-r.uniform(12,30)/20);a=a/np.abs(a).max()*10**(-r.uniform(3,25)/20)
        p=f"{d}/{os.path.basename(f)}";sf.write(p,a,SR,subtype="PCM_16");o.append(p)
    return o
def fires(files,th):
    o={}
    for i in range(0,len(files),200):
        for l in subprocess.run([W,B,"fires",str(th),*files[i:i+200]],capture_output=True,text=True).stdout.splitlines():
            f,t=l.split("\t");o[f]=[float(x) for x in t.strip("[]").split(",") if x.strip()]
    return o
def check(F,tag):
    """Which fires the second stage takes for the name."""
    d=f"seg_{tag}";os.makedirs(d,exist_ok=True);S=[]
    for f,ts in F.items():
        x,_=sf.read(f)
        for t in ts:
            a=max(0,int((t-1.7)*SR));p=f"{d}/{len(S):05d}.wav";sf.write(p,x[a:int((t+2.5)*SR)],SR,subtype="PCM_16");S.append((p,f,t-a/SR))
    out="";
    for i in range(0,len(S),300):out+=subprocess.run(["../swift/times",*[p for p,_,_ in S[i:i+300]]],capture_output=True,text=True).stdout
    T={l.split("\t")[0]:" ".join(w.rsplit("=",1)[0] for w in l.split("\t")[1:]) for l in out.splitlines()}
    N={l.split("\t")[0]:l.split("\t")[1] for l in subprocess.run([W,B,"names"],input=out,capture_output=True,text=True).stdout.splitlines()}
    res=[]
    for p,f,at in S:
        m=re.match(r"Some\(([\d.]+)\)",N.get(p,""));end=float(m[1]) if m else None
        res.append((f,end is not None,end is not None and -.9<=end-at<=.6,T.get(p,""),None if end is None else end-at))
    return res
g=lambda p:sorted(glob.glob(p));NAT=re.compile("Daniel|Karen|Moira|Rishi|Samantha|Tessa|Aman|Tara")
sets={"new":(prep(g("../data/fresh/n_*.wav"),"new",0),),"hey":(prep(g("../data/fresh/h_*.wav"),"hey",1),),"like":(prep(g("data/say/c_*.wav"),"like",1),),
 "nat":(prep([f for f in g("data/say/a_en*.wav")+g("data/say/p_*.wav") if NAT.search(f)],"nat",1),),"acc":(prep(g("data/say/a_ac_*.wav"),"acc",1),)}
H=sum(sf.info(f).duration for f in sets["new"][0])/3600;print(f"new speech {H:.2f} h")
for th in map(float,sys.argv[1:]):
    print("== threshold",th)
    for k,(fs,) in sets.items():
        F=fires(fs,th);R=check(F,k+str(th));n=sum(map(len,F.values()));ok1={f for f,a,_,_,_ in R if a};ok2={f for f,_,b,_,_ in R if b}
        if k=="new":print(f"  other speech: {n/H:.0f} checks/h, taken for the name {sum(a for _,a,_,_,_ in R)} -> with the time as well {sum(b for _,_,b,_,_ in R)} ({sum(b for _,_,b,_,_ in R)/H:.2f}/h)",[t[:50] for _,_,b,t,_ in R if b][:6])
        else:
            print(f"  {k}: {len(fs)} clips, detector {100*sum(bool(v) for v in F.values())/len(fs):.0f}%, after the check {100*len(ok1)/len(fs):.0f}%, with the time as well {100*len(ok2)/len(fs):.0f}%",[t[:40] for _,_,b,t,_ in R if b][:8] if k in("hey","like") else "")
        if k=="nat":
            L=[e for _,_,_,_,e in R if e is not None];print("     end of the name minus the fire: 5%% %.2f median %.2f 95%% %.2f"%tuple(np.percentile(L,[5,50,95])))

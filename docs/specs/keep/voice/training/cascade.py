# both stages, on the same material as evalw.py: python cascade.py w2.pt
import sys,os,glob,subprocess,numpy as np,soundfile as sf
os.environ.setdefault("CH","64")
from scipy.signal import fftconvolve
import re,torch
from train import load,trim,rir,color
from feats import *
from near import cost
from strip import split,wer,N
from texts import CMDS
net=Net(int(os.environ["CH"]));net.load_state_dict(torch.load(sys.argv[1]));net.eval()
def score(x):
    with torch.no_grad():z=net(norm(logmel(torch.tensor(x[None],dtype=torch.float32))))[0,0].numpy()
    return np.convolve(np.concatenate([[-20,-20],z]),np.ones(3)/3,"valid")          # as the Rust code does it
def fires(z,th):
    o=[];last=-999
    for i in np.where(z>th)[0]:
        if i-last>100:o.append(i)
        last=i
    return o
def asr(items,tag):
    d=f"cas_{tag}";os.makedirs(d,exist_ok=True);fs=[]
    for i,x in enumerate(items):
        f=f"{d}/{i:04d}.wav";sf.write(f,x/(np.abs(x).max()+1e-6)*.5,SR,subtype="PCM_16");fs.append(f)
    if not fs:return []
    out=subprocess.run(["swift/asr","transcriber","en-US",*fs],capture_output=True,text=True).stdout.splitlines()
    return [l.split("\t")[4] if l.count("\t")>=4 else "" for l in out]
r=np.random.default_rng(5);g=lambda p:sorted(glob.glob(p));NEG=[];H=0
for f in g("data/say/n_*.wav")+g("data/say/s_*.wav"):
    a=load(f)
    if len(a)<SR:continue
    H+=len(a)/SR/3600;x=fftconvolve(a,rir(r))[:len(a)] if r.random()<.5 else a
    NEG.append((x*10**(-r.uniform(0,25)/20)+r.normal(size=len(x))*10**(-r.uniform(50,80)/20)).astype("f4"))
ZN=[score(x) for x in NEG]
ELO=re.compile("Eddy|Flo|Grandma|Grandpa|Reed|Rocko|Sandy|Shelley|Albert|Fred|Junior|Kathy|Ralph")
POS=[f for f in g("data/say/a_enc_*.wav") if os.path.getsize(f)>8000]
def scene(f,noise):
    a=trim(load(f));x=np.concatenate([np.zeros(SR,"f4"),a,np.zeros(SR//2,"f4")])
    x=fftconvolve(x,rir(r))[:len(x)];return (x+color(len(x),r)*np.sqrt((a**2).mean())*10**(-noise/20)).astype("f4")
P=[(f,scene(f,15)) for f in POS];ZP=[score(x) for _,x in P]
print(f"{H:.2f} h of other speech; {len(P)} requests of the kind 'Hey Tippamitt, ...' in a room with noise at 15 dB")
TP=asr([x for _,x in P],"p")
for th in map(float,sys.argv[2:]):
    F=[(k,i) for k,z in enumerate(ZN) for i in fires(z,th)]
    T=asr([NEG[k][max(0,i*320-int(1.7*SR)):i*320+3*SR] for k,i in F],f"n{th}")
    left=[t for t in T if t and cost(t)<=2.7]
    hit=[bool(fires(z,th)) for z in ZP];nat=[not ELO.search(f) for f,_ in P]
    both=[h and cost(t)<=2.7 for h,t in zip(hit,TP)]
    m=lambda v,w:100*np.mean([x for x,y in zip(v,w) if y]);rob=[not n for n in nat]
    print(f"th {th}: false alone {len(F)} ({len(F)/H:.2f}/h), after the check {len(left)} ({len(left)/H:.2f}/h) | heard alone: natural {m(hit,nat):.0f}% robotic {m(hit,rob):.0f}%, after the check: natural {m(both,nat):.0f}% robotic {m(both,rob):.0f}%")
    print("   what got through:",left[:6])
    lag=[]
ok=[min(wer(N(split(t)[0]),N(c)) for c in CMDS)<=.2 for (f,_),t in zip(P,TP) if t];print("requests clean after cutting the name from the text:",sum(ok),"of",len(ok))

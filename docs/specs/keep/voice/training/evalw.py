from scipy.signal import fftconvolve
import glob,sys,numpy as np,torch,re,os
from train import load,trim,rir,color
from feats import *
torch.set_num_threads(3)
net=Net(int(os.environ.get("CH","64")));net.load_state_dict(torch.load(sys.argv[1]));net.eval()
def score(x):
    with torch.no_grad():return net(norm(logmel(torch.tensor(x[None],dtype=torch.float32))))[0].numpy()
def smooth(z):return np.convolve(z,np.ones(3)/3,"same")
r=np.random.default_rng(5)
COND={"clean":(0,None),"room":(1,None),"room+noise 10 dB":(1,10),"room+noise 5 dB":(1,5)}
def cond(a,c):
    x=np.concatenate([np.zeros(SR//2,"f4"),a,np.zeros(SR//2,"f4")])
    if c[0]:x=fftconvolve(x,rir(r))[:len(x)]
    if c[1] is not None:x=x+color(len(x),r)*np.sqrt((a**2).mean())*10**(-c[1]/20)
    return (x+r.normal(size=len(x))*1e-4).astype("f4")
def peaks(files,h,c):return np.array([smooth(score(cond(trim(load(f)),c))[h]).max() for f in files if os.path.getsize(f)>8000])
def tops(z,gap=100):
    # the highest answer of every wake-up, at least two seconds apart
    z=z.copy();o=[]
    while True:
        i=int(z.argmax());v=z[i]
        if v<-6:return o
        o.append((v,i));z[max(0,i-gap):i+gap]=-99
g=lambda p:sorted(glob.glob(p))
ELO=re.compile("Eddy|Flo|Grandma|Grandpa|Reed|Rocko|Sandy|Shelley|Albert|Fred|Junior|Kathy|Ralph")
NEG=g("data/say/n_*.wav")+g("data/say/s_*.wav");Z=[];H=0
for f in NEG:
    a=load(f)
    if len(a)<SR:continue
    H+=len(a)/SR/3600;x=fftconvolve(a,rir(r))[:len(a)] if r.random()<.5 else a
    x=(x*10**(-r.uniform(0,25)/20)+r.normal(size=len(x))*10**(-r.uniform(50,80)/20)).astype("f4");Z.append(score(x))
print(f"other speech: {H:.2f} h, {len(NEG)} files")
for h,k,name in((0,"a","Hey Tippamitt"),(1,"b","Hey Tip")):
    print("==",name);T=np.sort([v for z in Z for v,_ in tops(smooth(z[h]))])[::-1]
    E=g(f"data/say/{k}_en_*.wav")+g(f"data/say/{k}_enc_*.wav");nat=[f for f in E if not ELO.search(f)];elo=[f for f in E if ELO.search(f)];acc=g(f"data/say/{k}_ac_*.wav")
    if k=="a":nat=g("data/say/p_*.wav")
    CF=g("data/say/c_*.wav");P={c:(peaks(nat,h,v),peaks(elo,h,v),peaks(acc,h,v)) for c,v in COND.items()};cf=peaks([f for f in CF],h,COND["clean"])
    # thresholds at a given number of false alarms in all the other speech
    for fa in(2.,.5,0):
        k0=int(fa*H);th=float(T[k0])+1e-3;n=int((T>th).sum())
        print(f" th {th:.1f}: {n} false in {H:.1f} h ({n/H:.2f}/h), look-alikes {np.mean(cf>th):.1%} of {len(cf)}")
        for c,(a,b,d) in P.items():print(f"   {c:18} heard: natural voices {np.mean(a>th):.1%} ({len(a)})  robotic {np.mean(b>th):.1%} ({len(b)})  foreign {np.mean(d>th):.1%} ({len(d)})")

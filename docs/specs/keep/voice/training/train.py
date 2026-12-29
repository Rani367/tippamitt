import glob,numpy as np,soundfile as sf,torch,torch.nn as nn,torch.nn.functional as F,random,sys,time,os
from scipy.signal import resample_poly,fftconvolve
from multiprocessing import Pool
from feats import *
from vary import vary
torch.set_num_threads(3)
def load(f):
    a,r=sf.read(f,dtype="float32")
    if a.ndim>1:a=a.mean(1)
    if r==24000:a=resample_poly(a,2,3).astype("f4")
    if r==48000:a=resample_poly(a,1,3).astype("f4")
    return a
def trim(a):
    n=160;e=np.sqrt(np.convolve(a**2,np.ones(n)/n,"same"));k=np.where(e>e.max()*.03)[0]
    return a[max(0,k[0]-320):k[-1]+1600] if len(k) else a
def one(arg):
    f,seed,copies=arg;r=np.random.default_rng(seed);a=trim(load(f))
    if len(a)>SR*6.5 and "pp/" in f:return []      # did not end by itself: babble
    out=[]
    for i in range(copies):
        p=2**r.uniform(-.3,1.15);v=float(np.clip(1+(p-1)*r.uniform(.05,.35)+r.uniform(-.06,.06),.82,1.35))
        out.append((np.clip(vary(a,p,v,r.uniform(.8,1.3)),-1,1)*32767).astype("i2"))
    out.append((np.clip(a,-1,1)*32767).astype("i2"));return out
def pool(files,copies):
    with Pool(4) as P:return [x for l in P.imap(one,[(f,i,copies) for i,f in enumerate(files)],8) for x in l]
def rir(r):
    t=r.uniform(.08,.6);n=int(SR*t);h=r.normal(size=n)*np.exp(-6.9*np.arange(n)/n);h*=r.uniform(.05,.6)/np.sqrt((h**2).sum());h[0]=1;return h.astype("f4")
def color(n,r):
    X=np.fft.rfft(r.normal(size=n));f=np.maximum(np.fft.rfftfreq(n),1e-3);X*=f**(-r.uniform(0,1)) ;x=np.fft.irfft(X,n);return (x/x.std()).astype("f4")
L=int(SR*2.8)
def scene(a,neg,r,pos):
    """One window: maybe earlier speech, the clip, maybe more after it. Returns samples and where the clip starts."""
    x=np.zeros(L,"f4");st=int(r.uniform(.05,1.0)*SR) if pos else 0
    if pos and r.random()<.35:          # somebody talked before
        n=neg[r.integers(len(neg))].astype("f4")/32768;k=max(0,st-int(r.uniform(.05,.35)*SR))
        if k and len(n)>k:o=r.integers(0,len(n)-k);x[:k]=n[o:o+k]*r.uniform(.3,1)
    a=a.astype("f4")/32768
    if not pos and len(a)>L:o=r.integers(0,len(a)-L);a=a[o:]
    m=min(len(a),L-st);x[st:st+m]+=a[:m]
    if r.random()<.6:
        h=rir(r);x=fftconvolve(x,h)[:L].astype('f4')
    s=np.sqrt((x**2).mean())+1e-6
    q=r.random()
    if q<.55:x=x+color(L,r)*s*10**(-r.uniform(2,30)/20)
    elif q<.75:
        b=sum((lambda n,o:np.resize(n[o:],L))(neg[k].astype("f4")/32768,0) for k in r.integers(0,len(neg),3));x=x+b/(b.std()+1e-6)*s*10**(-r.uniform(5,25)/20)
    if r.random()<.3:                    # cheap microphones
        from scipy.signal import butter,lfilter
        b,aa=butter(2,[r.uniform(80,300)/8000,r.uniform(3400,7500)/8000],"band");x=lfilter(b,aa,x).astype("f4")
    x=x/(np.abs(x).max()+1e-6)*10**(-r.uniform(3,40)/20)
    return (x+color(L,r)*10**(-r.uniform(55,85)/20)).astype('f4'),st        # every microphone hisses
def main(pos_a,pos_b,conf,prose,tag,steps,soft=()):
    r=np.random.default_rng(0);net=Net(int(os.environ.get("CH","64")));print(tag,"params",sum(p.numel() for p in net.parameters()),len(pos_a),len(pos_b),len(conf),len(prose),flush=True)
    opt=torch.optim.AdamW(net.parameters(),2e-3,weight_decay=1e-3);sch=torch.optim.lr_scheduler.OneCycleLR(opt,4e-3,total_steps=steps)
    hard=[];t0=time.time()
    for it in range(steps):
        X=[];K=[];S=[]
        for i in range(96):
            q=i%8
            if q in(0,1):a,k=pos_a[r.integers(len(pos_a))],0
            elif q==2:a,k=pos_b[r.integers(len(pos_b))],1
            elif q in(3,4):a,k=conf[r.integers(len(conf))],2
            else:a,k=prose[r.integers(len(prose))],3
            x,s=scene(a,prose,r,k<3);X.append(x);K.append(k);S.append(s)
        x=torch.tensor(np.stack(X),dtype=torch.float32);K=torch.tensor(K);S=torch.tensor(S)
        with torch.no_grad():
            m=norm(logmel(x))
            for j in range(len(m)):       # SpecAugment
                if r.random()<.4:o=r.integers(0,NM-6);m[j,o:o+r.integers(1,6)]=m[j].mean()
        y=net(m);T=y.shape[-1];t=torch.arange(T)[None]*.02
        st=(S/SR)[:,None]
        loss=0
        for h in(0,1):
            z=y[:,h];p=K==h
            win=(t>st+.35)&(t<st+(1.7 if h==0 else 1.1))
            zp=z.masked_fill(~win,-1e4);top=zp[p].topk(3,-1)[0].mean(-1);loss=loss+F.softplus(-top).mean()*1.0
            before=z[p].masked_fill((t>st+.25)[p],-1e4).max(-1)[0];loss=loss+F.softplus(before).mean()*.3
            n=~p
            if h==1:n=n&(K!=0)             # "Hey Tippamitt" may well count as "Hey Tip"
            zn=z[n].topk(5,-1)[0];loss=loss+F.softplus(zn).mean()*2.0
        opt.zero_grad();loss.backward();nn.utils.clip_grad_norm_(net.parameters(),2.);opt.step();sch.step()
        if it and it%1000==0:net.eval();torch.save(net.state_dict(),f'{tag}_{it}.pt');net.train()
        if it%200==0:print(it,round(loss.item(),3),round(time.time()-t0),flush=True)
    net.eval();torch.save(net.state_dict(),f"{tag}.pt")
def cached(name,files,copies):
    p=f"pool_{name}.npz"
    if os.path.exists(p):
        z=np.load(p);return np.split(z["x"],z["cut"])
    o=pool(files,copies);np.savez(p,x=np.concatenate(o),cut=np.cumsum([len(a) for a in o])[:-1]);return o
if __name__=="__main__":
    g=lambda p:sorted(glob.glob(p));k=int(sys.argv[2]);tag=sys.argv[1]
    t=time.time();A,B=[open(f"good_{c}.lst").read().split()for c in"ab"];C=g("data/pp/c_*.wav");P=g("data/ph/*.wav")
    D=open("good_d.lst").read().split();pa,pb,co,pr=cached("d",D,4)+cached("a1",A[::3],1),cached("b2",B,2),cached("c",C,2),cached("p",P,1);print("pools",round(time.time()-t),flush=True)
    print(len(D));main(pa,pb,co,pr,tag,k)

import numpy as np
from scipy.signal import resample_poly
from fractions import Fraction
N=1024;H=128;W=np.hanning(N+1)[:-1]
def stft(x):
    x=np.pad(x,(N//2,N));n=(len(x)-N)//H+1
    return np.fft.rfft(np.lib.stride_tricks.sliding_window_view(x,N)[::H][:n]*W)
def env(X,l=40):
    c=np.fft.irfft(np.log(np.abs(X)+1e-6));c[:,l:-l+1]=0;return np.fft.rfft(c).real
def stretch(X,rate):
    # phase vocoder, output STFT with len/rate frames
    t=np.arange(0,len(X)-1,rate);i=t.astype(int);a=(t-i)[:,None];M=np.abs(X);P=np.angle(X)
    mag=(1-a)*M[i]+a*M[i+1];om=2*np.pi*H*np.arange(X.shape[1])/N
    dp=P[i+1]-P[i]-om;dp-=2*np.pi*np.round(dp/2/np.pi);ph=np.cumsum(om+dp,0);return mag*np.exp(1j*ph)
def istft(Y):
    o=np.zeros(len(Y)*H+N);w=np.zeros_like(o);f=np.fft.irfft(Y)*W
    for i in range(len(Y)):o[i*H:i*H+N]+=f[i];w[i*H:i*H+N]+=W**2
    return (o/np.maximum(w,.1))[N//2:-N]
def vary(x,p,f,tempo):
    """Pitch by p, vocal tract by f, speed by tempo, each on its own."""
    X=stft(x);E=env(X);white=X/np.exp(E)
    q=Fraction(p).limit_denominator(24);p=float(q)
    y=istft(stretch(white,tempo/p));y=resample_poly(y,q.denominator,q.numerator)
    Y=stft(y);k=np.linspace(0,len(E)-1,len(Y)).astype(int);b=np.arange(E.shape[1])/f
    R=np.stack([np.interp(b,np.arange(E.shape[1]),e) for e in E[k]]);z=istft(Y*np.exp(R))
    return (z*np.sqrt((x**2).mean()/max((z**2).mean(),1e-12))).astype("f4")
if __name__=="__main__":
    import soundfile as sf,sys,time
    a,r=sf.read("ph/6.wav");a=resample_poly(a,2,3)
    t=time.time()
    for i,(p,f,s) in enumerate([(1,1,1),(1.8,1.18,1),(1.4,1.1,1.2),(.85,.92,.9),(2.2,1.3,1)]):sf.write(f"t3/vary{i}.wav",vary(a,p,f,s),16000)
    print(time.time()-t)

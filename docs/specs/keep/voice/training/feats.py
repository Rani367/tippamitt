import numpy as np,torch,torch.nn as nn,torch.nn.functional as F
SR=16000;HOP=160;WIN=400;NFFT=512;NM=32
def mel():
    f=lambda m:700*(10**(m/2595)-1);g=lambda h:2595*np.log10(1+h/700)
    e=f(np.linspace(g(100),g(7600),NM+2));b=np.fft.rfftfreq(NFFT,1/SR);M=np.zeros((NM,len(b)))
    for i in range(NM):M[i]=np.maximum(0,np.minimum((b-e[i])/(e[i+1]-e[i]),(e[i+2]-b)/(e[i+2]-e[i+1])))
    return (M/M.sum(1,keepdims=True)).astype("f4")
MEL=torch.tensor(mel());HANN=torch.hann_window(WIN,periodic=False)
def logmel(x):# (B,T)->(B,NM,frames)
    fr=x.unfold(-1,WIN,HOP)*HANN;P=torch.fft.rfft(fr,NFFT).abs()**2
    m=torch.log(P@MEL.T+1e-7)               # B,frames,NM
    return m.transpose(1,2)
def norm(m,a=0.01):
    lvl=m.mean(1);o=torch.empty_like(lvl);s=lvl[:,:10].mean(1)
    for t in range(lvl.shape[1]):
        s=s+a*(lvl[:,t]-s) if t else s;o[:,t]=s
    return (m-o[:,None])/4
class Block(nn.Module):
    def __init__(s,a,b,k,d):
        super().__init__();s.k=(k-1)*d;s.dw=nn.Conv1d(a,a,k,dilation=d,groups=a,bias=False);s.pw=nn.Conv1d(a,b,1,bias=False);s.bn=nn.BatchNorm1d(b);s.res=a==b
    def forward(s,x):
        y=F.relu(s.bn(s.pw(s.dw(F.pad(x,(s.k,0))))));return x+y if s.res else y
class Net(nn.Module):
    """Causal: 32 mel -> conv stride 2 -> 6 separable blocks -> 2 logits every 20 ms. Sees ~1.6 s."""
    def __init__(s,c=64):
        super().__init__();s.inp=nn.Conv1d(NM,c,5,stride=2,bias=False);s.b0=nn.BatchNorm1d(c)
        s.bl=nn.ModuleList([Block(c,c,9,d) for d in(1,1,2,2,4,1)]);s.out=nn.Conv1d(c,2,1)
    def forward(s,x):
        x=F.relu(s.b0(s.inp(F.pad(x,(4,0)))))
        for b in s.bl:x=b(x)
        return s.out(x)

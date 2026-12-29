import torch,numpy as np,subprocess,sys
from feats import *
from train import load
n=Net(64);n.load_state_dict(torch.load(sys.argv[1]));n.eval()
a=load("data/say/a_enc_DanielEnglishUK_1.wav")
with torch.no_grad():z=n(norm(logmel(torch.tensor(a[None]))))[0].numpy()
k=np.array([[float(x) for x in l.split()] for l in subprocess.run(["target/release/wake",sys.argv[2],"dump","data/say/a_enc_DanielEnglishUK_1.wav"],capture_output=True,text=True).stdout.splitlines()])
p=np.stack([np.convolve(np.concatenate([[-20,-20],z[h]]),np.ones(3)/3,"valid") for h in(0,1)],1);m=min(len(p),len(k));print(len(p),len(k),"largest difference",np.abs(p[3:m]-k[3:m]).max(),"range",p.min(),p.max())

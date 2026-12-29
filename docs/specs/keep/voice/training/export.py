import torch,numpy as np,sys,os
from feats import *
c=int(os.environ.get("CH","64"));net=Net(c)
if sys.argv[1]!="random":net.load_state_dict(torch.load(sys.argv[1]))
net.eval();o=[np.array([c],"f4")]
def fold(w,bn):# w: out,in,k
    g=(bn.weight/torch.sqrt(bn.running_var+bn.eps)).detach();return w.detach()*g[:,None,None],(bn.bias-bn.running_mean*g).detach()
w,b=fold(net.inp.weight,net.b0);o+=[w.permute(0,2,1).numpy().ravel(),b.numpy()]
for k in net.bl:
    o.append(k.dw.weight.detach()[:,0].T.numpy().ravel());w,b=fold(k.pw.weight,k.bn);o+=[w[:,:,0].numpy().ravel(),b.numpy()]
o+=[net.out.weight.detach()[:,:,0].numpy().ravel(),net.out.bias.detach().numpy()]
np.concatenate(o).astype("<f4").tofile(sys.argv[2]);print(sum(len(x) for x in o)*4,"bytes")

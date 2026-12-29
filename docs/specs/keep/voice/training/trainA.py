# MEASUREMENT ONLY. Uses Apple voices, whose licence does not allow this in a product. Never ship these weights.
from train import *
HELD=re_=__import__("re").compile("Moira|Rishi|Tessa|TaraE")
if __name__=="__main__":
    g=lambda p:[f for f in sorted(glob.glob(p)) if os.path.getsize(f)>8000]
    D=open("good_d.lst").read().split();A=[f for f in g("data/say/a_*.wav")+g("data/say/p_*.wav") if not HELD.search(f)]
    B=[f for f in g("data/say/b_*.wav") if not HELD.search(f)];C=[f for f in g("data/say/c_*.wav") if not HELD.search(f)]
    N=[f for f in g("data/say/n_*.wav") if not HELD.search(f)][1::3]
    print(len(A),len(B),len(C),len(N),flush=True)
    sa=cached("sa",A,8);sb=cached("sb",B,3);sc=cached("sc",C,3);sn=[x for l in N for x in [(load(l)*32767).astype("i2")] for x in np.array_split(x,max(1,len(x)//(SR*6)))]
    pa=cached("d",D,4)+cached("a1",[],1);pb,co,pr=cached("b2",[],2),cached("c",[],2),cached("p",[],1)
    main(pa[::3]+sa,pb[::2]+sb,co[::2]+sc,pr+sn,"wA",int(sys.argv[1]))

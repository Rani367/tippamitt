import re,unicodedata
CL={}
for i,g in enumerate(["td","pbfv","mn","kgcq","szxj","lr","h","w"]):
    for c in g:CL[c]="tpmkslhw"[i]
def skel(t):
    t=unicodedata.normalize("NFKD",t.lower());o=[]
    for w in re.findall(r"[a-z0-9]+",t)[:7]:
        w=w.replace("th","t").replace("ph","f").replace("ck","k").replace("sh","s").replace("ch","s").replace("wh","w")
        for c in w:
            k=CL.get(c)
            if k and (not o or o[-1]!=k or c in "h"):o.append(k)
    return "".join(o)
def cost(text,name="htpmt"):
    """Fewest changes that turn the beginning of the text into the name. Vowels do not count, and neither do t and d."""
    s=skel(text)[:9];d=list(range(len(name)+1));best=d[-1]
    for i,x in enumerate(s,1):
        p,d[0]=d[0],i*.7
        for j,y in enumerate(name,1):p,d[j]=d[j],min(d[j]+.7,d[j-1]+1,p+(x!=y))
        best=min(best,d[-1])
    return best
if __name__=="__main__":
    import numpy as np,random
    from texts import *
    A=[l.rstrip("\n").split("\t")[4] for l in open("asr_a.tsv")];C=[l.rstrip("\n").split("\t") for l in open("asr_c.tsv")];C=[c[4] for c in C if c[4]]
    r=random.Random(1);P=[" ".join(p.split()[k:k+12]) for p in r.sample(prose(BASE+"/book"),3000) for k in[r.randrange(max(1,len(p.split())-5))]]
    a,c,p=[np.array([cost(t) for t in X]) for X in(A,C,P)]
    for th in(0,.7,1,1.4,1.7,2,2.4,2.7,3):print(th,"name kept %.0f%%"%(100*(a<=th).mean()),"look-alikes let through %.0f%%"%(100*(c<=th).mean()),"other speech let through %.0f%%"%(100*(p<=th).mean()))
    print([t for t,x in zip(A,a) if x>2][:12])

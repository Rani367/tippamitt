import re,sys
from near import cost,skel
from texts import CMDS
N=lambda s:re.sub(r"[^a-z0-9 ]","",s.lower().replace("three","3").replace("o'clock","oclock")).split()
def wer(a,b):
    d=list(range(len(b)+1))
    for i,x in enumerate(a,1):
        p,d[0]=d[0],i
        for j,y in enumerate(b,1):p,d[j]=d[j],min(d[j]+1,d[j-1]+1,p+(x!=y))
    return d[-1]/max(1,len(b))
def ed(a,b):
    d=list(range(len(b)+1))
    for i,x in enumerate(a,1):
        p,d[0]=d[0],i
        for j,y in enumerate(b,1):p,d[j]=d[j],min(d[j]+1,d[j-1]+1,p+(x!=y))
    return d[-1]
def split(text):
    """The first words that sound most like the name, and the rest. Punctuation after a word is a small hint."""
    w=text.split();best=(9,0)
    for k in range(1,min(6,len(w))+1):
        head=" ".join(w[:k]);c=ed(skel(head),"htpmt")-(.6 if w[k-1][-1] in ",.!?" else 0)+.05*k
        best=min(best,(c,k))
    return " ".join(w[best[1]:]),best[0]
if __name__=="__main__":
    ok=n=0;bad=[]
    for l in open("asr_a.tsv"):
        t=l.rstrip("\n").split("\t")[4]
        if not t:continue
        rest,c=split(t);e,cmd=min((wer(N(rest),N(x)),x) for x in CMDS);raw=min(wer(N(t),N(x)) for x in CMDS);n+=1
        if e<=.2:ok+=1
        else:bad.append((round(e,2),t,"->",rest))
    print("command clean after the name is cut from the text:",ok,"of",n);print(*bad[:25],sep="\n")

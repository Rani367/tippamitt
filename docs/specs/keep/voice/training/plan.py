import random
from texts import *
r=random.Random(11);V=open("t3/good.txt").read().split()+["default"]*3
A=["Hey Tippamitt.","Hey Tippamitt!","Hey, Tippamitt.","Hey Tippa mitt.","Hey Tippamit.","Hey Tipamitt?","Hey Tippuh mitt."]
B=["Hey Tip.","Hey Tip!","Hey, Tip.","Hey Tipp.","Hey Tip?"]
L=[]
def add(k,i,t):L.append(f"{k}_{i}\t{r.choice(V)}\t{r.randrange(10**6)}\t{r.uniform(.5,1.0):.2f}\t{t}")
def cont(p):return p if r.random()<.55 else p[:-1]+r.choice([", "," "])+r.choice(CMDS)+"."
for i in range(1500):
    add("a",i,cont(r.choice(A)));add("b",i,cont(r.choice(B)));c=r.choice(CONF);add("c",i,c if r.random()<.7 else c[:-1]+", "+r.choice(CMDS)+".")
open("data/pp/l.tsv","w").write("\n".join(L))

import subprocess,random,re
from concurrent.futures import ThreadPoolExecutor
from texts import *
from gen_more import V
r=random.Random(77)
HEY="""Hey, have you seen my keys?|Hey, can you pick up some milk on the way home?|Hey Tom, are you coming tonight?|Hey, that's not what I meant.|Hey guys, welcome back to the channel.|Hey, it's me. Call me back when you can.|Hey, take a look at this.|Hey Timmy, dinner is ready.|Hey, turn that down, will you?|Hey, don't touch that.|Hey, to be honest I don't mind.|Hey Mum, it's Peter.|Okay, tip number two, always taste it first.|Okay, take a minute.|Okay, pull the tape off and commit the change.|Hey, did Pam meet you at the station?|Hey, the permit came through.|Hey, Kate, put on your mittens.|Hi, this is Tim from the pet shop.|Hey Siri, set a timer for ten minutes.|Okay Google, play some jazz.|Alexa, what time is it?|Hey, pass me the oven mitt.|Hey, what a pity.|Okay, today we commit to a plan.|Hey, two people met me there.|Hey, I'll be there in a minute.|Hey, deep in it there's a problem.|Okay, top it with cream.|Hey, that depends a bit.""".split("|")
P=prose(BASE+"/reference")+prose(BASE+"/edition-guide")+prose(BASE+"/cargo");r.shuffle(P);J=[]
VO=V+["Fred","Alice","Thomas","Anna","Mónica","Luciana"]
for i in range(150):
    t=[*P[i*7:i*7+7],r.choice(HEY)];r.shuffle(t);v=VO[i%len(VO)];J.append((v,r.choice((165,185,205)),"  ".join(t),f"data/fresh/n_{i:03d}.wav"))
for i,h in enumerate(HEY):
    for v in r.sample(V,4):J.append((v,r.choice((165,190,210)),h,f"data/fresh/h_{i:02d}_{re.sub('[ ()]','',v)}.wav"))
def run(j):
    v,rate,t,f=j
    for _ in range(2):
        try:subprocess.run(["nice","say","-v",v,"-r",str(rate),"-o",f,"--data-format=LEI16@16000",t],timeout=60,stderr=subprocess.DEVNULL);return
        except subprocess.TimeoutExpired:pass
if __name__=="__main__":
    with ThreadPoolExecutor(3) as e:list(e.map(run,J))
    print(len(J))

import subprocess,random,re,os
from concurrent.futures import ThreadPoolExecutor
from texts import CMDS
r=random.Random(9);V=["Daniel (English (UK))","Karen","Moira (English (Ireland))","Rishi (English (India))","Samantha (English (US))","Tessa (English (South Africa))","Aman (English (India))","Tara (English (India))"]
J=[]
for v in V:
    for rate in(145,170,195,215):
        for i,t in enumerate(["Hey Tippamitt.","Hey Tippa mitt.","Hey, Tippamitt, "+r.choice(CMDS)+".","Hey Tippa mitt, "+r.choice(CMDS)+"."]):
            J.append((v,rate,t,f"data/say/p_{re.sub('[ ()]','',v)}_{rate}_{i}.wav"))
def run(j):
    v,rate,t,f=j
    for _ in range(2):
        try:subprocess.run(["nice","say","-v",v,"-r",str(rate),"-o",f,"--data-format=LEI16@16000",t],timeout=30,stderr=subprocess.DEVNULL);return
        except subprocess.TimeoutExpired:pass
if __name__=="__main__":
  with ThreadPoolExecutor(3) as e:list(e.map(run,J))
  print(len(J))

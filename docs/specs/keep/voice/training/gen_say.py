import subprocess,random,os,re,sys
from concurrent.futures import ThreadPoolExecutor
from texts import *
r=random.Random(7)
out=subprocess.run(["say","-v","?"],capture_output=True,text=True).stdout
NOV="Bad News|Bahh|Bells|Boing|Bubbles|Cellos|Good News|Jester|Organ|Superstar|Trinoids|Whisper|Wobble|Zarvox".split("|")
V=[]
for l in out.splitlines():
    m=re.match(r"(.+?)\s{1,}([a-z]{2,3}_\w+)\s+#",l)
    if m and m[1].strip() not in NOV:V.append((m[1].strip(),m[2]))
V=sorted(set(V));EN=[v for v in V if v[1].startswith("en")]
OTH=[v for v in V if v[1][:2] in("es","fr","de","it","pt","ja","he","nl","sv","da","nb","fi","pl","cs","ro","hi","el","tr") and "(" not in v[0]]
print(len(EN),len(OTH),EN,OTH)
jobs=[]
def add(f,v,rate,t):jobs.append((f,v,rate,t))
for k,ph in (("a","Hey Tippamitt"),("b","Hey Tip")):
    for v,l in EN:
        for i,rate in enumerate((150,185,225)):
            add(f"data/say/{k}_en_{v}_{i}",v,rate,ph+".")
            add(f"data/say/{k}_enc_{v}_{i}",v,rate,ph+", "+r.choice(CMDS)+".")
    for v,l in OTH:
        for i,rate in enumerate((150,185)):add(f"data/say/{k}_ac_{v}_{i}",v,rate,ph+".")
for i,c in enumerate(CONF):
    for v,l in r.sample(EN,8):add(f"data/say/c_{i}_{v}",v,r.choice((160,185,210)),c)
P=prose(BASE+"/book");r.shuffle(P);S=salad(1200,r)
# long files, 8 sentences, each voice in turn
def chunks(L,n):
    for i in range(0,len(L),n):yield " ".join(L[i:i+n])
n=int(sys.argv[1])
for i,t in enumerate(list(chunks(P,8))[:n]):v=EN[i%len(EN)][0];add(f"data/say/n_{i:04d}_{v}",v,r.choice((160,180,200,220)),t)
for i,t in enumerate(chunks(S,8)):v=EN[i%len(EN)][0];add(f"data/say/s_{i:04d}_{v}",v,180,t)
def run(j):
    f,v,rate,t=j;f=re.sub(r"[ ()]","",f)+".wav"
    if not os.path.exists(f): 
      try:
        subprocess.run(["nice","say","-v",v,"-r",str(rate),"-o",f,"--data-format=LEI16@16000",t],check=False,stderr=subprocess.DEVNULL,timeout=40)
      except subprocess.TimeoutExpired: print("hung",f,flush=True)
with ThreadPoolExecutor(3) as e:list(e.map(run,jobs))
print("done",len(jobs))

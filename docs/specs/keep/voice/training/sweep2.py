import pickle,re,numpy as np,itertools,soundfile as sf,glob
O=pickle.load(open("sweep.pkl","rb"));H=sum(sf.info(f).duration for f in glob.glob("full_new/*.wav"))/3600
HELD=re.compile("Moira|Rishi|Tessa|TaraE")
for m,D in O.items():
    print("==",m,"(never heard in training: only four voices count)" if m=="wA" else "")
    R=[]
    for th in(-4,-3,-2,-1,0,1,2,3):
        for c in(1.0,1.4,1.7,2.0,2.4,2.7):
            def ok(v):return any(pk>th and co<=c+1e-6 and en is not None and -1.0<=en-at<=.7 for pk,at,co,en,_ in v)
            q={}
            for k in("new","hey","like","nat","acc"):
                I=[(f,v) for (kk,f),v in D.items() if kk==k and (k!="nat" or m!="wA" or HELD.search(f))]
                q[k]=(sum(ok(v) for _,v in I),len(I))
            chk=sum(pk>th for (kk,_),v in D.items() if kk=="new" for pk,*_ in v)/H
            R.append((th,c,q["nat"][0]/q["nat"][1],q["acc"][0]/q["acc"][1],q["hey"][0]/q["hey"][1],q["like"][0]/q["like"][1],q["new"][0]/H,chk))
    # the best recall for every bound on "Hey ..." sentences that get through
    for lim in(.01,.03,.05,.08,.12,.2,.3):
        b=max((x for x in R if x[4]<=lim),key=lambda x:x[2]);print("  hey-sentences <=%2d%%: th %d cost %.1f | natural %.0f%% foreign %.0f%% | hey %.1f%% look-alikes %.1f%% | in %.1f h of new speech with 94 hey/h: %.1f/h | %.0f checks/h"%(100*lim,b[0],b[1],100*b[2],100*b[3],100*b[4],100*b[5],H,b[6],b[7]))

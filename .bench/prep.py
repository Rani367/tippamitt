import glob,io,json,os,random
import pyarrow.parquet as pq
from PIL import Image
b=os.path.dirname(os.path.abspath(__file__)); rows=[]
for p in sorted(glob.glob(b+"/models/Hcompany/WebClick/test-*.parquet")):
    f=pq.ParquetFile(p); i=0
    for t in f.iter_batches(batch_size=64,columns=["bucket"]):
        for r in t.to_pylist(): rows.append((p,i,r["bucket"])); i+=1
rnd=random.Random(20261228); pick=[]
for k in sorted({r[2] for r in rows}): pick+=rnd.sample([r for r in rows if r[2]==k],80)
rnd.shuffle(pick); want={(p,i):n for n,(p,i,_) in enumerate(pick)}; out=[None]*len(pick)
for p in {p for p,_ in want}:
    i=0
    for t in pq.ParquetFile(p).iter_batches(batch_size=32):
        for r in t.to_pylist():
            n=want.get((p,i)); i+=1
            if n is None: continue
            im=Image.open(io.BytesIO(r["image"])).convert("RGB"); s=min(1,(1.19e6/(im.width*im.height))**.5)
            if s<1: im=im.resize((round(im.width*s),round(im.height*s)),Image.LANCZOS)
            im.save(f"{b}/webclick/{n:03}.png"); out[n]=dict(n=n,q=r["instruction"],box=r["bbox"],bucket=r["bucket"],size=im.size)
json.dump(out,open(b+"/webclick/index.json","w")); print(len(out),"samples; sizes",sorted({tuple(o["size"]) for o in out})[:4],"...")

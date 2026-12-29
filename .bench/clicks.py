"""Click accuracy on the fixed WebClick sample. usage: clicks.py PORT MODEL LABEL [FROM] [TO]. Resumes; safe to stop."""
import base64,http.client,json,os,re,statistics,sys,time
b=os.path.dirname(os.path.abspath(__file__)); port,model,label=int(sys.argv[1]),sys.argv[2],sys.argv[3]
lo,hi=(int(sys.argv[4]) if len(sys.argv)>4 else 0),(int(sys.argv[5]) if len(sys.argv)>5 else 240)
S=json.load(open(b+"/webclick/index.json")); path=f"{b}/results/clicks-{label}.jsonl"
done={json.loads(l)["n"]:json.loads(l) for l in open(path)} if os.path.exists(path) else {}
schema={"type":"object","additionalProperties":False,"required":["x","y"],"properties":{"x":{"type":"integer","minimum":0,"maximum":1000},"y":{"type":"integer","minimum":0,"maximum":1000}}}
with open(path,"a") as out:
    for s in S[lo:hi]:
        if s["n"] in done: continue
        im=base64.b64encode(open(f"{b}/webclick/{s['n']:03}.png","rb").read()).decode()
        body=dict(model=model,temperature=0,max_tokens=60,chat_template_kwargs={"enable_thinking":False},response_format={"type":"json_schema","json_schema":{"name":"p","strict":True,"schema":schema}},
          messages=[{"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,"+im}},{"type":"text","text":f"Locate the one element to click for this instruction, and return its centre as JSON with x and y normalised to 0-1000 of the image width and height.\nInstruction: {s['q']}"}]}])
        c=http.client.HTTPConnection("127.0.0.1",port,timeout=300); t=time.perf_counter(); c.request("POST","/v1/chat/completions",json.dumps(body),{"Content-Type":"application/json"}); r=c.getresponse(); d=r.read(); dt=time.perf_counter()-t
        if r.status!=200: sys.exit(f"HTTP {r.status} {d[:600]}")
        txt=json.loads(d)["choices"][0]["message"]["content"] or ""; m=re.search(r'"x"\s*:\s*(\d+).*?"y"\s*:\s*(\d+)',txt,re.S)
        x,y=(int(m[1])/1000,int(m[2])/1000) if m else (-1,-1); bx=s["box"]; rec=dict(n=s["n"],ok=bx[0]<=x<=bx[2] and bx[1]<=y<=bx[3],x=x,y=y,s=dt,bucket=s["bucket"],raw=None if m else txt[:200]); done[s["n"]]=rec; out.write(json.dumps(rec)+"\n"); out.flush()
R=[v for v in done.values() if lo<=v["n"]<hi]; k=sum(r["ok"] for r in R); n=len(R); p=k/n; h=1.96*(p*(1-p)/n)**.5
print(f"{label}: {k}/{n} = {100*p:.1f}% (95% about +/-{100*h:.1f}) p50 {statistics.median(r['s'] for r in R):.2f}s unparsed {sum(r['raw'] is not None for r in R)}",{u:f"{sum(r['ok'] for r in R if r['bucket']==u)}/{sum(r['bucket']==u for r in R)}" for u in sorted({r['bucket'] for r in R})})

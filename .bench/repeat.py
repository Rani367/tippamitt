"""Does temperature 0 give the same integers every time? usage: repeat.py PORT MODEL LABEL [ITEMS] [REPEATS]"""
import base64,collections,http.client,json,os,re,sys
b=os.path.dirname(os.path.abspath(__file__)); port,model,label=int(sys.argv[1]),sys.argv[2],sys.argv[3]; N=int(sys.argv[4]) if len(sys.argv)>4 else 12; K=int(sys.argv[5]) if len(sys.argv)>5 else 6
S=json.load(open(b+"/webclick/index.json"))[-N:]; I={"type":"integer","minimum":0,"maximum":1000}
def ask(content,schema):
    c=http.client.HTTPConnection("127.0.0.1",port,timeout=300); c.request("POST","/v1/chat/completions",json.dumps(dict(model=model,temperature=0,max_tokens=120,chat_template_kwargs={"enable_thinking":False},response_format={"type":"json_schema","json_schema":{"name":"p","strict":True,"schema":schema}},messages=[{"role":"user","content":content}])),{"Content-Type":"application/json"})
    return json.loads(json.loads(c.getresponse().read())["choices"][0]["message"]["content"])
pt={"type":"object","additionalProperties":False,"required":["x","y"],"properties":{"x":I,"y":I}}; big=0; split=0; worst=0
for s in S:
    im=base64.b64encode(open(f"{b}/webclick/{s['n']:03}.png","rb").read()).decode(); A=[ask([{"type":"image_url","image_url":{"url":"data:image/png;base64,"+im}},{"type":"text","text":f"Locate the one element to click, and return its centre as JSON with x and y normalised to 0-1000.\nInstruction: {s['q']}"}],pt) for _ in range(K)]
    d=max(max(a[k] for a in A)-min(a[k] for a in A) for k in "xy"); split+=d>0; big+=d>10; worst=max(worst,d)
print(f"{label}: clicks that varied {split}/{N}, moved more than 1% of the screen {big}/{N}, largest move {worst/10:.1f}%",flush=True)
def refs(j,style):
    want=[1000+(j+o)*37 for o in(0,7,20)]
    if style=="int": q,item,exp="as integers, without the r",{"type":"integer"},want
    else: q,item,exp="exactly as shown",{"type":"string","pattern":"^r[0-9]{1,5}$"},[f"r{w}" for w in want]
    got=ask([{"type":"text","text":"Elements:\n"+"\n".join(f'r{1000+i*37} button "Item {i}"' for i in range(60))+f"\nReturn the refs of Item {j}, Item {j+7} and Item {j+20}, in that order, {q}."}],{"type":"object","additionalProperties":False,"required":["refs"],"properties":{"refs":{"type":"array","minItems":3,"maxItems":3,"items":item}}})["refs"]
    return got==exp,exp,got
for style in("int","ref"):
    R=[(j,*refs(j,style)) for j in range(0,30,3) for _ in range(K)]; by=collections.defaultdict(set)
    for j,ok,e,g in R: by[j].add(str(g))
    print(f"{label}: {style} copies exact {sum(r[1] for r in R)}/{len(R)}, items whose answer varied {sum(len(v)>1 for v in by.values())}/{len(by)}",[(e,g) for _,ok,e,g in R if not ok][:3],flush=True)

"""How long a conversation fits? usage: room.py PORT MODEL LABEL"""
import http.client,json,sys
port,model,label=int(sys.argv[1]),sys.argv[2],sys.argv[3]; out=[]
for n in(8000,12000,15000,24000,31000):
    text="\n".join(f'r{i} button "Item {i}"' for i in range(n//9))
    c=http.client.HTTPConnection("127.0.0.1",port,timeout=300); c.request("POST","/v1/chat/completions",json.dumps(dict(model=model,temperature=0,max_tokens=4,chat_template_kwargs={"enable_thinking":False},messages=[{"role":"user","content":text+"\nSay ok."}])),{"Content-Type":"application/json"}); r=c.getresponse(); d=json.loads(r.read())
    out.append(f"{d['usage']['prompt_tokens']} ok" if r.status==200 else f"~{n} refused")
    if r.status!=200: break
print(f"{label}: room", "; ".join(out),flush=True)

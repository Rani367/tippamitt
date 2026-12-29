"""Pick the right element from a realistic screen: ref alone, or name then ref. usage: lookup.py PORT MODEL LABEL"""
import http.client,json,random,sys,time,statistics
port,model,label=int(sys.argv[1]),sys.argv[2],sys.argv[3]; rnd=random.Random(5)
P="Dana Whitfield|Sam Okafor|Priya Raman|Leo Marchetti|Mina Sato|Tomás Rivera|Ines Laurent|Jonah Beck|Aisha Karim|Viktor Hahn".split("|")
S="Design review moved to Friday|Invoice 4471 is due|Lunch on Thursday?|Budget draft v3|Travel plan for Lisbon|Contract comments|Launch checklist|Photos from the offsite|Interview feedback|Server maintenance tonight".split("|")
F="Budget 2027.xlsx|Budget 2026.xlsx|Launch plan.pages|Launch plan (old).pages|Team photo.heic|Lease agreement.pdf|Lease agreement signed.pdf|Notes.txt|Roadmap.key|Expenses.csv".split("|")
def mail(start):
    r=start; L=[]; T=[]
    def el(role,name,extra=""):
        nonlocal r; r+=rnd.randint(1,3); L.append(f'r{r} {role} "{name}"{extra}'); return f"r{r}",name
    L.append('SCREEN app="Mail" window "Inbox"\n[toolbar]')
    for n in("New message","Archive","Delete","Flag","Search"): x=el("button",n); T.append((f"press {n} in the toolbar",x))
    L.append('[list "Messages"]')
    for p,s in zip(rnd.sample(P,8),rnd.sample(S,8)):
        x=el("row",f"{p}, {s}"); T.append((f"open the message from {p}",x))
        L.append(f'[row "{p}"]'); 
        for a in("Reply","Delete","Mark as unread"): x=el("button",a); T.append((f"press {a} for the message from {p}",x))
    return "\n".join(L),T
def files(start):
    r=start; L=['SCREEN app="Finder" window "Documents"\n[sidebar]']; T=[]
    for n in("Recents","Applications","Desktop","Documents","Downloads"): r+=rnd.randint(1,3); L.append(f'r{r} row "{n}"'); T.append((f"go to {n}",(f"r{r}",n)))
    L.append('[list "Files"]')
    for n in rnd.sample(F,10):
        r+=rnd.randint(1,3); L.append(f'r{r} row "{n}"'); T.append((f"select the file {n}",(f"r{r}",n)))
        r+=1; L.append(f'r{r} button "More actions for {n}"'); T.append((f"open more actions for {n}",(f"r{r}",f"More actions for {n}")))
    return "\n".join(L),T
ref={"type":"string","pattern":"^r[0-9]{1,5}$"}
def ask(tree,task,style):
    props={"r":ref} if style=="ref" else {"name":{"type":"string","maxLength":80},"r":ref}
    schema={"type":"object","additionalProperties":False,"required":list(props),"properties":props}
    how="Reply with its ref." if style=="ref" else "Reply with its exact name, then its ref."
    b=dict(model=model,temperature=0,max_tokens=80,chat_template_kwargs={"enable_thinking":False},response_format={"type":"json_schema","json_schema":{"name":"t","strict":True,"schema":schema}},messages=[{"role":"system","content":"You pick the one screen element that does what the user asks. "+how},{"role":"user","content":tree+"\n\nUSER: "+task}])
    c=http.client.HTTPConnection("127.0.0.1",port,timeout=300); t=time.perf_counter(); c.request("POST","/v1/chat/completions",json.dumps(b),{"Content-Type":"application/json"}); d=json.loads(c.getresponse().read()); return json.loads(d["choices"][0]["message"]["content"]),time.perf_counter()-t
cases=[]
for i in range(8):
    tree,T=(mail if i%2==0 else files)(rnd.randint(0,900)); names={l.split(" ")[0]:l.split('"')[1] for l in tree.split("\n") if l.startswith("r")}
    cases+=[(tree,names,*t) for t in rnd.sample(T,6)]
for style in("ref","name+ref"):
    ok=caught=silent=0; ts=[]; bad=[]
    for tree,names,task,(want,name) in cases:
        a,t=ask(tree,task,style); ts.append(t); good=a["r"]==want; ok+=good
        if not good:
            mismatch=style!="ref" and names.get(a["r"])!=a["name"]; caught+=mismatch; silent+=not mismatch; bad.append((task,name,a))
    print(f"{label} {style:8} right {ok}/{len(cases)}  wrong but caught by the name check {caught}  wrong and silent {silent}  p50 {statistics.median(ts):.2f}s",bad[:3],flush=True)

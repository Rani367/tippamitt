"""Does the conversation survive the short requests between its steps? Usage: cache.py PORT MODEL LABEL [STEPS] [ROWS_PER_STEP] [ROWS_AT_FIRST]
Repeats what the owner's engine log showed on 31 December 2026: a conversation that grows from 4K to 16K tokens, and after each
step a separate look at a picture or a check. Prints, per step, what came from the cache and the time to the first token. Synthetic text only."""
import base64,sys,statistics
argv=sys.argv; sys.argv=[sys.argv[0],sys.argv[1],sys.argv[2],sys.argv[3],"0"]
from steps import call,tree,png,SYS,REFS,PT,rnd,ref
label=argv[3]; steps=int(argv[4]) if len(argv)>4 else 12; rows_per=int(argv[5]) if len(argv)>5 else 45; first=int(argv[6]) if len(argv)>6 else 70
CHECK="You check whether a task is done. Answer with refs only.\n"+"\n".join(f"Check {i}: look at line {i} and compare it with what was asked." for i in range(40))
msgs=[{"role":"system","content":SYS},{"role":"user","content":"SCREEN\n"+tree(first)}]
late=[];good=n=0
for s in range(steps):
    want=ref[0]-rnd.randint(4,30)
    ask=f"\nUSER: click the element with ref r{want}, then focus r{want-3}, and say what you did in one short sentence."
    if s: msgs.append({"role":"user","content":"RESULT ok\nSCREEN\n"+tree(rows_per)+ask})
    else: msgs[-1]["content"]+=ask
    m=call(msgs,REFS); msgs.append({"role":"assistant","content":m["txt"]})
    import json
    try: refs=[x["ref"] for x in json.loads(m["txt"])["steps"]]
    except Exception: refs=[]
    n+=1; good+=refs[:2]==[f"r{want}",f"r{want-3}"]
    # What the app does between two steps: it looks at a picture in a prompt of its own, and it checks something.
    x,y=rnd.randint(300,1200),rnd.randint(100,780); b=base64.b64encode(png(1376,864,(x,y,x+90,y+36))).decode()
    k=call([{"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,"+b}},{"type":"text","text":"Return the centre of the red button, with x and y normalised to 0-1000."}]}],PT)
    c=call([{"role":"system","content":CHECK},{"role":"user","content":"SCREEN\n"+tree(150)+f"\nReturn r{ref[0]-5} twice."}],REFS)
    if s: late.append(m["ttft"])
    print(f'{label:14s} step {s:2d} in {m["prompt"]:6d} cached {m["cached"] or 0:6d} ttft {m["ttft"]:5.2f}s total {m["total"]:5.2f}s | look {k["ttft"]:4.2f}s, check of {c["prompt"]} {c["ttft"]:4.2f}s',flush=True)
print(f'{label:14s} SUM ttft of the steps {sum(late):.1f}s, median {statistics.median(late):.2f}s, worst {max(late):.2f}s, refs right {good}/{n}')

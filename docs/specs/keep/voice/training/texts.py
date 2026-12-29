import random,re,glob,html,os
CMDS="open Safari|what's the weather like|turn it down a bit|send Sam the report|close this tab|play some music|find my invoice from March|move my three o'clock to Friday|make a note about the car|switch to dark mode|scroll down|take a screenshot|reply to Dana|set a timer|are you there|I need some help|open my calendar and add lunch|empty the trash|rename this file|stop that".split("|")
CONF="""Hey Tim.|Hey Tom.|Hey Kip.|Hey Pip.|Hey Chip.|Hey Siri.|Hey Tina.|Hey Pippa.|Hey Pippa met him.|Hey, tip it over.|Hey, tipping is extra.|Hey, tip the waiter.|Hey typical.|Hey Tiffany.|Hey Philip.|Hey Tipper.|Hey, take a mitt.|Hey, stop it.|Hey, skip it.|Hey, clip a mitt on.|Hey, permit it.|Hey, submit it.|Hey, admit it.|Hey, zip up a bit.|Hey, it's a hit.|Hey, kitty.|Hey Timothy.|Hey teacher.|Hey, tip of the day.|Hate it.|I hate a tip.|Eight tips.|They tipped him.|Hay tipped over.|A tip for you.|Hey deep in it.|Hey dip a mitt.|The tip of my mitt.|Say tip.|Say it.|Pay a tip.|Heavy mitt.|He tipped a bit.|Tippecanoe and more.|Hey, tap it.|Hey, type a bit.|Hey, tape a mitt.|Hey, top of it.|Hey Google.|Hey Alexa.|Hey Jarvis.|Hey there.|Hey.|Hey, what is it?|Hey, ship a kit.|Hey, equipment.|Tip a mint.|Hey, tip a cow.|Hey tippy toes.|Day trip limit.|Hey, trip a bit.|Hey, tick a bit.|Hey, chip a bit.|Hey, tip of the iceberg.|Hey, tip number three.|Wait, tip him.|Way to pay a tip.|OK, a tip.|Hey, taxi.|Hey Tibet.|Hey, to permit.|Hey, tip in it.""".split("|")
def prose(root):
    out=[]
    for f in sorted(glob.glob(root+"/**/*.html",recursive=True)):
        if os.path.basename(f) in("print.html","toc.html"):continue
        t=open(f,errors="ignore").read()
        for p in re.findall(r"<p>(.*?)</p>",t,re.S):
            p=re.sub(r"<[^>]+>","",p);p=html.unescape(p);p=re.sub(r"\s+"," ",p).strip()
            p=re.sub(r"[_{}<>\[\]|`*#&;=/\\]"," ",p)
            for s in re.split(r"(?<=[.!?]) +",p):
                w=s.split()
                if 5<=len(w)<=35 and sum(c.isalpha() or c.isspace() for c in s)/len(s)>.9:out.append(" ".join(w))
    return out
BASE=glob.glob(os.path.expanduser("~/.rustup/toolchains/*/share/doc/rust/html"))[0]
def salad(n,r):
    ws=[w.strip() for w in open("/usr/share/dict/words") if 2<len(w)<12]
    return [" ".join(r.choice(ws).lower() for _ in range(r.randint(6,12)))+"." for _ in range(n)]
if __name__=="__main__":
    a=prose(BASE+"/book");b=prose(BASE+"/reference")+prose(BASE+"/cargo")
    print(len(a),sum(len(s.split()) for s in a),len(b),sum(len(s.split()) for s in b)); print(a[:3],b[:3])
    print(sum("tip" in s.lower().split() for s in a))

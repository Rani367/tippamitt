"""Download approved files at a pinned revision, resume if interrupted, and verify each published SHA-256."""
import json,os,subprocess,sys,hashlib,urllib.request,urllib.parse,concurrent.futures as cf,threading
root=os.path.join(os.path.dirname(os.path.abspath(__file__)),"models"); lock=threading.Lock()
ALL=None; V="bartowski/Agent-Venus-35BA3B-GGUF"; H="bartowski/Hcompany_Holo4-35B-A3B-GGUF"
WANT=[("speech","handy-computer/parakeet-unified-en-0.6b-gguf",["parakeet-unified-en-0.6b-Q8_0.gguf"]),("speech","handy-computer/silero-vad-v6.2-gguf",["silero-vad-v6.2-F32.gguf"]),("speech","handy-computer/smart-turn-v3.2-gguf",["smart-turn-v3.2-Q8_0.gguf"]),("speech","gradium/phonon-31m-en",["model.q8.gguf","tokenizer.json","config.json","default-voice.safetensors"]),
("main","incoai/Qwen4-35B-A3B-DFlash2",ALL),("main",V,["mmproj-Agent-Venus-35BA3B-f16.gguf","Agent-Venus-35BA3B-IQ3_XXS.gguf"]),("data","datasets/Hcompany/WebClick",ALL),
("rival","trymirai/Qwen3.5-9B-M",ALL),("rival","nace-ai/Qwen3.5-9B-MLX",ALL),("rival",H,["mmproj-Hcompany_Holo4-35B-A3B-f16.gguf","Hcompany_Holo4-35B-A3B-IQ3_M.gguf"]),("rival","mlx-community/Holo4-35B-A3B-4bit",ALL)]
def get(u): return json.load(urllib.request.urlopen(urllib.request.Request(u,headers={"User-Agent":"model-fetch/1.0"}),timeout=60))
def plan():
    out=[]
    for grp,repo,names in WANT:
        d=repo.startswith("datasets/"); m=get(f"https://huggingface.co/api/{repo if d else 'models/'+repo}?blobs=true")
        fs=[f for f in m["siblings"] if (names is ALL or f["rfilename"] in names) and not f["rfilename"].startswith(("assets/",".git")) and not (repo.startswith("nace-ai/") and "/" in f["rfilename"])]
        assert names is ALL or len(fs)==len(names),(repo,names,[f["rfilename"] for f in m["siblings"]])
        for f in fs: out.append(dict(group=grp,repo=repo,rev=m["sha"],name=f["rfilename"],size=f.get("size") or 0,sha256=(f.get("lfs") or {}).get("sha256")))
    return out
def fetch(f):
    p=os.path.join(root,f["repo"].replace("datasets/",""),f["name"]); os.makedirs(os.path.dirname(p),exist_ok=True)
    def good(q):
        if not os.path.exists(q) or os.path.getsize(q)!=f["size"]: return False
        if not f["sha256"]: return True
        h=hashlib.sha256()
        with open(q,"rb") as fh:
            while b:=fh.read(1<<22): h.update(b)
        return h.hexdigest()==f["sha256"]
    if good(p): return "have",f
    u=f"https://huggingface.co/{f['repo']}/resolve/{f['rev']}/{urllib.parse.quote(f['name'])}"
    for _ in range(4):
        subprocess.run(["curl","-sSfL","--proto","=https","-A","model-fetch/1.0","--retry","5","-C","-","-o",p+".part",u])
        if good(p+".part"): os.rename(p+".part",p); return "ok",f
        if os.path.exists(p+".part") and os.path.getsize(p+".part")>=f["size"]: os.remove(p+".part")
    return "FAILED",f
fs=plan(); json.dump(fs,open(os.path.join(root,"manifest.json"),"w"),indent=1)
for r in dict.fromkeys(f["repo"] for f in fs): print(f"{sum(f['size'] for f in fs if f['repo']==r)/1e9:7.2f} GB  {r}  ({sum(1 for f in fs if f['repo']==r)} files)")
print(f"{sum(f['size'] for f in fs)/1e9:7.2f} GB total",flush=True)
assert sum(f["size"] for f in fs)<=86e9,"over the approved size"
if "--plan" not in sys.argv:
    with cf.ThreadPoolExecutor(4) as ex:
        for s,f in ex.map(fetch,fs): print(s,f["repo"],f["name"],flush=True)

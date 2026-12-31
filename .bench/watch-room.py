"""Prints twice a second what the engine and macOS say about memory. usage: watch-room.py PORT SECONDS"""
import subprocess,sys,time
sys.argv,a=[sys.argv[0],sys.argv[1],'0'],sys.argv
import importlib.util,http.client,json
def find(d,key):
    if isinstance(d,dict):
        if key in d: return d[key]
        d=list(d.values())
    if isinstance(d,list):
        for x in d:
            r=find(x,key)
            if r is not None: return r
last=None; t0=time.time()
while time.time()-t0<float(a[2]):
    try:
        c=http.client.HTTPConnection("127.0.0.1",int(a[1]),timeout=5); c.request("GET","/status"); d=json.loads(c.getresponse().read())
        v={k:find(d,k) for k in("host_available_bytes","host_headroom_bytes","host_held_back_bytes","host_spare_bytes","host_spare_reserve_bytes","memory_pressure","system_pressure")}
        v={k.replace("host_","").replace("_bytes",""):(round(x/(1<<20)) if isinstance(x,(int,float)) and x>4096 else x) for k,x in v.items()}
        v["macos"]=subprocess.run(["sysctl","-n","kern.memorystatus_vm_pressure_level"],capture_output=True,text=True).stdout.strip()
        if v!=last: print(f"{time.time()-t0:5.1f}",v,flush=True)
        last=v
    except Exception as e: sys.exit()
    time.sleep(0.5)

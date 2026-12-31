"""Holds memory as open apps would, so that the engine meets a Mac that is nearly full. usage: full-mac.py PORT LEAVE_MB, or PORT hold:MB for a fixed amount, which is the fair way to compare settings that need more or less themselves
Takes memory in steps until the engine sees no more than LEAVE_MB beyond what it leaves to macOS, and holds that until the engine is gone.
Never takes more than 8 GB, and lets go of a quarter as soon as macOS speaks of critical pressure."""
import http.client,json,os,subprocess,sys,time
port,fixed=int(sys.argv[1]),sys.argv[2].startswith('hold:'); amount=int(sys.argv[2].split(':')[-1]); held=[]; MB=1<<20
def find(d,key):
    if isinstance(d,dict):
        if key in d: return d[key]
        d=list(d.values())
    if isinstance(d,list):
        for x in d:
            r=find(x,key)
            if r is not None: return r
def room():
    c=http.client.HTTPConnection("127.0.0.1",port,timeout=10); c.request("GET","/status"); d=json.loads(c.getresponse().read())
    return {k:(find(d,k) or 0)/MB for k in("host_available_bytes","host_reserve_bytes","host_headroom_bytes")}
critical=lambda: subprocess.run(["sysctl","-n","kern.memorystatus_vm_pressure_level"],capture_output=True,text=True).stdout.strip()=="4"
r=room(); print("before",{k:round(v) for k,v in r.items()},flush=True)
while len(held)<32 and not critical():
    r=room()
    if len(held)*256>=amount if fixed else r["host_available_bytes"]-r["host_reserve_bytes"]<=amount: break
    # Random bytes, because macOS would press anything else together.
    held.append(bytearray(os.urandom(256*MB)))
print(f"holds {len(held)*256} MB",{k:round(v) for k,v in room().items()},flush=True)
while True:
    time.sleep(1)
    try: room()
    except Exception: sys.exit("the engine is gone, and so is this")
    if critical(): del held[-(len(held)//4 or 1):]; print("lets some go",flush=True)
    for b in held[::4]: b[0]=(b[0]+1)%256

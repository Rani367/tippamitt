import re,glob
R=[(r"margin-left","margin-inline-start"),(r"margin-right","margin-inline-end"),(r"padding-left","padding-inline-start"),(r"padding-right","padding-inline-end"),(r"border-left\b","border-inline-start"),(r"border-right\b","border-inline-end"),(r"text-align: left","text-align: start"),(r"text-align: right","text-align: end"),
(r"border-bottom-right-radius","border-end-end-radius"),(r"border-top-right-radius","border-start-end-radius"),(r"border-radius: 12px 0 0 12px","border-start-start-radius: 12px; border-end-start-radius: 12px")]
n=0
for f in glob.glob("src/**/*.css",recursive=True):
    if "gallery" in f or "guide.css" in f:continue
    s=open(f).read();o=s
    for a,b in R:s=re.sub(a,b,s)
    if "main/" in f or "controls/" in f:s=re.sub(r"(?<![\w-])right: ","inset-inline-end: ",s);s=re.sub(r"(?<![\w-])left: ","inset-inline-start: ",s)
    if s!=o:n+=1;open(f,"w").write(s)
print(n)

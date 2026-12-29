import json,sys
from math import comb
L=lambda n:{r['n']:r for r in map(json.loads,open(f'results/clicks-{n}.jsonl'))}
a,b=L(sys.argv[1]),L(sys.argv[2]); k=a.keys()&b.keys(); A=sum(a[i]['ok']>b[i]['ok'] for i in k); B=sum(b[i]['ok']>a[i]['ok'] for i in k); n=A+B
print(f"paired {len(k)}: {sys.argv[1]} {sum(a[i]['ok'] for i in k)}, {sys.argv[2]} {sum(b[i]['ok'] for i in k)}, only first {A}, only second {B}, p={min(1,2*sum(comb(n,j) for j in range(min(A,B)+1))/2**n) if n else 1:.2f}")

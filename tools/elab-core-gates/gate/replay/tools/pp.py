"""Print one declaration of a lean4export NDJSON file as text.
usage: pp.py EXPORT.ndjson NAME"""
import json, sys
if len(sys.argv) != 3:
    sys.stderr.write(__doc__ + "\n")
    sys.exit(2)
path, want = sys.argv[1], sys.argv[2]
names={0:''}; levels={0:'0'}; exprs={}
def nm(i): return names[i]
def lv(i): return levels[i]
def pp(i, d=0):
    e=exprs[i]; k=e[0]; v=e[1]
    if d>40: return '…'
    if k=='bvar': return f'#{v}'
    if k=='sort': return f'Sort({lv(v)})'
    if k=='const': return nm(v['name'])+('.{'+','.join(lv(u) for u in v['us'])+'}' if v['us'] else '')
    if k=='app': return f'({pp(v["fn"],d+1)} {pp(v["arg"],d+1)})'
    if k in('lam','forallE'):
        b={'default':'()','implicit':'{}','instImplicit':'[]','strictImplicit':'⦃⦄'}[v['binderInfo']]
        return f'{"λ" if k=="lam" else "Π"}{b[0]}{nm(v["name"])} : {pp(v["type"],d+1)}{b[1]}, {pp(v["body"],d+1)}'
    if k=='mdata': return pp(v['expr'],d)
    if k=='proj': return f'{pp(v["struct"],d+1)}.{v["idx"]}'
    return f'{k}:{v}'
with open(path) as f:
    for i,l in enumerate(f):
        if i==0: continue
        j=json.loads(l)
        if 'in' in j:
            v=j.get('str') or j.get('num'); p=names[v['pre']]; s=str(v.get('str', v.get('i')))
            names[j['in']]=(p+'.' if p else '')+s; continue
        if 'il' in j:
            k=[x for x in j if x!='il'][0]; v=j[k]
            levels[j['il']]= {'succ':lambda:f'({lv(v)}+1)','max':lambda:f'max({lv(v[0])},{lv(v[1])})','imax':lambda:f'imax({lv(v[0])},{lv(v[1])})','param':lambda:nm(v)}[k](); continue
        if 'ie' in j:
            k=[x for x in j if x!='ie'][0]; exprs[j['ie']]=(k,j[k]); continue
        if 'inductive' in j:
            for t in j['inductive']['types']+j['inductive']['ctors']:
                if nm(t['name'])==want: print(want, ':', pp(t['type'])); sys.exit(0)
            for r in j['inductive']['recs']:
                if nm(r['name'])==want: print(want, '[', ','.join(nm(x) for x in r['levelParams']), ']:', pp(r['type'])); sys.exit(0)

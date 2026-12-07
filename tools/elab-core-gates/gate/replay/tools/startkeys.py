"""The pool records and declarations of a lean4export NDJSON file up to a line.
usage: startkeys.py EXPORT.ndjson MAXLINE"""
import json, sys, bisect
if len(sys.argv) != 3:
    sys.stderr.write(__doc__ + "\n")
    sys.exit(2)
path, maxline = sys.argv[1], int(sys.argv[2])
exprs = {}; pre = {0:None}; nnames = 1; nexprs = 0; marks = []; decls = []
def names_of_decl(j):
    out=[]
    def common(o):
        out.append(o['name']); out.extend(o['levelParams'])
    k=[x for x in j if x not in('in','il','ie')][0]; o=j[k]; roots=[]
    if k in('def','thm','opaque'):
        common(o); out.extend(o['all']); roots=[o['type'],o['value']]
    elif k in('axiom','quot'):
        common(o); roots=[o['type']]
    else:
        for t in o['types']: common(t); out.extend(t['all']); out.extend(t['ctors']); roots.append(t['type'])
        for c in o['ctors']: common(c); out.append(c['induct']); roots.append(c['type'])
        for r in o['recs']:
            common(r); out.extend(r['all']); roots.append(r['type'])
            for ru in r['rules']: out.append(ru['ctor']); roots.append(ru['rhs'])
    return k,out,roots
with open(path) as f:
    for i,l in enumerate(f,1):
        if i==1: continue
        if i>maxline: break
        j=json.loads(l)
        if 'in' in j:
            v=j.get('str') or j.get('num'); pre[nnames]=v['pre']; nnames+=1; continue
        if 'il' in j: continue
        if 'ie' in j:
            k=[x for x in j if x!='ie'][0]; v=j[k]; ch=[]; nm=[]
            if k=='app': ch=[v['fn'],v['arg']]
            elif k in('lam','forallE'): ch=[v['type'],v['body']]; nm=[v['name']]
            elif k=='letE': ch=[v['type'],v['value'],v['body']]; nm=[v['name']]
            elif k=='mdata': ch=[v['expr']]
            elif k=='proj': ch=[v['struct']]; nm=[v['typeName']]
            elif k=='const': nm=[v['name']]
            exprs[nexprs]=(ch,nm); nexprs+=1; continue
        kind,nms,roots=names_of_decl(j)
        marks.append((nnames,nexprs)); decls.append((i,kind,nms,roots))
mn=[m[0] for m in marks]; me=[m[1] for m in marks]
seen_e=set(); seen_n=set()
for k,(line,kind,nms,roots) in enumerate(decls):
    key=k; why=None
    def nn(x):
        global key, why
        while x and x not in seen_n:
            seen_n.add(x); iv=bisect.bisect_right(mn,x)
            if iv<key: key=iv; why=('name',x)
            x=pre[x]
    for x in nms: nn(x)
    st=list(roots)
    while st:
        e=st.pop()
        if e in seen_e: continue
        seen_e.add(e); iv=bisect.bisect_right(me,e)
        if iv<key: key=iv; why=('expr',e)
        ch,nm=exprs[e]
        for x in nm: nn(x)
        st.extend(ch)
    if key<k: print(k,line,kind,'key',key,why)

# Reads saved The Blue Alliance event pages (one <year><code>.html each) from the folder given as the
# first argument and prints, per year, the median and 25th percentile of OPR over its 90th percentile.
# See EXECUTION_RANGE.md, part 1.
import re,json,glob,os,statistics as st,sys
def pct(v,q):
    v=sorted(v); k=(len(v)-1)*q; i=int(k); f=k-i
    return v[i] if i+1>=len(v) else v[i]+(v[i+1]-v[i])*f
out={}
for f in sorted(glob.glob(sys.argv[1]+'/*.html')):
    key=os.path.basename(f)[:-5]; y=key[:4]
    t=open(f,encoding='utf8',errors='replace').read()
    m=re.search(r"const coprs = JSON\.parse\('(.*?)'\);",t,re.S)
    if not m: continue
    try: c=json.loads(m.group(1).encode().decode('unicode_escape'))
    except Exception as e: print('bad',key,e); continue
    o=[x[1] for x in c.get('OPR',[])]
    if len(o)<24: continue
    p90=pct(o,.9)
    out.setdefault(y,[]).append((key,len(o),pct(o,.5)/p90,pct(o,.25)/p90,p90,max(o)))
res={}
for y,rows in sorted(out.items()):
    r50=[r[2] for r in rows]; r25=[r[3] for r in rows]
    res[y]=dict(events=len(rows),median_over_p90=round(st.mean(r50),3),p25_over_p90=round(st.mean(r25),3),lowest=round(min(r50),3),highest=round(max(r50),3),sd=round(st.pstdev(r50),3),keys=[r[0] for r in rows])
    print(y,{k:v for k,v in res[y].items() if k!='keys'})
json.dump(res,open('execution-range-events.json','w'),indent=1)

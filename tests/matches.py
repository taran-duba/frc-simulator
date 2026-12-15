"""Measure per-slot participation and same-seed reproducibility on a full package."""
import argparse
import collections
import json
import subprocess
import tempfile
from pathlib import Path
parser=argparse.ArgumentParser()
parser.add_argument('package',type=Path)
parser.add_argument('--cli',type=Path,default=Path('target/release/frc-sim'))
args=parser.parse_args()
s=json.loads((args.package/'season.json').read_text())
duration=sum(p['ticks'] for p in s['phases'])
total=sum(len(p['spawns']) for p in [s['piece'],*(s.get('extra_pieces') or [])])+sum(r['preload'] for r in s['robots'])+sum(g['stock'] for g in s.get('sources') or [])
assert len(s['robots'])==6
with tempfile.TemporaryDirectory(dir='work') as root:
    hashes={}
    ledgers={}
    for run,seed in enumerate([42,43,42]):
        dest=Path(root)/f'events-{run}.json'
        result=json.loads(subprocess.check_output([args.cli,'smoke','--package',args.package,'--seed',str(seed),'--events',dest]))
        events=json.loads(dest.read_text())
        assert result['conserved'] and result['completed'] and result['tick']==duration and len(events)==result['events']
        assert result['pieces']==total and result['robots']==6
        assert [sum(e['delta'] for e in events if e['side']==i) for i in range(2)]==result['score']
        slots={}
        for i,r in enumerate(s['robots']):
            counts=collections.Counter(e['kind'].split()[0] for e in events if e['robot']==i)
            slots[r['id']]=dict(counts)
        print(json.dumps(dict(package=args.package.name,seed=seed,slots=slots,
            **{k:result[k] for k in ['completed','config','tick','events','ledger','entries','robots','pieces','score','seconds','overruns']})),flush=True)
        assert hashes.setdefault(seed,result['ledger'])==result['ledger']
        assert ledgers.setdefault(seed,events)==events, "Repeated seed changed the full event sequence"
        assert all(e['id']==j and (not j or e['tick']>=events[j-1]['tick'])
                   and (e['piece'] is None or 0<=e['piece']<total)
                   and (e['robot'] is None or 0<=e['robot']<6)
                   for j,e in enumerate(events))
        assert all(c.get('Release',0)+c.get('Pickup',0)+c.get('Place',0)+c.get('Climb',0)>0 for c in slots.values())

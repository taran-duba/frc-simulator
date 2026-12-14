"""Field-only fixture. No season, gameplay or rules are implied."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys

root = Path('work/reef')
prepared = root/'prepared'
cli = sys.argv[1] if len(sys.argv)>1 else 'target/release/frc-sim'
cache = json.loads((prepared/'cache.json').read_text())
assert cache['source']=='91d026df043dc8b0f016f538a16e809b14eba26750ead709fea78a224cfd96e4'
parts = json.loads((prepared/'geometry.json').read_text())['parts']
# Section 5.8. Two labeled faces per polycarbonate panel. Fix indices
# across variants, without fitting a different face to each layout.
faces = [(162,160),(66,65),(108,106),(1542,1543),(1748,1747),(962,963),
         (893,894),(883,884),(938,939),(868,870),(921,923),(1143,1142),
         (284,282),(1527,1528),(1508,1507),(1181,1180),(1377,1375),
         (1254,1253),(1293,1291),(1383,1382),(1256,1257),(1369,1368)]
for variant, path in [('welded',root/'welded.json'),('andymark',root/'input/2025-reefscape-andymark.json')]:
    layout=json.loads(path.read_bytes())
    digest=hashlib.sha256(path.read_bytes()).hexdigest()
    field=[layout['field'][key] for key in ['length','width']]
    landmarks=[]
    offsets=[]
    for tag,(front,back) in enumerate(faces,1):
        name=f'FE-00083_ID{tag}'
        assert parts[front]['name']==parts[back]['name']==name
        landmarks.append(dict(tag=tag,part=front,back=back,name=name))
        xyz=next(t for t in layout['tags'] if t['ID']==tag)['pose']['translation']
        offsets.append([xyz[k]-(a+b)/2 for k,(a,b) in zip('xyz',zip(*parts[front]['box']))])
    spec=dict(field=field,variant=variant,cad_rotation=[0,0,0],
              cad_offset=[sum(row)/len(row) for row in zip(*offsets)],
              hidden_parts=['CORAL (GE-25500)','ALGAE (GE-25501)'],
              registration=dict(variant=variant,layout_sha256=digest,step_sha256=cache['source'],
                                geometry_sha256=cache['files'][0],landmarks=landmarks))
    dest=root/f'{variant}-alignment.json'
    dest.write_text(json.dumps(spec,indent=2))
    result=subprocess.run([cli,'check-registration','--prepared',prepared,'--alignment',dest,'--tags',path],capture_output=True,text=True)
    if not result.stdout: raise RuntimeError(result.stderr)
    r=json.loads(result.stdout)
    print(variant,digest,r['state'],r['count'],r['max_mm'],r['rms_mm'],r['max_degrees'],r['issues'])
    assert r['count']==22 and not r['unmatched_tags']
    assert [h['matches'] for h in r['hidden']]==[126,18]
    if variant=='welded':
        assert result.returncode==0 and r['state']=='aligned' and r['max_mm']<3
    else:
        assert result.returncode and r['state']=='failed' and len(r['issues'])==6

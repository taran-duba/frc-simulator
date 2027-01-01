"""Build the reference draft from a local verified FIRST assembly."""
from pathlib import Path
import json, hashlib, math, argparse
parser=argparse.ArgumentParser()
parser.add_argument('--draft4',action='store_true',help='Reproduce the frozen pre-chute regression')
parser.add_argument('--draft5',action='store_true',help='Reproduce chute-only regression')
parser.add_argument('--draft8',action='store_true',help='Reproduce original assessment policies')
parser.add_argument('--draft7',action='store_true',help='Reproduce the pre-assessment regression')
parser.add_argument('--draft9',action='store_true',help='Reproduce original bot policies before contact rules')
parser.add_argument('--draft10',action='store_true',help='Reproduce the initial structure-contact rules')
parser.add_argument('--draft11',action='store_true',help='Reproduce fixed-deadline scoring')
parser.add_argument('--draft12',action='store_true',help='Reproduce the historical unregistered fixture')
parser.add_argument('--draft14',action='store_true',help='Opt into explicit intermediate delivery')
parser.add_argument('--draft15',action='store_true',help='Add pin and catch fouls and the manual neutral zone staging box')
parser.add_argument('--draft16',action='store_true',help='draft15 plus the G303 robot starting line')
parser.add_argument('--draft17',action='store_true',help='draft16 plus robot construction limits and rung-by-rung climbers')
parser.add_argument('--draft18',action='store_true',help='draft17 plus shuttling to the alliance zone and robot automation at its default (on)')
parser.add_argument('--draft19',action='store_true',help='draft18 plus bots staying on their half in AUTO (G403)')
options=parser.parse_args()
legacy=options.draft4
root=Path('work')
for file,digest in {
'field.step':'2ad90e42f2c2db0fab5b22bb65aa0851089e414d568d4ebd127624fa230c7671',
'manual.html':'3e96b803b56fe88c6698ba1d2fc2ff2e253857071552a2f0446e753f0a46250a',
'tags.json':'315f71b1cfd7291a656f99fb4a8762d4fe4a31019a9784ec674119c0ea727f5a'}.items():
    if hashlib.sha256((root/file).read_bytes()).hexdigest()!=digest:
        raise ValueError('Review changed source '+file)
parts=json.loads((root/'prepared/geometry.json').read_text())['parts']
tags=json.loads((root/'tags.json').read_text())['tags']
L,W=16.541,8.069
def center(part):
    x,y,z=[(a+b)/2 for a,b in zip(*part['box'])]
    return [L/2-x,W/2-y,z]
errors=[]
for t in tags:
    pos=list(t['pose']['translation'].values())
    candidates=[center(p) for p in parts if f"-ID{t['ID']}-Vinyl:" in p['name']]
    errors.append(min(math.dist(pos,p) for p in candidates))
print('Vinyl centroid residual, mm',len(errors),max(errors)*1000)
if max(errors)>.003 or len(errors)!=32:
    raise ValueError('unregistered layout')
s=json.loads(Path('seasons/range.json').read_text())
s.update(id='rebuilt-fuel-study',revision='draft4',stations=[],rules=[],hidden_parts=['GE-26900: Fuel'],manual='FIRST REBUILT HTML 2026-04-22 SHA256 3e96b803b56fe88c6698ba1d2fc2ff2e253857071552a2f0446e753f0a46250a',variant='WPILib v2026.2.2 welded',field=[L,W],cad_offset=[L/2,W/2,0],cad_rotation=[0,0,math.pi],blocks=[],targets=[],robots=[],phases=[],coverage=[])
def phase(id,seconds,control='Drive',active='Both',count=False):
    s['phases'].append(dict(id=id,ticks=seconds*100,control=control,active=active,count_entries=count))
if not legacy:
    s.update(revision='draft5',sources=[])
phase('auto',20,'Auto',count=True)
phase('assessment',3,'Coast',count=True)
phase('transition',10)
for i in range(4):
    phase('shift'+str(i+1),25,active=['Trailer','Leader'][i%2])
phase('endgame',30)
phase('settle',3,'Coast')
spawns=[]
s['piece']=dict(id='fuel',radius=.075,mass=.215,friction=.6,bounce=.38,spawns=spawns)
for side in range(2):
    def point(x,y,z):
        return [round(v,6) for v in ([L-x,W-y,z] if side else [x,y,z])]
    def block(x,y,z,a,b,c,pitch=0):
        s['blocks'].append(dict(id='block'+str(len(s['blocks'])),center=point(x,y,z),size=[a,b,c],pitch=-pitch if side else pitch))
    hub=4.6256
    block(hub,W/2,.76,1.19,1.19,1.52)
    s['targets'].append(dict(id=['blue','red'][side],side=side,center=point(hub,W/2,1.83),radius=.45,approach=[round(math.pi*side+a,5) for a in [.85,0,-.85]],points=1,return_to=point(5.6,W/2,.45),return_velocity=[-2.1 if side else 2.1,0,.35],delay=100))
    for y in [1.505,W-1.505]:
        for dx in [-1,1]:
            block(hub+.28*dx,y+.995*(1 if y<W/2 else -1),.07,.585,1.854,.032,dx*math.pi/12)
    for y in [.64,W-.64]:
        block(hub,y,.794,.10,1.28,.457)
    for y in [1.424,W-1.424]:
        block(hub,y,.51,1.19,.28,1.02)
    for i,y in enumerate([1.95,3.3,5.55]):
        profile=dict(com=[0,0,-.05],drive='Swerve',size=[.75,.72,.45],mass=54,speed=4,accel=7,yaw_rate=5,grip=1,capacity=12,intake=.28,pickup_ticks=10,outlet=[.25,0,.37],launch=6.9,elevation=1.05,fire_ticks=20)
        s['robots'].append(dict(arm=dict(reach=.78,height=1.45,lift=[.18,.82,1.28][i],ticks=250),id='BR'[side]+str(i+1),side=side,start=point(3.63,y,math.pi*side),preload=8,route=[],profile=profile))
    if not legacy:
        # Simplified solid envelopes in field coordinates from GE-26501 through GE-26510.
        # Thin bottom plate with separate feet avoids filling the entire base AABB.
        def frame(name,*dims):
            block(*dims)
            s['blocks'][-1].update(id=f'{name}{side}',side=side)
        frame('towerBase',.572,3.746,.005,1.144,.990,.010)
        frame('towerWall',.005,3.746,.992,.010,1.251,1.984)
        for j,dy in enumerate([-.429,.429]):
            frame(f'towerRail{j}',.506,3.746+dy,.9145,1.012,.045,.045)
            frame(f'towerFoot{j}',1.062,3.746+dy,.022,.165,.102,.036)
        # GE-26002/3 wall approximations around the upper chute. Bottom return is closed.
        frame('outpostLower',.005,.666,.357,.01,1.25,.714)
        frame('outpostUpper',.005,.666,1.438,.01,1.25,1.092)
        for j,y in enumerate([.15,1.182]):
            frame(f'outpostEdge{j}',.005,y,.803,.01,.218,.178)
        s['sources'].append(dict(id=['Blue','Red'][side],side=side,stock=24,
            outlet=point(.09,.666,.803),velocity=[-1.55 if side else 1.55,0,-.415],
            interval=25,open=True,phases=[p['id'] for p in s['phases'] if p['control']!='Coast']))
    for j,dy in enumerate([-.43,.43]):
        if legacy:
            block(1.062,3.746+dy,.915,.089,.038,1.83)
        else:
            frame(f'towerPost{j}',1.062,3.746+dy,.9185,.089,.039,1.827)
    for level,z in enumerate([.6858,1.143,1.6002]):
        if legacy:
            block(1.062,3.746,z,.042,1.194,.042)
        else:
            frame(f'towerRung{level}',1.062,3.746,z,.042,1.194,.042)
        for period,points in [('auto',15),('endgame',10*(level+1))]:
            if period=='auto' and level>0:
                continue
            name=f'tower{side}_{level+1}_{period}'
            s['stations'].append(dict(id=name,side=side,center=point(1.062,3.746,z),lift=[.18,.82,1.28][level],kind='Climb',points=points,tolerance=.6,phases=[period]))
            s['rules'].append(dict(id='count_'+name,source='6.5.2',on='Climb',when=dict(Objective=name),effects=[dict(Add=dict(key='tower',value=points))]))
    zone=dict(min=[L-4.03 if side else 0,0,0],max=[L if side else 4.03,W,10])
    s['rules'].append(dict(id=f'zone{side}',source='G407',on='Entry',when=dict(All=[dict(Side=side),dict(Not=dict(Inside=zone)),dict(Inside=dict(min=[0,0,0],max=[L,W,10]))]),effects=[dict(OpponentAward=15)]))
    for i in range(24):
        spawns.append(point(.095+.154*(i%4),W/2+1.9304+.155*(i//4-2.5),.076))
        if legacy: spawns.append(point(.145+.157*(i%4),.49+.157*(i//4),.076))
    for i in range(180):
        spawns.append(point(L/2-.105-.153*(i%6),W/2+.155*(i//6-14.5),.076))
for ref,status,note in [
('5.4–5.6','Approximate','Hub and trench boxes, paired ramps. Missing back net, tower base, depot barriers and detailed geometry.'),
('6.3.4','Approximate','504 total. 48 preloaded, 360 grid, 48 depot, 48 outpost staged on floor instead of chute. Starts estimated.'),
('6.4','Automatic','Period ticks and AUTO entry tie selection using seed.'),
('6.5.1','Approximate','Circular downward crossing instead of hex and sensors. No shift processing grace. Fixed delayed outlet.'),
('6.5.2','Approximate','Impulse attachment and reach test. One slot per rung. AUTO and endgame only, credit at stable lift, no final contact adjudication.'),
('G407','Approximate','15 to opponent for detected entries from outside zone. Uses last release chassis center, not bumper overlap. Review deflections and misses.'),
('6.5.3','Approximate','Regional and district RP thresholds. Delayed scores and TOWER approximations affect results.'),
('6.6 and 7','Manual','Apply corrections manually. Other fouls and launch decisions require human review.')]:
    s['coverage'].append(dict(source=ref,status=status,impact=note,required=status=='Automatic'))
for name,condition,award in [
    ('energized',dict(EntriesAtLeast=100),1),('supercharged',dict(EntriesAtLeast=360),1),
    ('traversal',dict(CounterAtLeast=dict(key='tower',value=50)),1),('win','Winning',3),('tie','Tied',1)]:
    s['rules'].append(dict(id=name,source='6.5.3',on='Finish',when=condition,effects=[dict(Rank=award)]))
if not legacy:
    s['coverage'][0]['impact']='Simplified hubs, trenches, paired ramps, tower plates, rails, wall, uprights and square rungs. Missing back net, gussets and depot barriers.'
    s['coverage'][1]['impact']='504 total. 48 preloaded, 360 grid, 48 depot, 48 held in chutes. Starts estimated.'
    s['coverage'].append(dict(source='G402 G425 G427',status='Approximate',required=False,
        impact='Human player chute gates, estimated exit speed and quarter-second cadence. No lower exchange, corral, throws or storage adjudication.'))
if not legacy and not options.draft5:
    s['revision']='draft7'
    windows=[center(part) for part in parts if part['name']=='FE-00012: Driver Station Acrylic']
    # Left to right when facing into play from each alliance wall.
    s['driver_station_y']=[sorted([round(y,5) for x,y,z in windows if abs(x-wall)<.05],
                                  reverse=wall==0) for wall in [0,L]]
    if any(len(row)!=3 for row in s['driver_station_y']):
        raise ValueError('Expected three driver stations on each wall')
    for side,source in enumerate(s['sources']):
        sign=1 if not side else -1
        x,y,_=source['outlet']
        # Approximate crossing of the alliance wall, then free flight.
        source['throw']=dict(outlet=[x,y,2.18],velocity=[sign*4.12,sign*3.06,5.08],
                             interval=400,spread=.135)
    for robot in s['robots']:
        robot['auto_aim']=False
    s['coverage'][-1]['impact']='Shared 24-piece reserve. Estimated over-wall throws every 4 seconds in active play or chute dump every 0.25 seconds. No lower exchange, corral or storage adjudication.'
if s['revision']=='draft7' and not options.draft7:
    s['revision']='draft8'
    for target in s['targets']:
        side=target['side']
        direction=1 if side==0 else -1
        x,y,_=target['center']
        target.update(sides=6,radius=.455,sensor_ticks=30,grace_ticks=300,
            return_to=None,return_velocity=None,delay=70,
            outlets=[dict(position=[round(x+direction*.71,5),round(y+dy,5),.865],
                          velocity=[direction*2.1,dy*1.4,.15]) for dy in (-.40,-.135,.135,.40)])
        # GE-26318 upper net, fitted to the mesh above its lower curved edge.
        s['blocks'].append(dict(id=f'backstop{side}',center=[round(x+direction*.797,5),y,2.36],
            size=[.035,1.412,1.345],pitch=direction*.085))
        zone=dict(min=[L-4.02844 if side else 0,0,0],max=[L if side else 4.02844,W,10])
        rule=next(r for r in s['rules'] if r['id']==f'zone{side}')
        rule['when']=dict(All=[dict(Side=side),dict(RobotSide=side),dict(Not=dict(Overlaps=zone))])
    for st in s['stations']:
        auto='auto' in st['phases']
        st['assessment']=dict(phase='auto' if auto else 'settle',
            clearance={.18:.056,.82:.707,1.28:1.164}[st['lift']],slots=2 if auto else 3)
    notes={
        '5.4–5.6':'Simplified hub box, tilted backstop, towers, ramps and trenches. Missing detailed rim, net sides and depot lips.',
        '6.5.1':'Hexagonal center clearance, estimated 30-tick sensor transit and seeded four-exit recycling. Credit through 300 ticks after deactivation. Internal jams not modeled.',
        '6.5.2':'Timed impulse latch and rotated chassis clearance at AUTO end or final assessment. Two AUTO slots. Contact and bumper envelope approximations require review. Bot approach is heuristic.',
        'G407':'15 to opponent on own-target entry from a chassis fully outside the zone at release. Body box approximates bumpers. Review misses and deflections.'}
    for row in s['coverage']:
        if row['source'] in notes:
            row['impact']=notes[row['source']]
if s['revision']=='draft8' and not options.draft8:
    s['revision']='draft9'
    for i,r in enumerate(s['robots']):
        r['bot']=dict(role='Hybrid' if i%3==1 else 'Scorer',speed_scale=.92,reaction_ticks=5,steering_noise=.012)
if s['revision']=='draft9' and not options.draft9:
    s['revision']='draft10'
    s['coverage'].extend([
        dict(source='G403',status='Approximate',required=True,impact='One major per full chassis crossing of the AUTO midplane, plus each direct opponent contact while over. Review tape width, contact chatter and bumper envelope.'),
        dict(source='G420',status='Approximate',required=True,impact='Major for endgame opponent interaction while the other chassis touches tower geometry. Includes shared piece contact. Review virtual attachment contact and award or correct off-ground level credit manually.')])
    for side in range(2):
        home=dict(min=[0 if side==0 else L/2,0,0],max=[L/2 if side==0 else L,W,10])
        crossed=dict(All=[dict(Phase='auto'),dict(Side=side),dict(Not=dict(Overlaps=home))])
        for name,trigger in [('crossing','RobotEnter'),('interference','OpponentContact')]:
            s['rules'].append(dict(id=f'{name}{side}',source='G403',on=trigger,when=crossed,effects=[dict(OpponentAward=15)]))
        structures=[b['id'] for b in s['blocks'] if b['id'].startswith('tower') and b.get('side')==1-side]
        s['rules'].append(dict(id=f'protection{side}',source='G420',on='OpponentInteraction',
            when=dict(All=[dict(Phase='endgame'),dict(Side=side),dict(OpponentTouching=structures)]),
            effects=[dict(OpponentAward=15)]))
if s['revision']=='draft10' and not options.draft10:
    s['revision']='draft11'
    for side in range(2):
        protected=next(r for r in s['rules'] if r['id']==f'protection{side}')
        attached=[st['id'] for st in s['stations'] if st['side']==1-side and 'endgame' in st['phases']]
        terms=protected['when']['All']
        terms[-1]=dict(Any=[terms[-1],dict(OpponentAttached=attached)])
        s['rules'].append(dict(id=f'protectedLevel{side}',source='G420',on='OpponentInteraction',
            when=dict(All=terms+[dict(OpponentAbove=.01)]),effects=[dict(CreditOpponentClimb=f'tower{1-side}_3_endgame')]))
    next(c for c in s['coverage'] if c['source']=='G420')['impact']='Endgame major for direct or shared-piece contact with an opponent touching tower geometry or attached. Off-ground credit replaces physical level at assessment. Review 10 mm clearance tolerance and contact interruptions.'
if s['revision']=='draft11' and not options.draft11:
    s['revision']='draft12'
    # Manual 6.5 D. Motion thresholds are estimates for the simulation.
    next(p for p in s['phases'] if p['id']=='settle')['assess_at_rest']=dict(linear_mps=.02,angular_rad_s=.05,ticks=5)
    next(c for c in s['coverage'] if c['source']=='6.5.2')['impact']='AUTO assessment at period end. Final assessment after all robots settle for 5 ticks (estimated 0.02 m/s and 0.05 rad/s limits) or at 3 seconds. Review latch, clearance and contact approximations.'
    # Section 5 field markings, 2-inch tape centered on the bisector.
    for rule in s['rules']:
        if rule['source']=='G403':
            bounds=rule['when']['All'][-1]['Not']['Overlaps']
            if rule['when']['All'][1]['Side']==0:
                bounds['max'][0]=L/2+.0254
            else:
                bounds['min'][0]=L/2-.0254
    next(c for c in s['coverage'] if c['source']=='G403')['impact']='One major when the whole chassis clears the far edge of the 2-inch center tape in AUTO, plus each direct opponent contact while over. Review contact chatter and bumper envelope.'
if s['revision']=='draft12' and not options.draft12:
    s['revision']='draft13'
    cache=json.loads((root/'prepared/cache.json').read_text())
    anchors=[]
    for tag in tags:
        pos=list(tag['pose']['translation'].values())
        faces=[p for p in parts if f"-ID{tag['ID']}-Vinyl:" in p['name']]
        front,back=sorted(faces,key=lambda p: math.dist(pos,center(p)))
        anchors.append(dict(tag=tag['ID'],name=front['name'],part=front['id'],back=back['id']))
    s['evidence']=dict(manual_sha256=hashlib.sha256((root/'manual.html').read_bytes()).hexdigest(),
        manual_ref='https://firstfrc.blob.core.windows.net/frc2026/Manual/HTML/2026GameManual.htm',
        updates=[],event_profile='Regional / District Events',builtins={'6.4':'Phases'},
        registration=dict(variant=s['variant'],step_sha256=cache['source'],geometry_sha256=cache['files'][0],
        layout_sha256=hashlib.sha256((root/'tags.json').read_bytes()).hexdigest(),landmarks=anchors))
if options.draft14:
    if s['revision']!='draft13':
        parser.error('--draft14 cannot be combined with a historical revision')
    s['revision']='draft14'
    for target in s['targets']:
        target['shuttle']=dict(margin=1,landing_fraction=.5)
if options.draft15 or options.draft16 or options.draft17 or options.draft18 or options.draft19:
    if s['revision']!='draft13':
        parser.error('--draft15 cannot be combined with another revision')
    s['revision']='draft15'
    s['pinning']=dict(ticks=300,distance=1.83)
    for side in range(2):
        for name,source,on,when,points in [
            ('pin','G418','Pin',{'Not':{'PinPeriodsAtLeast':2}},5),
            ('pinHeld','G418','Pin',{'PinPeriodsAtLeast':2},15),
            ('catch','G408','Catch','Always',5)]:
            s['rules'].append(dict(id=f'{name}{side}',source=source,on=on,when=dict(All=[dict(Side=side),when]),effects=[dict(OpponentAward=points)]))
    s['coverage'].extend([
        dict(source='G418',status='Approximate',required=False,impact='Minor at 3 seconds, then a major every 3 seconds. A pin is an opponent held against a wall or structure below an estimated 0.3 m/s, counted after an estimated half second. A robot sandwiched only by other robots is not counted.'),
        dict(source='G408',status='Approximate',required=False,impact='Minor when an intake takes FUEL a HUB released before it touched anything else. Catches within an estimated 1 second are one instance. Pushing or redirecting FUEL, and strategic majors and cards, need human review.')])
    # Manual 6.3.4.1: 5.23 m by 1.83 m box with a 5.08 cm divider. Offset rows, since six
    # 15 cm pieces do not fit the half depth in a square grid.
    grid=[v for v in s['piece']['spawns'] if abs(v[0]-L/2)<1.5]
    if len(grid)!=360:
        raise ValueError('Expected 360 neutral zone pieces')
    s['piece']['spawns']=[v for v in s['piece']['spawns'] if v not in grid]+[
        [round(L/2+sign*(.0254+.076+.1474*column),5),round(W/2+(row-14.5+(.25 if column%2 else -.25))*.1722,5),.076]
        for sign in (-1,1) for row in range(30) for column in range(6)]
    next(c for c in s['coverage'] if c['source']=='6.3.4')['impact']='504 total with six robots at 8 preloaded. Neutral zone fills the manual box in fixed rows; real staging is random and varies by about 24. FUEL missing from an absent robot or a smaller preload is not added to the neutral zone. Starts estimated.'
    next(c for c in s['coverage'] if c['source']=='6.6 and 7')['impact']='Cards, disqualification, and rules that judge intent, damage or safety (G404-G406, G409-G417, G419) and drive team conduct (G401, G402, G421-G426) need a human referee. Apply corrections manually.'
if options.draft16 or options.draft17 or options.draft18 or options.draft19:
    s['revision']='draft16'
    # 5.3: the ALLIANCE ZONE is 158.6 in deep and includes the 2 in ROBOT STARTING LINE.
    far,near=158.6*.0254,156.6*.0254
    s['start_zones']=[dict(side=side,source='G303',min=[round(L-far if side else near,5),0,0],max=[round(L-near if side else far,5),W,2]) for side in range(2)]
    s['coverage'].append(dict(source='G303',status='Approximate',required=False,impact='A setup is refused unless each chassis box, which stands for the bumpers, overlaps its robot starting line and clears the BUMP and other structures. Inspection, starting configuration and the 8 FUEL preload limit are not checked.'))
if options.draft17 or options.draft18 or options.draft19:
    s['revision']='draft17'
    lb,inch=.45359237,.0254
    limit=lambda value,unit,source: dict(max=round(value*unit,5),source=source)
    s['robot_limits']=dict(weight=limit(115,lb,'R103'),weight_with_bumpers=limit(135,lb,'R408'),
        perimeter=limit(110,inch,'R104'),start_height=limit(30,inch,'R104'),height=limit(30,inch,'R107'),
        extension=limit(12,inch,'R105'),bumper=limit(4,inch,'R403'),one_side='R106')
    for robot in s['robots']:
        # 27 by 26 in frame. The hook tops out at 30 in and stays within 12 in of the frame.
        robot['build']=dict(bumper=.0826,bumper_mass=6.8,battery_mass=5.85)
        robot['profile'].update(size=[.851,.826,.45],mass=60,intake=.22)
        robot['start'][0]+=-.0505 if robot['side']==0 else .0505
        robot['arm'].update(reach=.64,height=.535,stroke=.5)
    next(c for c in s['coverage'] if c['source']=='6.5.2')['impact']+=' Climbers go rung by rung: each pull raises the robot at most one hook stroke, and the free hook then reaches the next rung. A robot caught part way is judged for the level its height earns. Pull and reach times are estimates.'
    s['coverage'].append(dict(source='R103-R107 R403 R408',status='Approximate',required=False,impact='Weight, frame perimeter, height and reach are refused above the limit. Weights may be parts estimates. R106 (one side at a time), R101-R102 and all other construction rules are not checked.'))
if options.draft18 or options.draft19:
    s['revision']='draft18'
    # Scoring counts only from inside the ALLIANCE ZONE (G407), so FUEL collected beyond it is
    # lobbed home: bots shuttle a full hopper while their HUB is inactive (engine policy).
    for target in s['targets']:
        target['shuttle']=dict(margin=1,landing_fraction=.5)
    # Automation (auto aim, shooting on the move) is a per-robot switch that defaults to on.
    for robot in s['robots']:
        robot.pop('auto_aim',None)
    next(c for c in s['coverage'] if c['source']=='G407')['impact']+=' Bots lob a full hopper toward the middle of their ALLIANCE ZONE while their HUB is inactive and there is time to refill, never through the HUB; landing spot and timing are a policy, not team strategy.'
if options.draft19:
    s['revision']='draft19'
    # Bots stay out of a foul's zone only where bot_avoid names it, and they need a box to stay out
    # of. Any chassis at least 0.6 m wide that is fully over the line reaches this box, so the
    # foul itself is unchanged.
    for side in range(2):
        rule=next(r for r in s['rules'] if r['id']==f'crossing{side}')
        own=next(c['Not']['Overlaps'] for c in rule['when']['All'] if 'Not' in c)
        lo,hi=[0,0,0],[L,W,10]
        if side==0: lo[0]=round(own['max'][0]+.6,5)
        else: hi[0]=round(own['min'][0]-.6,5)
        rule['when']=dict(All=rule['when']['All']+[dict(Overlaps=dict(min=lo,max=hi))])
    s['bot_avoid']=[dict(rule=f'crossing{side}',side=side,phases=['auto']) for side in range(2)]
    next(c for c in s['coverage'] if c['source']=='G403')['impact']+=' Bots keep their middle on their own half in AUTO.'
out={'draft19':'midline.json','draft18':'shuttle.json','draft17':'limits.json','draft16':'starts.json','draft15':'manual.json','draft14':'delivery.json','draft12':'deadlines.json','draft11':'protected.json','draft10':'contacts.json','draft9':'policies.json','draft8':'assessed.json','draft4':'legacy.json','draft5':'chutes.json','draft7':'previous.json'}.get(s['revision'],'rebuilt.json')
(root/out).write_text(json.dumps(s,indent=2))

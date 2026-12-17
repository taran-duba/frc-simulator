"""Source-bound 2025 engineering exercise. See docs/REEFSCAPE.md for scope."""
from pathlib import Path
from math import pi, sin, cos, radians
from itertools import combinations
import argparse, hashlib, json

parser = argparse.ArgumentParser()
parser.add_argument('--root',type=Path,default=Path('work/reef'))
parser.add_argument('--revision',default='study1')
parser.add_argument('--limits',action='store_true',help='Add the construction limits and starting line, with robots that meet them')
parser.add_argument('--shallow',nargs='*',choices=['B1','B2','B3','R1','R2','R3'],default=[])
args=parser.parse_args()
root=args.root
manual=hashlib.sha256((root/'input/2025GameManual.pdf').read_bytes()).hexdigest()
if manual!='dc6aa9ddbeba25c679c58bae746bde14dba2af79a61a65d8c5f575ca6cdfd523':
    raise ValueError('Review manual revision')
s=json.loads((root/'welded-alignment.json').read_text())
reg=s.pop('registration')
if reg['layout_sha256']!='82d7cbd386faadca3a7de04b5cf36e98685ca4602b44c95f8138761fd730fe89':
    raise ValueError('Review welded layout')
s.update(version=1,id='reefscape-study',revision=args.revision,
         manual='FIRST 2025 · Arena V4 / Game Details V13 · scoring study',
         evidence=dict(manual_sha256=manual,manual_ref='2025GameManual.pdf',updates=[],
                       event_profile='Qualification scoring study, Table 6-2 base thresholds',
                       registration=reg,builtins={'6.4':'Phases','5.3 / 6.5.1':'Placement',
                       '5.4.2':'Entry','5.4.1':'Climb','6.3.4':'Supply'}),
         robots=[],sources=[],blocks=[],stations=[],targets=[],rules=[],coverage=[],phases=[])
L,W=s['field']
X,Y=L/2,W/2
def cover(source,impact,status='Approximate',required=True):
    s['coverage'].append(dict(source=source,status=status,impact=impact,required=required))
cover('6.4','15 s Auto, 135 s driver control, three seconds of assessment after each. Final driver segment is a bot planning window.','Automatic')
cover('6.3.4','126 tubes and 18 balls. Vertical tubes on marks, adjusted height to avoid initial overlap. Supplies use finite periodic feeds. Human timing and passes are estimated.')
cover('5.3 / 6.5.1','Timed gripper seats one tube per socket. Fixed supports and two trough positions per face approximate contact. Check branch obstructions and manually review dislodged pieces.')
cover('5.4.2','Net entry uses the descending center crossing a rectangular plane. No flexible net or bounce-out.')
cover('5.4.1','Cages use reach, latch, physical lift and clearance at assessment. No chain swing, anchor or full contact adjudication.')
cover('5.5','Processor uses a timed placement at the opening and transfers the same ball to opposing human supply. No sensor rollers.')
cover('6.5.2','Leave and park use oriented chassis overlap with estimated tape and zone limits. Park excludes credited climbers.')
cover('6.5.3–6.5.4','Base qualification thresholds. Three starters per side, no bypass. Review corrections and bonus counters before relying on results.')
cover('5.7 / design','Mass, grip, rebound, mechanism parameters and simplified obstacle envelopes are estimates. Tube has twelve wall segments.')
cover('6.5.1 removal','Paused referee removal restores the same piece and updates occupancy. Replacement restores previous branch value or pooled trough credit. No automatic knock-off or dynamic stacking.')
cover('7 officiating','Referee calls, fouls, protected zones, cards and eligibility require human adjudication. Corrections change points only.','Manual',False)
for name,ticks,control in [('auto',1500,'Auto'),('autoSettle',300,'Coast'),('drive',11000,'Drive'),('finishDrive',2500,'Drive'),('settle',300,'Coast')]:
    p=dict(id=name,ticks=ticks,control=control,active='Both',count_entries=False)
    if name=='settle':p['assess_at_rest']=dict(ticks=20,linear_mps=.025,angular_rad_s=.1)
    s['phases'].append(p)
live=['auto','drive','finishDrive']
def block(name,at,size,yaw=0,side=None):
    s['blocks'].append(dict(id=name,center=at,size=size,pitch=0,yaw=yaw,side=side))
def rule(name,on,when,effects,source='6.5.3–6.5.4'):
    s['rules'].append(dict(id=name,on=on,when=when,effects=effects,source=source))
def add(key,value=1):return dict(Add=dict(key=key,value=value))
def has(key,value):return dict(CounterAtLeast=dict(key=key,value=value))
def overlap(lo,hi):return dict(Overlaps=dict(min=[*lo,0],max=[*hi,5]))

parts=json.loads((root/'prepared/geometry.json').read_text())['parts']
tubes=[]
balls=[]
for part in parts:
    x,y,z=[(a+b)/2+d for a,b,d in zip(*part['box'],s['cad_offset'])]
    # Center upright and the four diagonal loading walls, from FE-01003 and GE-25007.
    if part['name']=='FE-01003' and abs(y-Y)<.01:
        block('upright',[x,y,z],[.305,.305,1.524])
    if part['name']=='GE-25007':
        block('corner'+('W' if x<X else 'E')+('S' if y<Y else 'N'),
              [x,y,.45],[1.99,.055,.9],radians(-36 if (x<X)==(y<Y) else 36))
    if part['name']=='CORAL (GE-25500)' and z<.16 and abs(x-X)<7.6:
        tubes.append([x,y,.151])
    if part['name']=='ALGAE (GE-25501)':
        if z<.6:z=.51
        else:block('support'+str(len(balls)),[x,y,z-.228],[.28,.28,.04])
        balls.append([x,y,z])
if (len(tubes),len(balls))!=(6,18):raise ValueError('Unrecognized staged assembly')
s['piece']=dict(id='coral',radius=.05715,tube=dict(length=.301625,bore=.0508),
                mass=.65,bounce=.12,friction=.55,spawns=tubes)
s['extra_pieces']=[dict(id='algae',radius=.206375,mass=.45,bounce=.46,friction=.57,spawns=balls)]
for side,prefix in enumerate('BR'):
    sign=1-2*side
    cx=X-sign*4.284
    line=cx+sign*(.832+2.235)
    def mirror(x,y,z):return [x,y,z] if not side else [L-x,W-y,z]
    for f in range(6):
        a=f*pi/3
        def local(d,v,h):return [cx+d*cos(a)-v*sin(a),Y+d*sin(a)+v*cos(a),h]
        name=prefix+str(f)
        block('face'+name,local(.766,0,.22),[.13,.961,.44],a,side)
        for k,v in enumerate([-.1651,.1651]):
            for level,h,depth,points,bonus in [(1,.49,.83,2,3),(2,.81,.79,3,4),(3,1.21,.79,4,6),(4,1.829,.803,5,7)]:
                socket=dict(restore='Group' if level==1 else 'Slot',yaw=a,tilt=radians(55) if level in (2,3) else 0,
                            peg_radius=.021 if level>1 else 0,blocked_by='algae')
                s['stations'].append(dict(id=f'{name}_{k}_L{level}',side=side,group=f'L{level}',
                    kind='Place',piece_type='coral',center=local(depth,v,h),socket=socket,
                    tolerance=.29,lift=0,points=points,phase_points=dict(auto=bonus),phases=live))
    for j in range(3):
        rid=prefix+str(j+1)
        start=[line,Y+sign*(j-1)*1.88,pi if not side else 0]
        profile=dict(drive='Swerve',size=[.76,.74,.48],mass=55,speed=3.9,accel=6,yaw_rate=5,
                     grip=1,capacity=1,intake=.42,pickup_ticks=32,outlet=[.3,0,.73],
                     launch=7,elevation=1.06,fire_ticks=40)
        equipment=dict(intake=True,intake_edge='Front',intake_height=1.5,shooter=True,
                       place=True,climb=True,transfer_ticks=22,elevation_spread=0)
        s['robots'].append(dict(id=rid,side=side,start=start,profile=profile,equipment=equipment,
             arm=dict(height=1.96,reach=1.12,lift=.6,ticks=65),allowed_pieces=['coral','algae'],
             bot=dict(role='Scorer',speed_scale=.92,reaction_ticks=5,steering_noise=0),
             preload=1,preload_type='coral',route=[],auto_aim=True))
        shallow=rid in args.shallow
        cage='cage'+rid
        s['stations'].append(dict(id=cage,side=side,kind='Climb',
              center=mirror(X,Y+[1.054,2.143,3.235][j],.93 if shallow else .51),
              tolerance=.5,lift=.45 if shallow else .23,points=6 if shallow else 12,
              phases=['drive','finishDrive'],bot_phases=['finishDrive'],assessment=dict(phase='settle',clearance=.03,slots=1)))
        rule('credit'+rid,'Climb',dict(Objective=cage),[add('barge',6 if shallow else 12)])
    for j,y in enumerate([1.05,W-1.05]):
        s['sources'].append(dict(id=f'feed{prefix}{j}',side=side,stock=28+j,piece_type='coral',
             outlet=mirror(1.12,y,.77),velocity=[sign*1.55,sign*(1-2*j)*.4,0],interval=320,phases=live,open=True))
    reserve='return'+prefix
    s['sources'].append(dict(id=reserve,side=1-side,stock=0,piece_type='algae',
         outlet=mirror(5.99,.26,1.45),velocity=[0,sign*1.4,0],interval=170,
         throw=dict(outlet=mirror(5.99,.26,1.45),velocity=[sign*2.86,sign*1.84,5.55],interval=170,spread=.23),phases=['drive','finishDrive'],open=True))
    s['stations'].append(dict(id='processor'+prefix,kind='Place',side=side,center=mirror(5.99,.12,.432),
         piece_type='algae',transfer_to=reserve,points=6,lift=0,tolerance=.38,phases=live,group='processor'))
    s['targets'].append(dict(id='net'+prefix,side=side,piece_type='algae',center=mirror(X,Y+1.994,2.21),
         radius=.61,rectangle=[1.22,3.66],points=4,delay=0))
    rule('leave'+prefix,'RobotPhaseEnd',dict(All=[dict(Side=side),dict(Phase='auto'),dict(Not=overlap([line-.025,0],[line+.025,W]))]),
         [dict(Award=3),add('left')],'6.5.2')
    y0=Y+.28 if side==0 else Y-4
    rule('park'+prefix,'RobotPhaseEnd',dict(All=[dict(Side=side),dict(Phase='settle'),dict(Not='Climbed'),overlap([X-.584,y0],[X+.584,y0+3.72])]),
         [dict(Award=2),add('barge',2)],'6.5.2')
for group in ['L1','L2','L3','L4','processor']:
    rule('count'+group,'Placement',dict(Group=group),[add(group)])
for group in ['L1','L2','L3','L4']:
    rule('remove'+group,'Dislodged',dict(Group=group),[add(group,-1)],'6.5.1 removal')
rule('preloadScore','Placement',dict(All=[dict(Phase='auto'),dict(PieceType='coral')]),[add('autoPieces')])
coop=dict(All=[has('processor',2),dict(OpponentCounterAtLeast=dict(key='processor',value=2))])
rule('coop','PhaseEnd',dict(All=[dict(Phase='settle'),coop]),[add('coop')])
levels=[has(f'L{i}',7) for i in range(1,5)]
for name,when,points in [
    ('autoRP',dict(All=[has('left',3),has('autoPieces',1)]),1),
    ('coralRP',dict(Any=[dict(All=levels),dict(All=[has('coop',1),dict(Any=[dict(All=list(c)) for c in combinations(levels,3)])])]),1),
    ('bargeRP',has('barge',16),1),('win','Winning',3),('tie','Tied',1)]:
    rule(name,'Finish',when,[dict(Rank=points)])
if args.limits:
    # Manual 8.1 and 8.4 (R103, R104, R105, R403, R408) and 5.2, 7.3 (G303 D). No rule caps height once extended.
    lb,inch=.45359237,.0254
    limit=lambda value,unit,source: dict(max=round(value*unit,5),source=source)
    s['robot_limits']=dict(weight=limit(115,lb,'R103'),weight_with_bumpers=limit(135,lb,'R408'),perimeter=limit(120,inch,'R104'),
        start_height=limit(42,inch,'R104'),extension=limit(18,inch,'R105'),bumper=limit(4,inch,'R403'))
    s['start_zones']=[]
    for side in range(2):
        line=next(r['start'][0] for r in s['robots'] if r['side']==side)
        s['start_zones'].append(dict(side=side,source='G303',min=[round(line-.025,5),0,0],max=[round(line+.025,5),W,2]))
    for robot in s['robots']:
        robot['build']=dict(bumper=.0826,bumper_mass=6.8,battery_mass=5.85)
        robot['profile'].update(mass=60,intake=.37)
        robot['arm']['reach']=.754
    cover('R103–R105 R403 R408','Weight, frame perimeter, starting height and reach are refused above the limit. Weights may be parts estimates. R101, R102 and other construction rules are not checked.')
    cover('G303','A setup is refused unless each chassis box overlaps its starting line. Inspection and preload are not checked.')
(root/'season.json').write_text(json.dumps(s,indent=2)+'\n')

//! Static clearance grid. Only controllers consult this map. Rapier resolves contacts.
use super::*;
const CELL: f32 = 0.24;
/// Extra room a firing pose keeps from the walls beyond the turning distance (m): a bot with
/// loop lag overshoots its stand-off by about this much and must still be able to turn.
const AIM_ROOM: f32 = 0.2;
/// Distance beyond the turning distance at which a bot lines up to collect a wall piece (m).
const WALL_STAGE: f32 = 0.3;
/// See `Grid::wall_approach`.
pub(super) struct WallApproach {
    pub normal: Vector<f32>,
    pub line: Vector<f32>,
    pub square: Vector<f32>,
    pub stage: Vector<f32>,
}
#[derive(Clone, Copy)]
enum Route {
    Direct,
    Via(Vector<f32>),
    Blocked,
}
pub(super) struct Grid {
    width: usize,
    // Cells are centred on the field, so both alliances' ends quantise alike.
    origin: Vector<f32>,
    open: Vec<bool>,
    // Cells a bot must not enter: (cell mask, phase indices; empty means every phase).
    zones: Vec<(Vec<bool>, Vec<usize>)>,
    barred: Vec<bool>,
    bars: bool,
    phase: usize,
    next: Route,
    until: u32,
    // Field size and the distance from a wall at which the footprint can turn in place.
    field: [f32; 2],
    turn: f32,
    half: f32,
    // Half the chassis' narrower side: no part of it fits closer than this to a wall.
    narrow: f32,
    // Plan footprints of the blocks the chassis cannot drive over: centre, half length and
    // breadth, yaw (cos, sin). The short last stretch to a target checks these, since the
    // closed cells around a thin wall are no finer than a cell.
    solids: Vec<(Vector<f32>, [f32; 2], [f32; 2])>,
    // Open cells beside a hinged deck or ramp, where a turning corner climbs its edge and can
    // tip the robot. Routes keep off them when another way exists.
    brink: Vec<bool>,
    // Cells around robots a stuck bot plans around, until the tick (Grid::detour).
    detour: Vec<bool>,
    detour_until: u32,
    /// Treat a waypoint as a place to pass, not to arrive at: a bot with `power`.
    pub smooth: bool,
    // Where the leg after the current waypoint leads, and the way to face beside the waypoint.
    beyond: Vector<f32>,
    face: Option<Vector<f32>>,
    // How hard the robot brakes, m/s², and how fast it turns, rad/s. A tank drive has to turn
    // before it can leave its line.
    brake: f32,
    swing: f32,
    // How far the robot's moving parts reach past its box and above the floor at most, m.
    // Zero without moving parts.
    spread: [f32; 2],
    // Open cells under a structure the stowed robot passes and the extended one does not.
    low: Vec<bool>,
    // How far the robot's moving intake reaches past its box when out, m. Worked out once:
    // the list never changes.
    intake: f32,
}
/// Speed a bot asks for per metre to go, 1/s: the most `drive` in sim.rs turns a distance into.
const GAIN: f32 = 2.;
impl Grid {
    pub fn new(s: &Season, r: &Robot) -> Self {
        let p = &r.profile;
        let [l, w] = s.field;
        let width = (l / CELL).ceil() as usize;
        let rows = (w / CELL).ceil() as usize;
        let mut grid = Self {
            width,
            origin: vector![l - width as f32 * CELL, w - rows as f32 * CELL, 0.] / 2.,
            open: vec![true; width * rows],
            zones: vec![],
            barred: vec![false; width * rows],
            bars: false,
            phase: usize::MAX,
            next: Route::Direct,
            until: 0,
            field: s.field,
            turn: p.size[0].hypot(p.size[1]) / 2. + 0.04,
            half: p.size[0].max(p.size[1]) / 2.,
            narrow: p.size[0].min(p.size[1]) / 2.,
            solids: vec![],
            brink: vec![],
            detour: vec![false; width * rows],
            detour_until: 0,
            smooth: false,
            beyond: Vector::zeros(),
            face: None,
            // Half of what the tyres hold leaves room for the driver's delay.
            brake: p.accel.min(p.grip * super::drivetrain::GRAVITY / 2.),
            swing: if p.drive == Drive::Swerve {
                f32::INFINITY
            } else {
                p.yaw_rate
            },
            spread: {
                let list = r.cad.as_ref().map_or(&[][..], |c| &c.moving);
                let far = crate::cad::moving_reach(list);
                if list.is_empty() {
                    [0.; 2]
                } else {
                    [
                        (far[0] - p.size[0] / 2.)
                            .max(far[1] - p.size[1] / 2.)
                            .max(0.),
                        far[2] + p.size[2] / 2.,
                    ]
                }
            },
            low: vec![],
            intake: {
                let list = r.cad.as_ref().map_or(&[][..], |c| &c.moving);
                (list.iter())
                    .position(|m| m.role == crate::cad::JointRole::IntakeDeploy)
                    .map_or(0., |k| {
                        let far = crate::cad::moving_extent(list, k);
                        (far.x - p.size[0] / 2.).max(far.y - p.size[1] / 2.).max(0.)
                    })
            },
        };
        grid.survey(&s.blocks, r);
        // Controller-only policy: a declared penalty zone closes cells for bots, never for physics.
        // The footprint must clear the box at any yaw from anywhere in an unbarred cell.
        let margin = p.size[0].hypot(p.size[1]) / 2. + CELL / 2.;
        let avoid = s.bot_avoid.iter().flatten().filter(|a| a.side == r.side);
        for a in avoid.filter(|_| r.bot.is_some()) {
            let boxes = s
                .rules
                .iter()
                .flatten()
                .find(|rule| rule.id == a.rule)
                .map(|rule| rule.zones())
                .unwrap_or_default();
            let mask = (0..grid.open.len())
                .map(|i| {
                    let v = grid.point(i);
                    boxes.iter().any(|(lo, hi)| {
                        v.x >= lo[0] - margin
                            && v.x <= hi[0] + margin
                            && v.y >= lo[1] - margin
                            && v.y <= hi[1] + margin
                            && lo[2] < p.size[2]
                    })
                })
                .collect();
            let phases = a.phases.iter().flatten();
            let phases = phases
                .filter_map(|id| s.phases.iter().position(|ph| ph.id == *id))
                .collect();
            grid.zones.push((mask, phases));
        }
        grid
    }
    /// Closes the cells these blocks leave no room in and drops the cached waypoint. Called again
    /// with a sliding block's new place whenever one sets off or arrives.
    pub fn survey(&mut self, blocks: &[Block], r: &Robot) {
        let p = &r.profile;
        let [l, w] = self.field;
        let margin = p.size[0].max(p.size[1]) * 0.55;
        for i in 0..self.open.len() {
            let v = self.point(i);
            self.open[i] = v.x >= margin
                && v.y >= margin
                && v.x <= l - margin
                && v.y <= w - margin
                && !blocks.iter().any(|b| {
                    let [a, breadth, h] = b.size;
                    let [x, y, z] = b.center;
                    let (sin, cos) = b.pitch.sin_cos();
                    let height = (sin.abs() * a + cos.abs() * h) / 2.;
                    let gentle = b.pitch.abs() > 0.01 && b.pitch.abs() < 0.38 && z - height < 0.05;
                    let (sy, cy) = b.yaw.unwrap_or_default().sin_cos();
                    let dx = x - v.x;
                    let dy = y - v.y;
                    let across = (dy * cy - dx * sy).abs();
                    // A tilting deck and its ramps (Block::hinge, part_of) are routed around:
                    // the end that is up stands behind a steep ramp. A bot parking on one drives
                    // the last stretch straight from the low end (Game::park_route).
                    let moving = b.hinge.is_some() || b.part_of.is_some();
                    !(gentle && !moving)
                        && z - height < p.size[2]
                        && z + height > 0.03
                        && (dx * cy + dy * sy).abs() < (a * cos.abs() + h * sin.abs()) / 2. + margin
                        && across < breadth / 2. + margin
                })
        }
        self.brink = (0..self.open.len())
            .map(|i| {
                let v = self.point(i);
                self.open[i]
                    && blocks.iter().any(|b| {
                        let [a, breadth, h] = b.size;
                        let (sin, cos) = b.pitch.sin_cos();
                        let (sy, cy) = b.yaw.unwrap_or_default().sin_cos();
                        let (dx, dy) = (b.center[0] - v.x, b.center[1] - v.y);
                        let along = (a * cos.abs() + h * sin.abs()) / 2.;
                        (b.hinge.is_some() || b.part_of.is_some())
                            && b.center[2] - (sin.abs() * a + cos.abs() * h) / 2. < p.size[2]
                            && (dx * cy + dy * sy).abs() < along + self.turn
                            && (dy * cy - dx * sy).abs() < breadth / 2. + self.turn
                    })
            })
            .collect();
        let [out, top] = self.spread;
        self.low = if top > p.size[2] {
            let room = self.turn + out;
            (0..self.open.len())
                .map(|i| {
                    let v = self.point(i);
                    blocks.iter().any(|b| {
                        let (sin, cos) = b.pitch.sin_cos();
                        let (sy, cy) = b.yaw.unwrap_or_default().sin_cos();
                        let (dx, dy) = (b.center[0] - v.x, b.center[1] - v.y);
                        let under =
                            b.center[2] - (sin.abs() * b.size[0] + cos.abs() * b.size[2]) / 2.;
                        (p.size[2]..top).contains(&under)
                            && (dx * cy + dy * sy).abs()
                                < (b.size[0] * cos.abs() + b.size[2] * sin.abs()) / 2. + room
                            && (dy * cy - dx * sy).abs() < b.size[1] / 2. + room
                    })
                })
                .collect()
        } else {
            vec![]
        };
        self.solids = blocks
            .iter()
            .filter(|b| {
                let (sin, cos) = b.pitch.sin_cos();
                let height = (sin.abs() * b.size[0] + cos.abs() * b.size[2]) / 2.;
                let gentle =
                    b.pitch.abs() > 0.01 && b.pitch.abs() < 0.38 && b.center[2] - height < 0.05;
                let moving = b.hinge.is_some() || b.part_of.is_some();
                !(gentle && !moving)
                    && b.center[2] - height < p.size[2]
                    && b.center[2] + height > 0.03
            })
            .map(|b| {
                let (sin, cos) = b.pitch.sin_cos();
                let (sy, cy) = b.yaw.unwrap_or_default().sin_cos();
                let along = (b.size[0] * cos.abs() + b.size[2] * sin.abs()) / 2.;
                (
                    vector![b.center[0], b.center[1], 0.],
                    [along, b.size[1] / 2.],
                    [cy, sy],
                )
            })
            .collect();
        self.next = Route::Direct;
        self.until = 0;
    }
    // Recompute the barred cells when the phase changes. A changed mask drops the cached waypoint.
    pub fn set_phase(&mut self, phase: usize) {
        if phase == self.phase {
            return;
        }
        self.phase = phase;
        let mut barred = vec![false; self.open.len()];
        for (mask, phases) in &self.zones {
            if phases.is_empty() || phases.contains(&phase) {
                barred.iter_mut().zip(mask).for_each(|(b, m)| *b |= *m)
            }
        }
        if barred != self.barred {
            self.bars = barred.contains(&true);
            self.barred = barred;
            self.next = Route::Direct;
            self.until = 0;
        }
    }
    /// Whether a robot fits at `p`.
    pub fn clear(&self, p: Vector<f32>) -> bool {
        self.open[self.index(p)]
    }
    /// Under, or within reach of, a structure the robot fits under only with its parts in.
    pub fn low_at(&self, p: Vector<f32>) -> bool {
        !self.low.is_empty() && self.low[self.index(p)]
    }
    /// How far the moving intake reaches past the robot's box when out, m.
    pub fn intake_out(&self) -> f32 {
        self.intake
    }
    pub fn barred_at(&self, p: Vector<f32>) -> bool {
        self.barred[self.index(p)]
    }
    // Would moving about a metre along dir enter a barred cell from outside one?
    pub fn crosses_bar(&self, pos: Vector<f32>, dir: Vector<f32>) -> bool {
        !self.barred_at(pos)
            && self.line_barred(pos, pos + dir.try_normalize(1e-6).unwrap_or_default())
    }
    /// A drive direction that does not carry a bot outside the barred cells into them within its
    /// stopping distance: the direction itself, else its slide along either axis, else a stop.
    pub fn keep_out(&self, pos: Vector<f32>, dir: Vector<f32>) -> Vector<f32> {
        if !self.bars || self.barred_at(pos) {
            return dir;
        }
        let enters = |v: Vector<f32>| {
            v.try_normalize(1e-6)
                .is_some_and(|u| self.line_barred(pos, pos + u * 0.36))
        };
        [dir, vector![dir.x, 0., 0.], vector![0., dir.y, 0.]]
            .into_iter()
            .find(|v| !enters(*v))
            .unwrap_or_default()
    }
    /// Does the straight line from `a` to `b` pass through a block that holds neither end? A
    /// target on or inside a block (a node over a base, a deck) is not behind it.
    fn crosses_solid(&self, a: Vector<f32>, b: Vector<f32>) -> bool {
        self.solids.iter().any(|&(c, [hx, hy], [cos, sin])| {
            let local = |p: Vector<f32>| {
                let d = p - c;
                (d.x * cos + d.y * sin, d.y * cos - d.x * sin)
            };
            let ((ax, ay), (bx, by)) = (local(a), local(b));
            let inside = |x: f32, y: f32| x.abs() <= hx && y.abs() <= hy;
            if inside(ax, ay) || inside(bx, by) {
                return false;
            }
            // Slab test of the segment against the box.
            let (mut t0, mut t1) = (0f32, 1f32);
            for (p, d, h) in [(ax, bx - ax, hx), (ay, by - ay, hy)] {
                if d.abs() < 1e-9 {
                    if p.abs() > h {
                        return false;
                    }
                    continue;
                }
                let (mut lo, mut hi) = ((-h - p) / d, (h - p) / d);
                if lo > hi {
                    std::mem::swap(&mut lo, &mut hi);
                }
                t0 = t0.max(lo);
                t1 = t1.min(hi);
                if t0 > t1 {
                    return false;
                }
            }
            true
        })
    }
    /// Distance in plan from `v` to the nearest solid block (zero inside one).
    fn room(&self, v: Vector<f32>) -> f32 {
        self.solids
            .iter()
            .map(|&(c, [hx, hy], [cos, sin])| {
                let d = v - c;
                let (x, y) = (d.x * cos + d.y * sin, d.y * cos - d.x * sin);
                ((x.abs() - hx).max(0.)).hypot((y.abs() - hy).max(0.))
            })
            .fold(f32::INFINITY, f32::min)
    }
    /// Fastest a robot at `p` may go along `way` (length 1) and still miss the wall ahead, m/s.
    pub fn pace(&self, p: Vector<f32>, way: Vector<f32>) -> f32 {
        const STEP: f32 = CELL / 4.;
        let [l, w] = self.field;
        let gap = |t: f32| {
            let q = p + way * t;
            self.room(q).min(q.x).min(q.y).min(l - q.x).min(w - q.y)
        };
        // A wall beside the robot or behind it is no closer farther on.
        let near = self.half.min(gap(0.) - 0.01);
        let far = (1..=64).map(|n| n as f32 * STEP).find(|t| gap(*t) < near);
        let room = far.map_or(f32::INFINITY, |t| t - STEP);
        (2. * self.brake * room).sqrt().min(self.swing * room)
    }
    fn walk(&self, i: usize) -> bool {
        self.open[i] && !self.barred[i] && !self.detour[i]
    }
    /// Plans around these robots (centre, half diagonal) until `until`: a stuck bot's next
    /// legs take another way if there is one. Physics is untouched.
    pub fn detour(&mut self, robots: &[(Vector<f32>, f32)], until: u32) {
        let reach = self.half;
        for i in 0..self.detour.len() {
            let v = self.point(i);
            self.detour[i] = robots.iter().any(|(at, r)| (v - at).norm() < r + reach);
        }
        self.detour_until = until;
        self.next = Route::Direct;
        self.until = 0;
    }
    fn line_barred(&self, a: Vector<f32>, b: Vector<f32>) -> bool {
        let steps = ((a - b).norm() * 2. / CELL).ceil().max(1.) as usize;
        self.bars
            && (0..=steps).any(|i| self.barred[self.index(a + (b - a) * (i as f32 / steps as f32))])
    }
    fn point(&self, i: usize) -> Vector<f32> {
        vector![
            (i % self.width) as f32 + 0.5,
            (i / self.width) as f32 + 0.5,
            0.
        ] * CELL
            + self.origin
    }
    fn index(&self, p: Vector<f32>) -> usize {
        let p = p - self.origin;
        let row = ((p.y / CELL) as usize).min(self.open.len() / self.width - 1);
        row * self.width + ((p.x / CELL) as usize).min(self.width - 1)
    }
    /// Too close to a field wall for the footprint to turn in place: a corner would meet the
    /// wall before the robot faces away from it.
    pub fn cramped(&self, p: Vector<f32>) -> bool {
        let [l, w] = self.field;
        let m = self.turn + AIM_ROOM;
        p.x < m || p.y < m || p.x > l - m || p.y > w - m
    }
    /// For a piece within turning distance of a wall, how a robot collects it straight in from
    /// the nearest wall: that wall's inward normal, the point it drives in to (on the piece's
    /// line, moved along the wall just far enough for the chassis to fit beside a wall it meets
    /// in a corner), the point out from the wall on that line where it squares up, and a stage
    /// out from the wall with room to turn. None for a piece in the open.
    pub fn wall_approach(&self, piece: Vector<f32>) -> Option<WallApproach> {
        let [l, w] = self.field;
        let t = self.turn;
        let walls = [
            (piece.x, vector![1., 0., 0.]),
            (l - piece.x, vector![-1., 0., 0.]),
            (piece.y, vector![0., 1., 0.]),
            (w - piece.y, vector![0., -1., 0.]),
        ];
        let (gap, normal) = walls.into_iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
        if gap >= t {
            return None;
        }
        let along = |lo: f32| {
            vector![
                if normal.x == 0. {
                    piece.x.clamp(lo.min(l / 2.), (l - lo).max(l / 2.))
                } else {
                    piece.x
                },
                if normal.y == 0. {
                    piece.y.clamp(lo.min(w / 2.), (w - lo).max(w / 2.))
                } else {
                    piece.y
                },
                0.
            ]
        };
        // Out far enough that a turning corner clears a piece against the wall.
        let out = normal * (t + WALL_STAGE - gap);
        let line = along(self.half + 0.02);
        Some(WallApproach {
            normal,
            line,
            square: line + out,
            stage: along(t) + out,
        })
    }
    // Search nearby firing poses when the requested point lies inside an obstacle.
    pub fn approach(
        &self,
        target: Vector<f32>,
        heading: f32,
        range: f32,
        retries: usize,
    ) -> Option<Vector<f32>> {
        self.approach_where(target, heading, range, retries, |_| true)
    }
    /// `approach` restricted to poses that also satisfy `ok`.
    pub fn approach_where(
        &self,
        target: Vector<f32>,
        heading: f32,
        range: f32,
        retries: usize,
        ok: impl Fn(Vector<f32>) -> bool,
    ) -> Option<Vector<f32>> {
        let mut skipped = 0;
        for n in 0usize..48 {
            let offset = n.div_ceil(2) as f32 * std::f32::consts::TAU / 48.;
            let h = heading + if n % 2 == 0 { -offset } else { offset };
            let v = target - vector![h.cos(), h.sin(), 0.] * range;
            let index = self.index(v);
            if self.walk(index) && (self.point(index) - v).norm() < CELL && ok(v) {
                if skipped == retries % 5 {
                    return Some(v);
                }
                skipped += 1;
            }
        }
        None
    }
    // A robot already inside a barred zone leaves by the shortest way out. Pressed against a
    // block (its cell is closed too), it first backs off through closed cells on its own side.
    fn exit(&self, start: Vector<f32>) -> Route {
        let src = self.index(start);
        let pressed = !self.open[src];
        let floor = (self.narrow * 0.8).min(self.room(start));
        let free = |i: usize, j: usize| {
            self.open[j]
                || (pressed
                    && !self.crosses_solid(self.point(i), self.point(j))
                    && self.room(self.point(j)) >= floor)
        };
        let mut parent = vec![usize::MAX; self.open.len()];
        let mut queue = VecDeque::from([src]);
        parent[src] = src;
        while let Some(i) = queue.pop_front() {
            if self.open[i] && !self.barred[i] {
                let mut best = i;
                let open_line = |b: Vector<f32>| {
                    let steps = ((start - b).norm() * 2. / CELL).ceil() as usize;
                    // Off the block first, then only open cells.
                    let mut off = !pressed;
                    !self.crosses_solid(start, b)
                        && (1..=steps).all(|k| {
                            let at = start + (b - start) * (k as f32 / steps as f32);
                            let open = self.open[self.index(at)];
                            off |= open;
                            open || (!off && self.room(at) >= floor)
                        })
                };
                while best != src && parent[best] != src && !open_line(self.point(best)) {
                    best = parent[best]
                }
                return Route::Via(self.point(best));
            }
            for j in [
                i.wrapping_sub(1),
                i + 1,
                i.wrapping_sub(self.width),
                i + self.width,
            ] {
                if j < parent.len()
                    && parent[j] == usize::MAX
                    && ((i % self.width).abs_diff(j % self.width) <= 1)
                    && free(i, j)
                {
                    parent[j] = i;
                    queue.push_back(j)
                }
            }
        }
        Route::Blocked
    }
    /// A bot pushed into the closed band beside a block (traffic, a slide off a ramp) heads for
    /// the nearest open cell it can reach without crossing a block.
    fn escape(&self, start: Vector<f32>) -> Route {
        let src = self.index(start);
        let mut seen = vec![false; self.open.len()];
        let mut queue = VecDeque::from([src]);
        seen[src] = true;
        while let Some(i) = queue.pop_front() {
            if self.walk(i) {
                return Route::Via(self.point(i));
            }
            for j in [
                i.wrapping_sub(1),
                i + 1,
                i.wrapping_sub(self.width),
                i + self.width,
            ] {
                // The chassis' centre never comes closer to a wall than its narrower half: a
                // way out through a gap between two blocks narrower than the robot is no way.
                // (A bot already squeezed tighter may move to cells no tighter than its own.)
                if j < seen.len()
                    && !seen[j]
                    && (i % self.width).abs_diff(j % self.width) <= 1
                    && !self.crosses_solid(self.point(i), self.point(j))
                    && self.room(self.point(j)) >= (self.narrow * 0.8).min(self.room(self.point(i)))
                {
                    seen[j] = true;
                    queue.push_back(j)
                }
            }
        }
        Route::Blocked
    }
    fn plan(&self, start: Vector<f32>, end: Vector<f32>) -> Route {
        if self.bars && self.barred[self.index(start)] {
            return self.exit(start);
        }
        let (src, dst) = (self.index(start), self.index(end));
        if self.brink.contains(&true) && !self.brink[src] && !self.brink[dst] {
            if let (route, true) = self.search(start, end, |i| self.walk(i) && !self.brink[i]) {
                return route;
            }
        }
        self.search(start, end, |i| self.walk(i)).0
    }
    /// The next leg over the cells `walk` allows, and whether they lead all the way to `end`.
    fn search(
        &self,
        start: Vector<f32>,
        end: Vector<f32>,
        walk: impl Fn(usize) -> bool,
    ) -> (Route, bool) {
        let clear = |b: Vector<f32>| {
            let steps = ((start - b).norm() * 2. / CELL).ceil() as usize;
            (1..=steps).all(|i| walk(self.index(start + (b - start) * (i as f32 / steps as f32))))
        };
        if clear(end) && !self.crosses_solid(start, end) {
            return (Route::Direct, true);
        }
        let src = self.index(start);
        let mut parent = vec![usize::MAX; self.open.len()];
        let mut queue = VecDeque::from([src]);
        parent[src] = src;
        let mut best = src;
        while let Some(i) = queue.pop_front() {
            if (self.point(i) - end).norm_squared() < (self.point(best) - end).norm_squared() {
                best = i
            }
            if i == self.index(end) {
                best = i;
                break;
            }
            for j in [
                i.wrapping_sub(1),
                i + 1,
                i.wrapping_sub(self.width),
                i + self.width,
            ] {
                if j < parent.len()
                    && walk(j)
                    && parent[j] == usize::MAX
                    && ((i % self.width).abs_diff(j % self.width) <= 1)
                {
                    parent[j] = i;
                    queue.push_back(j)
                }
            }
        }
        let reached = best == self.index(end);
        while best != src && parent[best] != src && !clear(self.point(best)) {
            best = parent[best]
        }
        let route = if best != src {
            Route::Via(self.point(best))
        } else if !self.open[src] {
            self.escape(start)
        } else {
            Route::Blocked
        };
        (route, reached)
    }
    // shortcut: hard exclusion only, no soft cost; add weighted search if seasons need discouraged-but-legal zones
    pub fn steer(&mut self, tick: u32, pos: Vector<f32>, delta: Vector<f32>) -> Vector<f32> {
        let end = pos + delta;
        if tick >= self.detour_until && self.detour.contains(&true) {
            self.detour.fill(false);
            self.next = Route::Direct;
            self.until = 0;
        }
        let walled = self.crosses_solid(pos, end);
        if tick >= self.until
            || (matches!(self.next, Route::Direct) && (walled || self.line_barred(pos, end)))
        {
            self.next = self.plan(pos, end);
            self.until = tick + 22;
            if let (true, Route::Via(v)) = (self.smooth, self.next) {
                self.beyond = match self.plan(v, end) {
                    Route::Direct => end,
                    Route::Via(w) => w,
                    Route::Blocked => v,
                };
            }
        }
        self.face = None;
        // The last stretch goes straight, unless a wall stands between the bot and its target:
        // then it goes round like any other leg.
        if delta.norm() < 0.85 && !walled && !self.line_barred(pos, end) {
            return delta;
        }
        match self.next {
            Route::Via(v) if self.smooth => {
                let (leg, after) = (v - pos, self.beyond - v);
                let (Some(way), Some(turn)) = (leg.try_normalize(1e-3), after.try_normalize(1e-3))
                else {
                    return leg;
                };
                if leg.norm() < self.turn {
                    self.face = Some(after);
                }
                // The next leg counts by how straight on it goes, so the bot slows down for a
                // corner and not for a waypoint on its way. What it carries past the waypoint
                // towards a wall it must be able to stop before it gets there.
                let ahead = after.norm() * way.dot(&turn).max(0.);
                let side = way.cross(&turn).norm().max(1e-3);
                leg + way * ahead.min(self.pace(v, way) / side / GAIN)
            }
            Route::Via(v) => v - pos,
            Route::Blocked if self.bars => Vector::zeros(),
            _ => delta,
        }
    }
    /// The way a robot that can drive sideways faces while it follows `way`, the last answer of
    /// `steer`. A waypoint closer than the robot is wide is not worth turning to: a few ticks
    /// later the bot would turn back to the leg after it, so it faces that one at once.
    pub fn facing(&self, way: Vector<f32>) -> Vector<f32> {
        self.face.unwrap_or(way)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    // Small robot so the exclusion band is thin: a 0.02 m zone bars x in about 1.67..2.35.
    fn grid(phases: serde_json::Value) -> Grid {
        let mut s: Season = serde_json::from_str(include_str!("../../seasons/range.json")).unwrap();
        s.robots[0].profile.size = [0.3, 0.3, 0.45];
        s.robots[0].bot = Some(Bot {
            role: Role::Scorer,
            speed_scale: 1.,
            reaction_ticks: 7,
            steering_noise: 0.,
        });
        s.phases.push(Phase {
            assess_at_rest: None,
            id: "b".into(),
            label: None,
            ticks: 10,
            control: Control::Drive,
            active: Active::Both,
            count_entries: false,
        });
        s.rules = Some(
            serde_json::from_value(
                serde_json::json!([{"id":"foul","on":"RobotEnter","source":"Exercise 1",
            "when":{"Overlaps":{"min":[2,0,0],"max":[2.02,5,3]}},"effects":[{"Penalty":5}]}]),
            )
            .unwrap(),
        );
        s.bot_avoid =
            serde_json::from_value(serde_json::json!([{"rule":"foul","side":0,"phases":phases}]))
                .unwrap();
        Grid::new(&s, &s.robots[0])
    }
    // A bar the stowed robot passes under and its raised intake does not: the cells under it and
    // within the intake's reach of it are low, for that robot only.
    #[test]
    fn cells_under_a_bar_only_the_stowed_robot_fits_under_are_low() {
        let mut s: Season = serde_json::from_str(include_str!("../../seasons/range.json")).unwrap();
        s.blocks = vec![serde_json::from_value(serde_json::json!({"id": "bar",
            "center": [5., 2.5, 0.7], "size": [0.2, 5., 0.1], "pitch": 0.0}))
        .unwrap()];
        let plain = Grid::new(&s, &s.robots[0]);
        assert!(!plain.low_at(vector![5., 2.5, 0.]));
        let [l, w, h] = s.robots[0].profile.size;
        let corners = |lo: [f32; 3], hi: [f32; 3]| -> Vec<V> {
            (0..8)
                .map(|k| std::array::from_fn(|i| if k >> i & 1 == 0 { lo[i] } else { hi[i] }))
                .collect()
        };
        // An intake that swings up about a pivot at the front, to about 0.3 m above the robot.
        s.robots[0].cad = serde_json::from_value(serde_json::json!({
            "id": "0123456789abcdef", "name": "Boxes", "base": h, "solids": [],
            "placement": {"position": [0, 0, 0], "rotation": [0, 0, 0, 1]},
            "moving": [{"name": "Intake", "kind": "Revolute", "role": "IntakeDeploy",
                "origin": [l / 2. - 0.05, 0, h / 2. - 0.05], "axis": [0, 1, 0],
                "stowed": 0, "extended": 1.5,
                "solids": [corners([l / 2. - 0.4, -0.2, h / 2. - 0.1], [l / 2. - 0.02, 0.2, h / 2. - 0.02])]}]
        }))
        .unwrap();
        s.validate().unwrap();
        let _ = w;
        let g = Grid::new(&s, &s.robots[0]);
        assert!(g.spread[1] > 0.65 && g.spread[1] < 0.9, "{:?}", g.spread);
        assert!(g.low_at(vector![5., 2.5, 0.]) && g.low_at(vector![4.4, 1., 0.]));
        assert!(!g.low_at(vector![3., 2.5, 0.]) && !g.low_at(vector![7., 2.5, 0.]));
    }
    // A target just behind a thin wall (a barrier rail, a fence) is within the short last
    // stretch that used to go straight, so the bot pressed into the wall all match. It now
    // goes round the wall's end.
    #[test]
    fn a_target_behind_a_thin_wall_is_reached_round_it() {
        let mut s: Season = serde_json::from_str(include_str!("../../seasons/range.json")).unwrap();
        s.blocks = vec![serde_json::from_value(serde_json::json!({"id": "rail",
            "center": [3.5, 2.5, 0.15], "size": [3., 0.02, 0.3], "pitch": 0.0}))
        .unwrap()];
        let mut g = Grid::new(&s, &s.robots[0]);
        let (from, to) = (vector![3.5, 2.1, 0.], vector![3.5, 2.75, 0.]);
        assert!(g.crosses_solid(from, to));
        assert!(!g.crosses_solid(from, vector![3.5, 1.5, 0.]));
        // On the block itself is not behind it.
        assert!(!g.crosses_solid(from, vector![3.0, 2.5, 0.]));
        let step = g.steer(0, from, to - from);
        assert!(
            step.x.abs() > 0.5 && step.y.abs() < step.x.abs(),
            "steered {step:?} into the wall"
        );
        // Pressed against the wall in a corner whose open cells are all on this side: back off
        // into the open first, never through the wall. Close the far side so the search
        // from the start finds no open neighbour.
        let pinned = vector![3.5, 2.45, 0.];
        assert!(!g.open[g.index(pinned)]);
        match g.plan(pinned, to) {
            Route::Via(v) => assert!(v.y < 2.5, "escaped through the wall to {v:?}"),
            Route::Direct => panic!("drove straight through the wall"),
            Route::Blocked => panic!("blocked"),
        }
    }
    // A route that starts with a short step to the side. The bot used to turn to face that step,
    // then turn back to the leg after it, drift off its cell while turning and start again.
    #[test]
    fn a_waypoint_beside_the_bot_is_passed_and_not_faced() {
        let mut s: Season = serde_json::from_str(include_str!("../../seasons/range.json")).unwrap();
        let half = s.robots[0].profile.size[1] / 2.;
        s.blocks = vec![serde_json::from_value(serde_json::json!({"id": "wall",
            "center": [4., 1.4 - half, 0.5], "size": [1., 1., 1.], "pitch": 0.0}))
        .unwrap()];
        let (from, to) = (vector![2.5, 1.7, 0.], vector![5.5, 1.7, 0.]);
        let mut old = Grid::new(&s, &s.robots[0]);
        let step = old.steer(0, from, to - from);
        assert_eq!(old.facing(step), step);
        let Route::Via(v) = old.next else {
            panic!("the test needs a waypoint")
        };
        let near = v - vector![0.05, 0.2, 0.];
        let mut g = Grid::new(&s, &s.robots[0]);
        g.smooth = true;
        for grid in [&mut old, &mut g] {
            grid.next = Route::Via(v);
            grid.beyond = vector![5.5, v.y, 0.];
            grid.until = 100;
        }
        let (before, now) = (old.steer(1, near, to - near), g.steer(1, near, to - near));
        assert!(old.facing(before).angle(&Vector::x()) > 1.);
        assert!(g.facing(now).angle(&Vector::x()) < 0.1, "{now:?}");
        // Same direction to drive in; the old one crawls up to the waypoint.
        assert!(before.angle(&now) < 1e-3 && now.norm() > 2. * before.norm());
        // Round a right angle there is nothing to carry over: it stops for the corner.
        g.beyond = v + vector![-1., 0., 0.];
        assert!((g.steer(2, near, to - near).norm() - before.norm()).abs() < 1e-3);
        // Farther off it faces where it drives.
        let far = v - vector![1.5, 0., 0.];
        let way = g.steer(3, far, to - far);
        assert_eq!(g.facing(way), way);
    }
    #[test]
    fn a_bot_passes_a_waypoint_only_as_fast_as_the_wall_behind_it_allows() {
        let mut s: Season = serde_json::from_str(include_str!("../../seasons/range.json")).unwrap();
        // The waypoint is at 3 m, the turn after it 45 degrees, and the bot's front meets the
        // wall 0.5 m farther on.
        let half = s.robots[0].profile.size[0] / 2.;
        let carried = |s: &Season, from: f32| {
            let mut g = Grid::new(s, &s.robots[0]);
            g.smooth = true;
            g.next = Route::Via(vector![3., 2.5, 0.]);
            g.beyond = vector![5., 4.5, 0.];
            g.until = 100;
            let way = g.steer(1, vector![from, 2.5, 0.], vector![4., 2., 0.]);
            GAIN * (way.norm() - (3. - from))
        };
        s.blocks.clear();
        let open = carried(&s, 2.9);
        s.blocks = vec![serde_json::from_value(serde_json::json!({"id": "wall",
            "center": [3.6 + half, 2.5, 0.5], "size": [0.2, 1., 1.], "pitch": 0.0}))
        .unwrap()];
        let walled = carried(&s, 2.9);
        // Speed towards the wall, which has to be gone within that half metre.
        let brake = s.robots[0].profile.grip * 9.81 / 2.;
        let most = (2. * brake * 0.5).sqrt() / (0.5f32).sqrt();
        println!("past the waypoint: {open:.2} m/s in the open, {walled:.2} before a wall");
        assert!(open > 1.25 * most, "{open} {most}");
        assert!(walled < most && walled > 0.7 * most, "{walled} {most}");
        // Backing out follows the same rule, and a wall behind the bot does not hold it.
        let g = Grid::new(&s, &s.robots[0]);
        assert!(g.pace(vector![3., 2.5, 0.], Vector::x()) < 2.3);
        assert!(g.pace(vector![3.49, 2.5, 0.], -Vector::x()) > 3.);
    }
    // A barrier that meets a low base with a gap narrower than the robot (Charged Up's, 1 cm
    // on the official CAD). A bot pressed into the corner used to plan its way out through
    // the gap toward a target beyond it, and pushed into the barrier all match.
    #[test]
    fn a_bot_in_a_corner_does_not_leave_through_a_gap_narrower_than_itself() {
        let mut s: Season = serde_json::from_str(include_str!("../../seasons/range.json")).unwrap();
        s.robots[0].profile.size = [0.9, 0.9, 0.45];
        s.blocks = serde_json::from_value(serde_json::json!([
            {"id": "base", "center": [8.5, 1.25, 0.06], "size": [3., 2.5, 0.12], "pitch": 0.0},
            {"id": "rail", "center": [5.495, 2.5, 0.15], "size": [2.99, 0.02, 0.3], "pitch": 0.0}
        ]))
        .unwrap();
        let mut g = Grid::new(&s, &s.robots[0]);
        // Square against both walls, its target beyond the gap, and a teammate standing in
        // the way back out (which it plans round).
        let pinned = vector![6.53, 2.03, 0.];
        let target = vector![7.4, 3.3, 0.];
        assert!(!g.open[g.index(pinned)]);
        g.detour(&[(vector![6.2, 1.4, 0.], 0.64)], 100);
        match g.plan(pinned, target) {
            Route::Via(v) => assert!(
                !(v.y > 2.5 && v.x > 6.5),
                "left through the gap toward {v:?}"
            ),
            Route::Direct => panic!("drove straight at the gap"),
            Route::Blocked => panic!("blocked"),
        }
    }
    // Pushed into the opponent's zone and square against its barrier, a bot's shortest way out
    // was through the barrier: it pressed on the wall for the rest of the match while opponents
    // drew a foul at every touch.
    #[test]
    fn a_bot_against_a_wall_inside_a_barred_zone_leaves_on_its_own_side() {
        let mut s: Season = serde_json::from_str(include_str!("../../seasons/range.json")).unwrap();
        s.robots[0].profile.size = [0.8, 0.8, 0.45];
        s.robots[0].bot = Some(Bot {
            role: Role::Scorer,
            speed_scale: 1.,
            reaction_ticks: 7,
            steering_noise: 0.,
        });
        // The zone is the corner below the rail; the free side of the rail is a step away.
        s.blocks = vec![serde_json::from_value(serde_json::json!({"id": "rail",
            "center": [8.5, 2.9, 0.15], "size": [3., 0.02, 0.3], "pitch": 0.0}))
        .unwrap()];
        s.rules = Some(
            serde_json::from_value(
                serde_json::json!([{"id":"foul","on":"RobotEnter","source":"Exercise 1",
                "when":{"Overlaps":{"min":[7,0,0],"max":[10,2.2,3]}},"effects":[{"Penalty":5}]}]),
            )
            .unwrap(),
        );
        s.bot_avoid =
            serde_json::from_value(serde_json::json!([{"rule":"foul","side":0}])).unwrap();
        let mut g = Grid::new(&s, &s.robots[0]);
        g.set_phase(0);
        let mut at = vector![8.6, 2.48, 0.];
        assert!(g.barred_at(at) && !g.open[g.index(at)]);
        for tick in 0..2000 {
            let way = g.steer(tick, at, vector![0., 1.5, 0.]);
            assert!(way.norm() > 1e-3, "gave up at {at:?}");
            at += way.cap_magnitude(0.03);
            assert!(at.y < 2.9 || at.x < 7., "through the rail at {at:?}");
            if !g.barred_at(at) {
                return;
            }
        }
        panic!("still inside at {at:?}");
    }
    // Turning beside a loose ramp, a corner climbs its edge and the robot can tip, so routes
    // give one more room when they can, and still use a lane that is the only way.
    #[test]
    fn routes_give_a_hinged_ramp_turning_room_when_there_is_another_way() {
        let mut s: Season = serde_json::from_str(include_str!("../../seasons/range.json")).unwrap();
        s.robots[0].profile.size = [0.8, 0.8, 0.45];
        let ramp = |width: f32| -> Block {
            serde_json::from_value(serde_json::json!({"id": "ramp", "center": [5., 2.5, 0.12],
                "size": [1., width, 0.02], "pitch": 0.4, "hinge": {"limit": 0.6, "mass": 4.0}}))
            .unwrap()
        };
        s.blocks = vec![ramp(1.)];
        let mut g = Grid::new(&s, &s.robots[0]);
        let mut at = vector![2.5, 2.5, 0.];
        let end = vector![7.5, 2.5, 0.];
        for tick in 0..2000 {
            at += g.steer(tick, at, end - at).cap_magnitude(0.03);
            assert!(
                (at.x - 5.).abs() > 0.4 || (at.y - 2.5).abs() > 1.,
                "beside the ramp at {at:?}"
            );
        }
        assert!((at - end).norm() < 0.1, "stopped at {at:?}");
        // A ramp nearly as wide as the field leaves only the lanes beside it.
        s.blocks = vec![ramp(2.9)];
        let mut g = Grid::new(&s, &s.robots[0]);
        let mut at = vector![2.5, 2.5, 0.];
        for tick in 0..2000 {
            at += g.steer(tick, at, end - at).cap_magnitude(0.03);
        }
        assert!((at - end).norm() < 0.1, "the only lane was refused: {at:?}");
    }
    // Blocks placed half a turn apart about the field centre close mirrored cells, so neither
    // alliance gets the wider gap. range.json is 10 m by 5 m: not a whole number of cells.
    #[test]
    fn open_cells_are_the_same_from_both_ends_of_the_field() {
        let mut s: Season = serde_json::from_str(include_str!("../../seasons/range.json")).unwrap();
        let [l, w] = s.field;
        let block = |id: &str, x: f32, y: f32| -> Block {
            serde_json::from_value(serde_json::json!({"id": id, "center": [x, y, 0.4],
                "size": [0.3, 0.3, 0.8], "pitch": 0.0}))
            .unwrap()
        };
        s.blocks = vec![block("a", 2.1, 1.7), block("b", l - 2.1, w - 1.7)];
        let g = Grid::new(&s, &s.robots[0]);
        let n = g.open.len();
        assert!(g.open.contains(&false) && (0..n).all(|i| g.open[i] == g.open[n - 1 - i]));
        assert!((g.point(0) + g.point(n - 1) - vector![l, w, 0.]).norm() < 1e-4);
    }
    #[test]
    fn short_range_target_across_a_barred_boundary_gets_no_shortcut() {
        let mut g = grid(serde_json::json!(["practice"]));
        g.set_phase(0);
        let (pos, delta) = (vector![1.6, 2.5, 0.], vector![0.8, 0., 0.]);
        assert!(!g.barred_at(pos) && !g.barred_at(pos + delta));
        let out = g.steer(0, pos, delta);
        assert_ne!(out, delta);
        assert!(out.norm() < 1e-6, "sealed wall: hold, got {out:?}");
    }
    #[test]
    fn keep_out_slides_along_a_barred_band_and_frees_a_robot_already_inside() {
        let mut g = grid(serde_json::json!(["practice"]));
        g.set_phase(0);
        // The band bars x in about 1.67..2.35.
        let near = vector![1.5, 2.5, 0.];
        assert!(!g.barred_at(near));
        assert_eq!(g.keep_out(near, vector![1., 0., 0.]), Vector::zeros());
        assert_eq!(g.keep_out(near, vector![1., 0.5, 0.]), vector![0., 0.5, 0.]);
        assert_eq!(
            g.keep_out(near, vector![-1., 0.5, 0.]),
            vector![-1., 0.5, 0.]
        );
        // Far enough away, heading at the band is still free.
        let far = vector![1.0, 2.5, 0.];
        assert_eq!(g.keep_out(far, vector![1., 0., 0.]), vector![1., 0., 0.]);
        // Already inside (pushed in, or the phase just closed it): any way out is allowed.
        let inside = vector![2.0, 2.5, 0.];
        assert!(g.barred_at(inside));
        assert_eq!(g.keep_out(inside, vector![1., 0., 0.]), vector![1., 0., 0.]);
    }
    #[test]
    fn phase_change_drops_the_cached_waypoint() {
        let mut g = grid(serde_json::json!(["b"]));
        let (pos, delta) = (vector![1.0, 2.5, 0.], vector![3., 0., 0.]);
        g.set_phase(0);
        assert_eq!(g.steer(0, pos, delta), delta);
        assert_eq!(g.steer(5, pos, delta), delta);
        g.set_phase(1);
        let out = g.steer(6, pos, delta);
        assert_ne!(out, delta, "cache must not survive the phase change");
        assert!(!g.barred_at(pos + out));
        g.set_phase(0);
        assert_eq!(g.steer(7, pos, delta), delta);
    }
    #[test]
    fn robot_inside_a_barred_cell_heads_out() {
        let mut g = grid(serde_json::json!(["practice"]));
        g.set_phase(0);
        let out = g.steer(0, vector![1.95, 2.5, 0.], vector![3., 0., 0.]);
        assert!(out.norm() > 0.05 && out.x.abs() > 0.05);
        assert!(!g.barred_at(vector![1.95, 2.5, 0.] + out));
    }
}

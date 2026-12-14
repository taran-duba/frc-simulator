//! Static clearance grid. Only controllers consult this map. Rapier resolves contacts.
use super::*;
const CELL: f32 = 0.24;
pub(super) struct Grid {
    width: usize,
    open: Vec<bool>,
    next: Option<Vector<f32>>,
    until: u32,
}
impl Grid {
    pub fn new(s: &Season, p: &Profile) -> Self {
        let [l, w] = s.field;
        let width = (l / CELL).ceil() as usize;
        let mut grid = Self {
            width,
            open: vec![true; width * (w / CELL).ceil() as usize],
            next: None,
            until: 0,
        };
        let margin = p.size[0].max(p.size[1]) * 0.55;
        for i in 0..grid.open.len() {
            let v = grid.point(i);
            grid.open[i] = v.x >= margin
                && v.y >= margin
                && v.x <= l - margin
                && v.y <= w - margin
                && !s.blocks.iter().any(|b| {
                    let [a, breadth, h] = b.size;
                    let [x, y, z] = b.center;
                    let (sin, cos) = b.pitch.sin_cos();
                    let height = (sin.abs() * a + cos.abs() * h) / 2.;
                    let gentle = b.pitch.abs() > 0.01 && b.pitch.abs() < 0.38 && z - height < 0.05;
                    let (sy, cy) = b.yaw.unwrap_or_default().sin_cos();
                    let dx = x - v.x;
                    let dy = y - v.y;
                    !gentle
                        && z - height < p.size[2]
                        && z + height > 0.03
                        && (dx * cy + dy * sy).abs() < (a * cos.abs() + h * sin.abs()) / 2. + margin
                        && (dy * cy - dx * sy).abs() < breadth / 2. + margin
                })
        }
        grid
    }
    fn point(&self, i: usize) -> Vector<f32> {
        vector![
            (i % self.width) as f32 + 0.5,
            (i / self.width) as f32 + 0.5,
            0.
        ] * CELL
    }
    fn index(&self, p: Vector<f32>) -> usize {
        let row = ((p.y / CELL) as usize).min(self.open.len() / self.width - 1);
        row * self.width + ((p.x / CELL) as usize).min(self.width - 1)
    }
    // Search nearby firing poses when the requested point lies inside an obstacle.
    pub fn approach(
        &self,
        target: Vector<f32>,
        heading: f32,
        range: f32,
        retries: usize,
    ) -> Option<Vector<f32>> {
        let mut skipped = 0;
        for n in 0usize..48 {
            let offset = n.div_ceil(2) as f32 * std::f32::consts::TAU / 48.;
            let h = heading + if n % 2 == 0 { -offset } else { offset };
            let v = target - vector![h.cos(), h.sin(), 0.] * range;
            let index = self.index(v);
            if self.open[index] && (self.point(index) - v).norm() < CELL {
                if skipped == retries % 5 {
                    return Some(v);
                }
                skipped += 1;
            }
        }
        None
    }
    fn clear(&self, a: Vector<f32>, b: Vector<f32>) -> bool {
        let steps = ((a - b).norm() * 2. / CELL).ceil() as usize;
        (1..=steps).all(|i| self.open[self.index(a + (b - a) * (i as f32 / steps as f32))])
    }
    fn plan(&self, start: Vector<f32>, end: Vector<f32>) -> Option<Vector<f32>> {
        if self.clear(start, end) {
            return None;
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
                    && self.open[j]
                    && parent[j] == usize::MAX
                    && ((i % self.width).abs_diff(j % self.width) <= 1)
                {
                    parent[j] = i;
                    queue.push_back(j)
                }
            }
        }
        while best != src && parent[best] != src && !self.clear(start, self.point(best)) {
            best = parent[best]
        }
        (best != src).then(|| self.point(best))
    }
    pub fn steer(&mut self, tick: u32, pos: Vector<f32>, delta: Vector<f32>) -> Vector<f32> {
        if tick >= self.until {
            self.next = self.plan(pos, pos + delta);
            self.until = tick + 22;
        }
        if delta.norm() < 0.85 {
            return delta;
        }
        self.next.map_or(delta, |v| v - pos)
    }
}

use super::*;

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub enum SupplyMode {
    Hold,
    Dump,
    Auto,
}

pub(super) struct Gate {
    pub stock: VecDeque<usize>,
    mode: SupplyMode,
    phase: Option<usize>,
    next: u32,
    blocked: bool,
}

#[derive(Serialize)]
pub struct SourceState {
    pub remaining: usize,
    pub open: bool,
    pub mode: SupplyMode,
    pub enabled: bool,
    pub blocked: bool,
}

pub(super) fn stage(season: &Season, balls: &mut Vec<Ball>) -> Vec<Gate> {
    season
        .sources
        .iter()
        .flatten()
        .enumerate()
        .map(|(j, s)| {
            let start = balls.len();
            for _ in 0..s.stock {
                balls.push(Ball {
                    kind: season.piece_index(s.piece_type.as_deref()).unwrap(),
                    life: Life::Reserve(j),
                    previous: s.outlet,
                    last: None,
                    release: None,
                    fresh: false,
                    owner: None,
                    handlers: 0,
                });
            }
            Gate {
                stock: (start..balls.len()).collect(),
                mode: if !s.open {
                    SupplyMode::Hold
                } else if s.throw.is_some() {
                    SupplyMode::Auto
                } else {
                    SupplyMode::Dump
                },
                phase: None,
                next: 0,
                blocked: false,
            }
        })
        .collect()
}

impl Game {
    pub(super) fn source_states(&self) -> Vec<SourceState> {
        self.season
            .sources
            .iter()
            .flatten()
            .zip(&self.gates)
            .map(|(s, g)| {
                let enabled = (g.mode != SupplyMode::Auto || self.active()[s.side])
                    && !self.done()
                    && s.phases.contains(&self.season.phases[self.phase].id);
                SourceState {
                    remaining: g.stock.len(),
                    open: g.mode != SupplyMode::Hold,
                    mode: g.mode,
                    enabled,
                    blocked: enabled && g.blocked,
                }
            })
            .collect()
    }
    pub fn gate(&mut self, index: usize, open: bool) -> Result<()> {
        self.supply(
            index,
            if open {
                SupplyMode::Dump
            } else {
                SupplyMode::Hold
            },
        )
    }
    pub fn supply(&mut self, index: usize, mode: SupplyMode) -> Result<()> {
        ensure!(!self.done(), "Run ended");
        let gate = self.gates.get_mut(index).context("Unknown source")?;
        let source = &self.season.sources.as_ref().unwrap()[index];
        ensure!(
            mode != SupplyMode::Auto || source.throw.is_some(),
            "Throw unavailable"
        );
        ensure!(!gate.stock.is_empty(), "Empty source");
        if gate.mode != mode {
            gate.mode = mode;
            gate.blocked = false;
            gate.next = self.tick;
            self.log(
                format!("{mode:?} {}", source.id),
                None,
                None,
                source.side,
                0,
            );
        }
        Ok(())
    }
    // Rule requests use finite stock, ordinary obstruction checks and the
    // existing cooldown, even across rapid close/reopen sequences.
    pub(super) fn set_source(&mut self, id: &str, open: bool) {
        let (i, source) = self
            .season
            .sources
            .iter()
            .flatten()
            .enumerate()
            .find(|(_, s)| s.id == id)
            .expect("validated source");
        let gate = &mut self.gates[i];
        gate.mode = if !open {
            SupplyMode::Hold
        } else if source.throw.is_some() {
            SupplyMode::Auto
        } else {
            SupplyMode::Dump
        };
        gate.blocked = false;
    }
    pub(super) fn feed(&mut self) {
        let active = self.active();
        for j in 0..self.gates.len() {
            let source = &self.season.sources.as_ref().unwrap()[j];
            let gate = &mut self.gates[j];
            if gate.mode == SupplyMode::Hold
                || gate.stock.is_empty()
                || !source.phases.contains(&self.season.phases[self.phase].id)
            {
                continue;
            }
            let auto = gate.mode == SupplyMode::Auto;
            if auto && !active[source.side] {
                continue;
            }
            if auto && gate.phase != Some(self.phase) {
                gate.next = self.tick;
            }
            gate.phase = Some(self.phase);
            if self.tick < gate.next {
                continue;
            }
            let (origin, velocity, interval, action) = if auto {
                let t = source.throw.as_ref().unwrap();
                // Stable angular error per release, independent of rendering and bot decisions.
                let mix = self
                    .seed
                    .wrapping_add(gate.stock[0] as u32)
                    .wrapping_mul(2654435761);
                let error = (2. * (mix as f32 / u32::MAX as f32) - 1.) * t.spread;
                let (sin, cos) = error.sin_cos();
                let [x, y, z] = t.velocity;
                (
                    t.outlet,
                    [x * cos - y * sin, y * cos + x * sin, z],
                    t.interval,
                    "Throw",
                )
            } else {
                (source.outlet, source.velocity, source.interval, "Feed")
            };
            let piece = self.season.piece_at(self.balls[gate.stock[0]].kind);
            let spot = self.world.release_spot(origin, piece.extent());
            gate.blocked = spot.is_none();
            let Some(origin) = spot else {
                continue;
            };
            let id = gate.stock.pop_front().unwrap();
            gate.next = self.tick + interval;
            self.balls[id].previous = origin;
            self.balls[id].handlers = 0;
            self.balls[id].owner = source.reserved.unwrap_or(false).then_some(source.side);
            self.balls[id].life = Life::Free(self.world.ball(piece, origin, velocity));
            self.log(
                format!("{action} {}", source.id),
                None,
                Some(id),
                source.side,
                0,
            );
        }
    }
}

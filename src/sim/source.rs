use super::*;

pub(super) struct Gate {
    pub stock: VecDeque<usize>,
    open: bool,
    next: u32,
    blocked: bool,
}

#[derive(Serialize)]
pub struct SourceState {
    pub remaining: usize,
    pub open: bool,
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
                    life: Life::Reserve(j),
                    previous: s.outlet,
                    last: None,
                    release: None,
                });
            }
            Gate {
                stock: (start..balls.len()).collect(),
                open: s.open,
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
                let enabled = !self.done() && s.phases.contains(&self.season.phases[self.phase].id);
                SourceState {
                    remaining: g.stock.len(),
                    open: g.open,
                    enabled,
                    blocked: enabled && g.blocked,
                }
            })
            .collect()
    }
    pub fn gate(&mut self, index: usize, open: bool) -> Result<()> {
        ensure!(!self.done(), "Run ended");
        let gate = self.gates.get_mut(index).context("Unknown source")?;
        ensure!(!gate.stock.is_empty(), "Empty source");
        if gate.open != open {
            gate.open = open;
            gate.blocked = false;
            let source = &self.season.sources.as_ref().unwrap()[index];
            let action = if open { "Open" } else { "Close" };
            self.log(
                format!("{action} {}", source.id),
                None,
                None,
                source.side,
                0,
            );
        }
        Ok(())
    }
    pub(super) fn feed(&mut self) {
        for j in 0..self.gates.len() {
            let source = &self.season.sources.as_ref().unwrap()[j];
            let gate = &mut self.gates[j];
            if !gate.open
                || gate.stock.is_empty()
                || self.tick < gate.next
                || !source.phases.contains(&self.season.phases[self.phase].id)
            {
                continue;
            }
            gate.blocked = !self.world.clear(source.outlet, self.season.piece.radius);
            if gate.blocked {
                continue;
            }
            let id = gate.stock.pop_front().unwrap();
            gate.next = self.tick + source.interval;
            self.balls[id].life = Life::Free(self.world.ball(
                &self.season.piece,
                source.outlet,
                source.velocity,
            ));
            self.log(
                format!("Feed {}", source.id),
                None,
                Some(id),
                source.side,
                0,
            );
        }
    }
}

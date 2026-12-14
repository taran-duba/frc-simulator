use super::*;
#[derive(serde::Deserialize)]
pub struct Sample {
    intervals: Vec<u64>,
    lost: usize,
    mesh_frames: usize,
    poll_ms: f64,
    ipc_ms: f64,
    three: bool,
    hidden: usize,
    width: usize,
    height: usize,
    pixel_ratio: f64,
}
#[derive(Default)]
pub struct Timing {
    pub ticks: Vec<u64>,
    elapsed: f64,
    pub matches: usize,
    start: Option<Instant>,
    frames: Vec<u64>,
    hidden: usize,
    polls: usize,
    viewport: Value,
    lost: usize,
    mesh_frames: usize,
    max_poll: f64,
    max_ipc: f64,
}
impl Timing {
    pub fn sample(&mut self, sample: Sample) {
        self.lost += sample.lost;
        self.hidden += sample.hidden;
        self.max_poll = self.max_poll.max(sample.poll_ms);
        self.max_ipc = self.max_ipc.max(sample.ipc_ms);
        self.polls += 1;
        if sample.three != self.three() {
            return;
        }
        self.viewport = json!([sample.width, sample.height, sample.pixel_ratio]);
        self.mesh_frames += sample.mesh_frames;
        self.frames.extend(sample.intervals.into_iter().take(512));
    }
    pub fn three(&self) -> bool {
        self.matches % 2 == 1
    }
    pub fn begin(&mut self) {
        self.start = Some(Instant::now())
    }
    fn report(&mut self, game: &Game, late: usize) -> Result<bool> {
        ensure!(
            game.done()
                && !self.ticks.is_empty()
                && self.ticks.len() == game.tick as usize
                && game.conserved(),
            "Incomplete run"
        );
        let snap = game.snapshot();
        ensure!(snap.fault.is_none(), "Simulation fault");
        let seconds = self
            .start
            .take()
            .context("Missing start")?
            .elapsed()
            .as_secs_f64();
        self.elapsed += seconds;
        self.frames.sort_unstable();
        let fps = |p: usize| {
            self.frames
                .get(self.frames.len() * p / 100)
                .filter(|&&us| us > 0)
                .map(|&us| 1e6 / us as f64)
        };
        let data = json!({"view":if self.three(){"3D"}else{"2D"},"seconds":seconds,"frames":self.frames.len(),
            "lost":self.lost,"mesh_frames":self.mesh_frames,"max_poll_ms":self.max_poll,"max_ipc_ms":self.max_ipc,
            "factor":game.tick as f64/(100.*seconds),
            "p50_ms":fps(50).map(|f|1000./f),"p95_ms":fps(95).map(|f|1000./f),"p99_ms":fps(99).map(|f|1000./f),
            "median_fps":fps(50),"p01_fps":fps(99),"mean_fps":self.frames.len() as f64/seconds,
            "viewport":self.viewport,"hidden":self.hidden,"polls":self.polls});
        self.matches += 1;
        let ticks = &mut self.ticks;
        ticks.sort_unstable();
        let result = json!({"match":self.matches,"total":self.elapsed,"render":data,
            "config":hash(&serde_json::to_vec(&game.season)?),"seed":game.seed,
            "ledger":hash(&serde_json::to_vec(&game.ledger)?),"score":snap.score,
            "tick":game.tick,"pieces":snap.pieces.len(),"robots":snap.robots.len(),
            "p50_us":ticks[ticks.len()/2],"p99_us":ticks[ticks.len()*99/100],"max_us":ticks.last(),
            "overruns":ticks.iter().filter(|&&n|n>10000).count(),"late":late});
        eprintln!("METRIC {result}");
        ticks.clear();
        self.frames.clear();
        self.hidden = 0;
        self.lost = 0;
        self.mesh_frames = 0;
        self.max_poll = 0.;
        self.max_ipc = 0.;
        self.polls = 0;
        self.viewport = Value::Null;
        Ok(self.elapsed < 1800.)
    }
}
impl Session {
    pub fn finish_match(&mut self) -> Result<()> {
        self.running = false;
        if let Some(timing) = &mut self.timing {
            if timing.report(&self.game, self.late)? {
                self.reset(self.project(), self.tags.clone())?;
                self.timing.as_mut().unwrap().begin();
                self.running = true;
            }
        }
        Ok(())
    }
}

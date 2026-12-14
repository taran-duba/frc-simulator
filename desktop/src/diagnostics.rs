use super::*;

#[derive(Default)]
pub struct Timing {
    pub ticks: Vec<u64>,
    pub elapsed: f64,
    pub matches: usize,
}
impl Timing {
    pub fn report(&mut self, data: Value, game: &Game, late: usize) -> Result<bool> {
        ensure!(
            game.done()
                && !self.ticks.is_empty()
                && self.ticks.len() == game.tick as usize
                && game.conserved(),
            "Incomplete run"
        );
        let snap = game.snapshot();
        ensure!(snap.fault.is_none(), "Simulation fault");
        self.elapsed += data["seconds"].as_f64().context("duration")?;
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
        Ok(self.elapsed < 1800.)
    }
}

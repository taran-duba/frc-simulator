//! `experiment_start` and `experiment_plan` payloads: parsing, validation and building the core
//! spec from the current project. Every check the core makes is made again by the core; the
//! checks here exist to give a team member a message about their request, not about JSON.
use super::*;
use anyhow::bail;
use frc_sim::experiment::{
    self as xp, parameters, range::RangeSpec, sweep::SweepSpec, Arm, Change, Engine,
    ExperimentSpec, Kind,
};

/// The parsed request.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    kind: Kind,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    question: Option<String>,
    /// Focus robot.
    slot: usize,
    /// A preset count (5, 10 or 30) or an explicit list of seeds.
    seeds: Value,
    /// Worker threads; default and maximum `experiment::default_threads()`.
    #[serde(default)]
    pub threads: Option<usize>,
    /// The project epoch the setup was made against; a mismatch is refused.
    #[serde(default)]
    pub epoch: Option<u64>,
    /// SingleVariable and Sensitivity: parameter id.
    #[serde(default)]
    parameter: Option<String>,
    /// SingleVariable: the variant's value, in the parameter's unit.
    #[serde(default)]
    value: Option<f64>,
    /// Sensitivity: the values to sweep; the first is the reference.
    #[serde(default)]
    values: Option<Vec<f64>>,
    /// Sensitivity: metric key, default `focus.direct_points`.
    #[serde(default)]
    metric: Option<String>,
    /// Archetype and Alliance: whole robots replacing the project's robot in a slot. Range: the
    /// second design, if there is one.
    #[serde(default)]
    robots: Vec<Replacement>,
    /// Archetype and Alliance: single field edits on a robot, applied after replacements.
    #[serde(default)]
    edits: Vec<Edit>,
    /// Archetype and Alliance: arm labels, default "A: current project" and "B: variant". Range:
    /// one name per design, default the robots' ids.
    #[serde(default)]
    labels: Option<Vec<String>>,
    /// Archetype and Range: the robot A runs in the focus slot, default the project's.
    #[serde(default)]
    baseline: Option<Value>,
    /// Archetype and Range: who else is on the field, default the project's robots.
    #[serde(default)]
    field: Option<Field>,
}
#[derive(serde::Deserialize, Clone, Copy, PartialEq)]
enum Field {
    /// The focus robot alone.
    Solo,
    /// The project's robots, with empty places filled from the installed game.
    Full,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Replacement {
    slot: usize,
    robot: Value,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    slot: usize,
    /// JSON pointer relative to the robot, for example `/profile/speed`.
    path: String,
    value: Value,
}

impl Request {
    /// True when empty places are filled from the installed game.
    pub(crate) fn full(&self) -> bool {
        self.field == Some(Field::Full)
    }
}

/// What a job will run.
pub(crate) enum Plan {
    Experiment {
        spec: Box<ExperimentSpec>,
        changes: Vec<Change>,
    },
    Sweep {
        spec: Box<SweepSpec>,
        effective: Vec<f64>,
    },
    Range {
        spec: Box<RangeSpec>,
        /// Matches it plays: designs x levels x seeds.
        trials: usize,
    },
}
impl Plan {
    pub(crate) fn kind(&self) -> Kind {
        match self {
            Plan::Experiment { spec, .. } => spec.kind,
            Plan::Sweep { .. } => Kind::Sensitivity,
            Plan::Range { .. } => Kind::Range,
        }
    }
    pub(crate) fn name(&self) -> &str {
        match self {
            Plan::Experiment { spec, .. } => &spec.name,
            Plan::Sweep { spec, .. } => &spec.name,
            Plan::Range { spec, .. } => &spec.name,
        }
    }
    /// Trials the job runs.
    pub(crate) fn total(&self) -> usize {
        match self {
            Plan::Experiment { spec, .. } => spec.seeds.len() * 2,
            Plan::Sweep { spec, .. } => spec.seeds.len() * spec.values.len(),
            Plan::Range { trials, .. } => *trials,
        }
    }
    /// The plan as the UI shows it before running: what changes, what is held constant.
    pub(crate) fn describe(&self) -> Value {
        match self {
            Plan::Range { spec, trials } => {
                let levels: Vec<Value> = xp::range::levels()
                    .unwrap_or_default()
                    .iter()
                    .map(|l| json!({"id":l.id,"label":l.label,"basis":l.basis}))
                    .collect();
                json!({"kind":Kind::Range,"name":spec.name,"question":spec.question,
                "slot":spec.slot,"seeds":spec.seeds,"trials":trials,"labels":spec.labels,
                "levels":levels,"primary":xp::primary_metric(Kind::Range)})
            }
            Plan::Experiment { spec, changes } => {
                json!({"kind":spec.kind,"name":spec.name,"question":spec.question,"slot":spec.slot,
                "seeds":spec.seeds,"trials":self.total(),"labels":[spec.baseline.label,spec.variant.label],
                "parameter":spec.parameter,"changes":changes,
                "held_constant":xp::held_constant(spec, changes, &Engine::current(None)),
                "primary":xp::primary_metric(spec.kind)})
            }
            Plan::Sweep { spec, effective } => {
                json!({"kind":Kind::Sensitivity,"name":spec.name,"question":spec.question,
                "slot":spec.slot,"seeds":spec.seeds,"trials":self.total(),"parameter":spec.parameter,
                "values":spec.values,"effective":effective,"primary":spec.metric})
            }
        }
    }
}

/// Parses a request payload.
pub(crate) fn parse(data: &Value) -> Result<Request> {
    serde_json::from_value(data.clone()).map_err(|e| {
        anyhow::anyhow!(
            "E_REQUEST the experiment request is not valid: {e}. Expected kind, slot and seeds, plus the fields of that kind"
        )
    })
}

/// Worker threads for a request: the default, or the request clamped to the default.
pub(crate) fn threads(requested: Option<usize>) -> Result<usize> {
    let cap = xp::default_threads();
    match requested {
        None => Ok(cap),
        Some(0) => bail!("E_THREADS use at least 1 worker thread"),
        Some(n) => Ok(n.min(cap)),
    }
}

fn seeds(value: &Value, max: usize) -> Result<Vec<u32>> {
    if let Some(n) = value.as_u64() {
        ensure!(
            xp::SEED_PRESETS.iter().any(|p| u64::from(*p) == n),
            "E_SEEDS choose a preset of {:?} seeds, or list the seeds explicitly",
            xp::SEED_PRESETS
        );
        let list = xp::first_seeds(n as u32);
        ensure!(
            list.len() <= max,
            "E_SEEDS this kind of experiment takes at most {max} seeds"
        );
        return Ok(list);
    }
    let list = value
        .as_array()
        .context("E_SEEDS seeds must be a preset count (5, 10 or 30) or a list of whole numbers")?;
    ensure!(
        (1..=max).contains(&list.len()),
        "E_SEEDS list 1 to {max} seeds, got {}",
        list.len()
    );
    list.iter()
        .map(|s| {
            s.as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .with_context(|| {
                    format!("E_SEEDS {s} is not a seed (a whole number 0 to 4294967295)")
                })
        })
        .collect()
}

/// Sets the value at a JSON pointer, creating the last member of an existing object.
fn set_pointer(target: &mut Value, path: &str, value: Value) -> Result<()> {
    ensure!(
        path.starts_with('/') && path.len() > 1,
        "E_EDIT {path:?} is not a field path. Use a JSON pointer such as /profile/speed; replace the whole robot with `robots` instead"
    );
    let (parent, last) = path.rsplit_once('/').unwrap_or(("", path));
    let last = last.replace("~1", "/").replace("~0", "~");
    let holder = target
        .pointer_mut(parent)
        .with_context(|| format!("E_EDIT {path}: the robot has no field {parent}"))?;
    match holder {
        Value::Object(map) => {
            map.insert(last, value);
        }
        Value::Array(items) => {
            let i: usize = last
                .parse()
                .ok()
                .filter(|i| *i < items.len())
                .with_context(|| format!("E_EDIT {path}: no list item {last}"))?;
            items[i] = value;
        }
        _ => bail!("E_EDIT {path}: {parent} is a single value, not a group of fields"),
    }
    Ok(())
}

fn text(field: Option<&String>, what: &str) -> Result<()> {
    ensure!(field.is_none(), "E_REQUEST {what}");
    Ok(())
}

/// Puts A's robot and the requested field into the season, and points the request at the focus
/// robot's slot there. `stock` is the installed game's own robots. Both arms get the result, so
/// partners and opponents are the same in A and B.
pub(crate) fn line_up(req: &mut Request, season: &mut Season, stock: &[Robot]) -> Result<()> {
    if req.baseline.is_none() && req.field.is_none() {
        return Ok(());
    }
    ensure!(
        matches!(req.kind, Kind::Archetype | Kind::Range),
        "E_REQUEST only an archetype experiment or a range takes baseline and field"
    );
    let focus = season
        .robots
        .get_mut(req.slot)
        .with_context(|| format!("E_SLOT robot slot {} does not exist", req.slot))?;
    if let Some(robot) = req.baseline.take() {
        *focus = serde_json::from_value(robot).context("E_ROBOT A's robot is not valid")?;
    }
    match req.field {
        Some(Field::Solo) => {
            ensure!(
                req.robots
                    .iter()
                    .map(|r| r.slot)
                    .chain(req.edits.iter().map(|e| e.slot))
                    .all(|s| s == req.slot),
                "E_ARCHETYPE a match alone changes only the focus robot"
            );
            season.robots = vec![season.robots.swap_remove(req.slot)];
            req.slot = 0;
            for r in &mut req.robots {
                r.slot = 0;
            }
            for e in &mut req.edits {
                e.slot = 0;
            }
        }
        Some(Field::Full) => {
            let on = |robots: &[Robot], side| robots.iter().filter(|r| r.side == side).count();
            for r in stock {
                if season.robots.iter().any(|x| x.id == r.id)
                    || on(&season.robots, r.side) >= on(stock, r.side)
                {
                    continue;
                }
                // Its own place, or a teammate's the focus robot moved away from.
                let place = std::iter::once(r)
                    .chain(stock.iter().filter(|o| o.side == r.side))
                    .map(|o| o.start)
                    .find(|p| {
                        season
                            .robots
                            .iter()
                            .all(|x| (x.start[0] - p[0]).hypot(x.start[1] - p[1]) >= 0.8)
                    })
                    .with_context(|| {
                        format!(
                            "E_SEASON the robots here leave no free starting place for {} (E_OVERLAP)",
                            r.id
                        )
                    })?;
                season.robots.push(Robot {
                    start: place,
                    ..r.clone()
                });
            }
            ensure!(
                (0..2).all(|side| on(&season.robots, side) > 0),
                "E_OPPONENTS this project has robots on one alliance only and its game has none to add. Add opponents, or compare the robots alone"
            );
        }
        None => {}
    }
    season
        .validate()
        .context("E_SEASON the field for this comparison is not a valid configuration")
}

/// Every bot in a comparison paces the match as a drive team would (`driver.pacing`: fill the
/// hopper before shooting, climb late) unless its robot says otherwise. A bot that shoots each
/// piece as it picks it up scores less than half as much, which hides what a build is worth.
fn paced(season: &mut Season) {
    for r in season.robots.iter_mut().filter(|r| r.bot.is_some()) {
        let driver = r
            .driver
            .take()
            .or_else(|| serde_json::from_value(json!({})).ok());
        r.driver = driver.map(|mut d| {
            d.pacing.get_or_insert(true);
            d
        });
    }
}

/// Builds the plan from the request and the current project's season.
pub(crate) fn plan(req: &Request, season: &Season) -> Result<Plan> {
    let mut plan = build(req, season)?;
    // Each bot then carries the season's `bot_driver` under its own driver fields
    // (`Season::resolved`), so pacing and a one-field driver edit keep the rest of the
    // profile the bot plays with.
    let ready = |s: &mut Season| {
        *s = s.resolved();
        paced(s);
    };
    match &mut plan {
        Plan::Experiment { spec, .. } => {
            ready(&mut spec.baseline.season);
            ready(&mut spec.variant.season);
        }
        Plan::Sweep { spec, .. } => ready(&mut spec.season),
        Plan::Range { spec, .. } => {
            ready(&mut spec.baseline);
            spec.variant.iter_mut().for_each(ready);
        }
    }
    Ok(plan)
}

fn build(req: &Request, season: &Season) -> Result<Plan> {
    ensure!(
        req.slot < season.robots.len(),
        "E_SLOT robot slot {} does not exist; the project has {} robots",
        req.slot,
        season.robots.len()
    );
    let robot_id = season.robots[req.slot].id.clone();
    let none_for = |kind: &str| {
        format!("a {kind} experiment does not take this field; remove it from the request")
    };
    match req.kind {
        Kind::SingleVariable => {
            ensure!(
                req.robots.is_empty() && req.edits.is_empty() && req.labels.is_none(),
                "E_REQUEST a single-variable experiment changes one parameter; use an Archetype experiment to replace or edit a robot"
            );
            ensure!(
                req.values.is_none() && req.metric.is_none(),
                "E_REQUEST values and metric belong to a Sensitivity sweep"
            );
            let id = req
                .parameter
                .as_deref()
                .context("E_PARAMETER choose a parameter")?;
            let value = req
                .value
                .context("E_VALUE enter the variant's value for the parameter")?;
            ensure!(value.is_finite(), "E_VALUE the value must be a number");
            let spec = xp::single_variable(
                season,
                req.slot,
                id,
                value,
                seeds(&req.seeds, xp::MAX_SEEDS)?,
                req.name.clone(),
                req.question.clone(),
            )?;
            let changes = xp::diff(&spec.baseline.season, &spec.variant.season)?;
            Ok(Plan::Experiment {
                spec: Box::new(spec),
                changes,
            })
        }
        Kind::Archetype | Kind::Alliance => {
            let kind = if req.kind == Kind::Archetype {
                "archetype"
            } else {
                "alliance"
            };
            text(req.parameter.as_ref(), &none_for(kind))?;
            text(req.metric.as_ref(), &none_for(kind))?;
            ensure!(
                req.value.is_none() && req.values.is_none(),
                "E_REQUEST {}",
                none_for(kind)
            );
            ensure!(
                !req.robots.is_empty() || !req.edits.is_empty(),
                "E_REQUEST an {kind} experiment needs at least one robot replacement or field edit"
            );
            let question = req.question.clone().context(
                "E_QUESTION state the question this experiment answers (1 to 500 characters)",
            )?;
            let mut variant = season.clone();
            let mut replaced = std::collections::BTreeSet::new();
            for r in &req.robots {
                ensure!(
                    r.slot < season.robots.len(),
                    "E_SLOT replacement for robot slot {} which does not exist",
                    r.slot
                );
                ensure!(
                    replaced.insert(r.slot),
                    "E_REQUEST robot slot {} is replaced twice",
                    r.slot
                );
                variant.robots[r.slot] =
                    serde_json::from_value(r.robot.clone()).with_context(|| {
                        format!(
                            "E_ROBOT the replacement for slot {} ({}) is not a valid robot",
                            r.slot, season.robots[r.slot].id
                        )
                    })?;
            }
            for e in &req.edits {
                let robot = variant.robots.get_mut(e.slot).with_context(|| {
                    format!(
                        "E_SLOT edit {} for robot slot {} which does not exist",
                        e.path, e.slot
                    )
                })?;
                let id = robot.id.clone();
                let mut value = serde_json::to_value(&*robot)?;
                set_pointer(&mut value, &e.path, e.value.clone())
                    .with_context(|| format!("on robot {id}"))?;
                *robot = serde_json::from_value(value).with_context(|| {
                    format!(
                        "E_EDIT {} = {} on robot {id} is not a valid setting",
                        e.path, e.value
                    )
                })?;
            }
            if req.kind == Kind::Archetype {
                let other = req
                    .robots
                    .iter()
                    .map(|r| r.slot)
                    .chain(req.edits.iter().map(|e| e.slot))
                    .find(|s| *s != req.slot);
                if let Some(other) = other {
                    bail!(
                        "E_ARCHETYPE an archetype experiment changes only the focus robot (slot {}, {robot_id}), but the request changes slot {other}. Use an Alliance experiment to change several robots",
                        req.slot
                    );
                }
            }
            variant
                .validate()
                .context("E_SEASON the variant is not a valid configuration")?;
            let changes = xp::diff(season, &variant)?;
            ensure!(
                !changes.is_empty(),
                "E_IDENTICAL the replacements and edits leave every robot as it is. Change something in the variant"
            );
            let [a, b]: [String; 2] = match &req.labels {
                Some(labels) => labels
                    .clone()
                    .try_into()
                    .map_err(|_| anyhow::anyhow!("E_LABEL name both A and B"))?,
                None => ["A: current project".into(), "B: variant".into()],
            };
            let ids: Vec<&str> = {
                let mut slots: Vec<usize> = req
                    .robots
                    .iter()
                    .map(|r| r.slot)
                    .chain(req.edits.iter().map(|e| e.slot))
                    .collect();
                slots.sort_unstable();
                slots.dedup();
                slots
                    .into_iter()
                    .map(|s| season.robots[s].id.as_str())
                    .collect()
            };
            let name = req.name.clone().unwrap_or_else(|| {
                if req.kind == Kind::Archetype {
                    format!("{robot_id} archetype variant")
                } else {
                    format!("Alliance variant: {}", ids.join(", "))
                }
            });
            let spec = ExperimentSpec {
                version: xp::VERSION,
                kind: req.kind,
                name,
                question,
                slot: req.slot,
                baseline: Arm {
                    label: a,
                    season: season.clone(),
                },
                variant: Arm {
                    label: b,
                    season: variant,
                },
                seeds: seeds(&req.seeds, xp::MAX_SEEDS)?,
                parameter: None,
            };
            spec.validate()?;
            Ok(Plan::Experiment {
                spec: Box::new(spec),
                changes,
            })
        }
        Kind::Sensitivity => {
            ensure!(
                req.robots.is_empty()
                    && req.edits.is_empty()
                    && req.labels.is_none()
                    && req.value.is_none(),
                "E_REQUEST a sensitivity sweep takes parameter, values and an optional metric; use `values` for the swept values"
            );
            let id = req
                .parameter
                .clone()
                .context("E_PARAMETER choose the parameter to sweep")?;
            let p = parameters::parameter(&id)?;
            p.available(&season.robots[req.slot])
                .map_err(|reason| anyhow::anyhow!("E_UNAVAILABLE {id}: {reason}"))?;
            let values = req
                .values
                .clone()
                .context("E_VALUES list the values to sweep; the first is the reference")?;
            ensure!(
                values.iter().all(|v| v.is_finite()),
                "E_VALUES every swept value must be a number"
            );
            let metric = req
                .metric
                .clone()
                .unwrap_or_else(|| "focus.direct_points".into());
            let label = p.label.to_lowercase();
            let spec = SweepSpec {
                version: xp::VERSION,
                name: req
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("{robot_id} {label} sweep")),
                question: req.question.clone().unwrap_or_else(|| {
                    format!("How does {metric} change as {label} on {robot_id} varies?")
                }),
                season: season.clone(),
                slot: req.slot,
                parameter: id,
                values,
                seeds: seeds(&req.seeds, xp::sweep::MAX_SWEEP_SEEDS)?,
                metric,
            };
            let effective = spec.plan()?.into_iter().map(|(e, _)| e).collect();
            Ok(Plan::Sweep {
                spec: Box::new(spec),
                effective,
            })
        }
        Kind::Range => {
            ensure!(
                req.parameter.is_none()
                    && req.value.is_none()
                    && req.values.is_none()
                    && req.metric.is_none()
                    && req.edits.is_empty(),
                "E_REQUEST a range takes one or two whole robots, not single settings"
            );
            ensure!(
                req.robots.len() <= 1 && req.robots.iter().all(|r| r.slot == req.slot),
                "E_REQUEST a range compares two designs of robot {robot_id} at most"
            );
            let variant = req
                .robots
                .first()
                .map(|r| -> Result<Season> {
                    let mut v = season.clone();
                    v.robots[req.slot] = serde_json::from_value(r.robot.clone())
                        .context("E_ROBOT the second robot is not valid")?;
                    v.validate()
                        .context("E_SEASON the second robot is not valid in this game")?;
                    ensure!(
                        !xp::diff(season, &v)?.is_empty(),
                        "E_IDENTICAL both designs are the same robot. Choose another, or leave the second one out"
                    );
                    Ok(v)
                })
                .transpose()?;
            let spec = RangeSpec {
                name: req
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("{robot_id} range")),
                question: req.question.clone().unwrap_or_default(),
                slot: req.slot,
                baseline: season.clone(),
                variant,
                labels: req.labels.clone().unwrap_or_default(),
                seeds: seeds(&req.seeds, xp::range::MAX_RANGE_SEEDS)?,
            };
            let trials = xp::range::check(&spec)?;
            Ok(Plan::Range {
                spec: Box::new(spec),
                trials,
            })
        }
    }
}

//! What a bench must satisfy before it can run. Every refusal is one sentence behind E_BENCH.
use super::{outline, stand, V2};
use crate::bench::*;
use crate::soft::V3;
use anyhow::{bail, ensure, Result};

const LIMITS: [(&str, usize); 4] = [("rollers", 32), ("belts", 8), ("walls", 64), ("pivots", 8)];
/// Most pieces one trial may feed.
pub const MOST_PIECES: u32 = 12;
/// How far the start may already overlap something and still count as touching, m. The first step
/// pushes the piece clear, so any more would throw it.
pub const TOUCHING: f64 = 1e-4;

fn within(what: &str, v: f32, low: f32, high: f32) -> Result<()> {
    ensure!(
        v.is_finite() && (low..=high).contains(&v),
        "E_BENCH {what} must be from {low} to {high}"
    );
    Ok(())
}
fn point(what: &str, p: P) -> Result<()> {
    p.iter().try_for_each(|v| within(what, *v, -10., 10.))
}
pub fn check(b: &Bench) -> Result<()> {
    ensure!(
        b.version == 1,
        "E_BENCH this bench was made by a different version"
    );
    ensure!(
        (1..=100).contains(&b.name.chars().count()),
        "E_BENCH give the bench a name of at most 100 characters"
    );
    for ((what, most), n) in LIMITS.into_iter().zip([
        b.rollers.len(),
        b.belts.len(),
        b.walls.len(),
        b.pivots.len(),
    ]) {
        ensure!(n <= most, "E_BENCH a bench holds at most {most} {what}");
    }
    within("the inside width, m,", b.width, 0.02, 2.)?;
    within("side plate friction", b.side_friction, 0., 3.)?;
    within("the time limit, s,", b.seconds, 0.1, 60.)?;
    piece(&b.piece)?;
    names(b)?;
    for r in &b.rollers {
        let id = &r.id;
        point(&format!("the centre of roller {id}, m,"), r.center)?;
        within(
            &format!("the radius of roller {id}, m,"),
            r.radius,
            0.003,
            0.5,
        )?;
        tread(id, &r.tread, r.radius)?;
        within(
            &format!("the inertia of roller {id}, kg m²,"),
            r.inertia,
            1e-7,
            10.,
        )?;
        if let Some([low, high]) = r.span {
            ensure!(
                low.is_finite()
                    && high.is_finite()
                    && low < high
                    && low >= -b.width / 2. - 1e-4
                    && high <= b.width / 2. + 1e-4,
                "E_BENCH the span of roller {id} must lie inside the width, lower end first"
            );
        }
        drive(id, &r.drive)?;
    }
    for r in &b.belts {
        let id = &r.id;
        point(&format!("the pulleys of belt {id}, m,"), r.from)?;
        point(&format!("the pulleys of belt {id}, m,"), r.to)?;
        within(
            &format!("the pulley radius of belt {id}, m,"),
            r.radius,
            0.003,
            0.5,
        )?;
        ensure!(
            (r.from[0] - r.to[0]).hypot(r.from[1] - r.to[1]) > 0.005,
            "E_BENCH the pulleys of belt {id} are in the same place"
        );
        tread(id, &r.tread, r.radius)?;
        within(
            &format!("the inertia of belt {id}, kg m²,"),
            r.inertia,
            1e-7,
            10.,
        )?;
        drive(id, &r.drive)?;
    }
    for w in &b.walls {
        let id = &w.id;
        ensure!(
            (2..=64).contains(&w.points.len()),
            "E_BENCH wall {id} needs 2 to 64 points"
        );
        for p in &w.points {
            point(&format!("the points of wall {id}, m,"), *p)?;
        }
        within(
            &format!("the thickness of wall {id}, m,"),
            w.thickness,
            0.0005,
            0.2,
        )?;
        within(&format!("the friction of wall {id}"), w.friction, 0., 3.)?;
    }
    for p in &b.pivots {
        let id = &p.id;
        point(&format!("pivot {id}, m,"), p.at)?;
        ensure!(
            p.limits.iter().all(|v| v.is_finite() && v.abs() <= 6.3)
                && p.limits[0] <= 0.
                && p.limits[1] >= 0.,
            "E_BENCH the travel of pivot {id} must include its starting angle, 0"
        );
        within(
            &format!("the inertia of pivot {id}, kg m²,"),
            p.inertia,
            1e-5,
            50.,
        )?;
        within(
            &format!("the weight torque of pivot {id}, N m,"),
            p.gravity,
            -500.,
            500.,
        )?;
        within(
            &format!("the spring of pivot {id}, N m per rad,"),
            p.spring,
            0.,
            5000.,
        )?;
        within(
            &format!("the preload of pivot {id}, N m,"),
            p.preload,
            -500.,
            500.,
        )?;
        within(
            &format!("the damping of pivot {id}, N m s per rad,"),
            p.damping,
            0.,
            500.,
        )?;
    }
    if let Some(f) = &b.floor {
        within("floor friction", f.friction, 0., 3.)?;
        within("the driving speed, m/s,", f.speed, -6., 6.)?;
    }
    feed(&b.feed)?;
    point("the goal line, m,", b.goal.from)?;
    point("the goal line, m,", b.goal.to)?;
    ensure!(
        (b.goal.from[0] - b.goal.to[0]).hypot(b.goal.from[1] - b.goal.to[1]) > 0.001,
        "E_BENCH the goal line has no length"
    );
    links(b)?;
    clear(b)
}
fn piece(p: &BenchPiece) -> Result<()> {
    within("the piece radius, m,", p.radius, 0.005, 0.6)?;
    within("the piece mass, kg,", p.mass, 0.005, 20.)?;
    within("the piece friction", p.friction, 0., 3.)?;
    within("the piece squash force, N,", p.soft.squash, 0.5, 20000.)?;
    within("the piece damping", p.soft.damping, 0., 1.)?;
    if let Some(m) = p.soft.max_squash {
        within("the piece's rated squash", m, 0.01, 0.9)?;
    }
    ensure!(
        p.tube.is_none() || p.shape.is_none(),
        "E_BENCH a piece is a tube or another shape, not both"
    );
    if let Some(t) = &p.tube {
        within("the piece length, m,", t.length, 0.01, 2.)?;
        ensure!(
            t.bore.is_finite() && t.bore > 0. && t.bore <= p.radius - 0.001,
            "E_BENCH the piece's bore radius must be smaller than its outer radius"
        );
    }
    let fine = |v: f32| v.is_finite() && (0.01..=2.).contains(&v);
    ensure!(
        match &p.shape {
            None => true,
            Some(PieceShape::Box { size } | PieceShape::Ellipsoid { size }) =>
                size.iter().all(|v| fine(*v)),
            Some(PieceShape::Frustum { height, top_radius }) =>
                fine(*height) && (0.0..=p.radius).contains(top_radius),
            Some(PieceShape::Hull { parts }) =>
                (1..=8).contains(&parts.len())
                    && parts.iter().all(|q| {
                        (4..=64).contains(&q.len())
                            && q.iter().flatten().all(|v| v.is_finite() && v.abs() <= 1.)
                    }),
        },
        "E_BENCH the piece shape has a size that is missing, too small or too large"
    );
    Ok(())
}
fn tread(id: &str, t: &Tread, radius: f32) -> Result<()> {
    within(&format!("the tread friction of {id}"), t.friction, 0., 3.)?;
    ensure!(
        t.depth.is_finite() && (0.0..=radius * 0.95).contains(&t.depth),
        "E_BENCH the tread of {id} must be thinner than its radius"
    );
    if t.depth > 0. {
        within(
            &format!("the tread stiffness of {id}, Pa per m,"),
            t.stiffness,
            1e4,
            1e12,
        )?;
    }
    Ok(())
}
fn drive(id: &str, m: &Option<Motor>) -> Result<()> {
    let Some(m) = m else { return Ok(()) };
    ensure!(
        super::motor::known(&m.motor),
        "E_BENCH {id} uses a motor that is not in the parts catalog: {}",
        m.motor
    );
    ensure!(
        (1..=8).contains(&m.count),
        "E_BENCH {id} needs 1 to 8 motors"
    );
    within(&format!("the gear ratio of {id}"), m.ratio, 0.05, 1000.)?;
    within(&format!("the voltage of {id}"), m.volts, -12., 12.)?;
    if let Some(l) = m.current_limit {
        within(&format!("the current limit of {id}, A,"), l, 1., 1000.)?;
    }
    if let Some(e) = m.efficiency {
        within(&format!("the efficiency of {id}"), e, 0.3, 1.)?;
    }
    Ok(())
}
fn names(b: &Bench) -> Result<()> {
    let mut seen = std::collections::BTreeSet::new();
    for id in (b.rollers.iter().map(|r| &r.id))
        .chain(b.belts.iter().map(|r| &r.id))
        .chain(b.walls.iter().map(|r| &r.id))
        .chain(b.pivots.iter().map(|r| &r.id))
    {
        ensure!(
            (1..=64).contains(&id.chars().count()),
            "E_BENCH every part needs a name of at most 64 characters"
        );
        ensure!(seen.insert(id), "E_BENCH two parts are named {id}");
    }
    Ok(())
}
fn feed(f: &Feed) -> Result<()> {
    point("the feed start, m,", f.at)?;
    f.velocity
        .iter()
        .try_for_each(|v| within("the feed speed, m/s,", *v, -30., 30.))?;
    ensure!(
        (1..=MOST_PIECES).contains(&f.count),
        "E_BENCH a trial feeds 1 to {MOST_PIECES} pieces"
    );
    within("the time between pieces, s,", f.interval, 0., 30.)?;
    within("the sideways feed spread, m,", f.across, 0., 1.)?;
    within("the feed spread along its path, m,", f.along, 0., 1.)?;
    within("the feed angle spread, rad,", f.tilt, 0., 3.2)
}
/// Follow and pivot names exist, and following ends at something that turns by itself.
fn links(b: &Bench) -> Result<()> {
    let turning: Vec<(&String, &Option<(String, f32)>)> = (b.rollers.iter())
        .map(|r| (&r.id, &r.follows))
        .chain(b.belts.iter().map(|r| (&r.id, &r.follows)))
        .collect();
    for (id, follows) in &turning {
        let mut at = *follows;
        for _ in 0..=turning.len() {
            let Some((next, ratio)) = at else { break };
            ensure!(
                ratio.is_finite() && (0.01..=100.).contains(&ratio.abs()),
                "E_BENCH the ratio {id} follows at must be from 0.01 to 100 either way"
            );
            let Some((_, then)) = turning.iter().find(|(other, _)| *other == next) else {
                bail!("E_BENCH {id} follows {next}, which is not a roller or belt here");
            };
            at = then;
        }
        ensure!(
            at.is_none(),
            "E_BENCH {id} follows a loop of rollers that never reaches a motor or a free shaft"
        );
    }
    for (id, on) in (b.rollers.iter().map(|r| (&r.id, &r.on)))
        .chain(b.belts.iter().map(|r| (&r.id, &r.on)))
        .chain(b.walls.iter().map(|r| (&r.id, &r.on)))
    {
        if let Some(on) = on {
            ensure!(
                b.pivots.iter().any(|p| p.id == *on),
                "E_BENCH {id} rides on {on}, which is not a pivot here"
            );
        }
    }
    Ok(())
}
/// Rollers clear each other, the piece fits the width, and it starts in open space.
fn clear(b: &Bench) -> Result<()> {
    for (i, r) in b.rollers.iter().enumerate() {
        for q in &b.rollers[..i] {
            let side = |r: &Roller| r.span.unwrap_or([-b.width / 2., b.width / 2.]);
            let ([a, c], [d, e]) = (side(r), side(q));
            let gap = (r.center[0] - q.center[0]).hypot(r.center[1] - q.center[1]);
            ensure!(
                a >= e || d >= c || gap >= r.radius + q.radius - 1e-4,
                "E_BENCH rollers {} and {} overlap",
                q.id,
                r.id
            );
        }
    }
    let (points, turn) = outline(b).map_err(own)?;
    let placed: Vec<V3> = points.iter().map(|p| turn * p).collect();
    let extent = |k: usize| {
        let along = placed.iter().map(|p| p[k]);
        along.clone().fold(f64::NEG_INFINITY, f64::max) - along.fold(f64::INFINITY, f64::min)
    };
    let thin = (0..3).map(extent).fold(f64::INFINITY, f64::min);
    ensure!(
        thin >= 0.0049,
        "E_BENCH the piece is {:.1} mm thick; the bench needs at least 5 mm",
        thin * 1000.
    );
    crate::soft::whole(
        b.piece.shape.as_ref(),
        b.piece.tube.as_ref(),
        b.piece.radius,
    )
    .map_err(own)?;
    let wide = placed.iter().map(|p| p.y.abs()).fold(0., f64::max);
    ensure!(
        wide <= f64::from(b.width) / 2. + 1e-4,
        "E_BENCH the piece is {:.0} mm across and does not fit the {:.0} mm inside width",
        wide * 2000.,
        b.width * 1000.
    );
    // Close enough together that nothing the size of a roller fits between two of them.
    let steps = ((2. * f64::from(b.feed.along) / (thin / 4.)).ceil() as usize).clamp(2, 400);
    for k in 0..=steps {
        let at = stand(b, 2. * k as f64 / steps as f64 - 1.);
        let world: Vec<V3> = placed.iter().map(|p| p + V3::new(at.x, 0., at.y)).collect();
        if let Some(what) = blocked(b, &world, TOUCHING) {
            bail!("E_BENCH the feed start overlaps {what}; move it or make the spread along its path smaller");
        }
    }
    Ok(())
}
/// A refusal from the piece's own mesh, as one of the bench's.
fn own(e: anyhow::Error) -> anyhow::Error {
    let text = e.to_string();
    anyhow::anyhow!("E_BENCH {}", text.trim_start_matches("E_SOFT "))
}
/// The first thing these surface points are inside of by more than `allow`, by name.
pub fn blocked(b: &Bench, world: &[V3], allow: f64) -> Option<String> {
    let v2 = |[x, z]: P| V2::new(x.into(), z.into());
    let capsule = |a: V2, c: V2, radius: f64, span: [f64; 2]| {
        world.iter().any(|p| {
            (span[0]..=span[1]).contains(&p.y)
                && nearest(V2::new(p.x, p.z), a, c).1 < radius - allow
        })
        // A small thing can sit inside the piece without holding any surface point.
        || inside(world, a) || inside(world, c)
    };
    let all = [-f64::INFINITY, f64::INFINITY];
    for r in &b.rollers {
        let span = r.span.map_or(all, |s| s.map(f64::from));
        if capsule(v2(r.center), v2(r.center), r.radius.into(), span) {
            return Some(format!("roller {}", r.id));
        }
    }
    for r in &b.belts {
        if capsule(v2(r.from), v2(r.to), r.radius.into(), all) {
            return Some(format!("belt {}", r.id));
        }
    }
    for w in &b.walls {
        let n = w.points.len();
        for k in 0..if w.closed { n } else { n - 1 } {
            let (a, c) = (v2(w.points[k]), v2(w.points[(k + 1) % n]));
            if capsule(a, c, f64::from(w.thickness) / 2., all) {
                return Some(format!("wall {}", w.id));
            }
        }
    }
    (b.floor.is_some() && world.iter().any(|p| p.z < -allow)).then(|| "the floor".into())
}
/// Inside the side-view outline of these points, taken as the hull of a convex piece: no
/// direction exists with every point on one side.
fn inside(world: &[V3], at: V2) -> bool {
    (0..48).all(|k| {
        let (sin, cos) = (f64::from(k) * std::f64::consts::TAU / 48.).sin_cos();
        world
            .iter()
            .any(|p| (p.x - at.x) * cos + (p.z - at.y) * sin > 0.)
    })
}
/// Closest point of a segment and the distance to it.
pub fn nearest(p: V2, a: V2, b: V2) -> (V2, f64) {
    let along = b - a;
    let t = ((p - a).dot(&along) / along.norm_squared().max(1e-18)).clamp(0., 1.);
    let foot = a + along * t;
    (foot, (p - foot).norm())
}

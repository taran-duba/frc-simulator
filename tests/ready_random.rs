//! Random small robots with joints of every kind, and a short oracle that says from how each
//! robot was built which joints the bench drove. The cut list must sort every joint the same way.
#[path = "support/cad.rs"]
mod support;
use frc_sim::bench::{
    cut::{self, Cad, Context, Origin, Proof},
    from_cad, materials, report, sweep,
};
use frc_sim::cad::{links, JointRole, MateKind, Relation, RelationKind};
use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;
use support::{robot, Y};

/// A small generator, so the cases are the same on every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn chance(&mut self, of: u64) -> bool {
        self.next().is_multiple_of(of)
    }
    fn pick(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}
/// The cases are the same on every run. RANDOM_SEED gives other ones.
fn seed(usual: u64) -> u64 {
    std::env::var("RANDOM_SEED")
        .map_or(usual, |s| s.parse().expect("RANDOM_SEED is a whole number"))
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    Tested,
    Along,
    Idler,
    Drive,
    Beyond,
    Open,
}

const CASES: u64 = 48;

#[test]
fn every_joint_of_random_robots_is_sorted_as_the_oracle_says() {
    let mut rng = Rng(seed(20261229));
    let piece = (materials::pieces().iter())
        .find(|p| p.id == "2026-fuel")
        .unwrap()
        .piece
        .clone();
    let (mut joints, mut ready, mut wrong) = (0, 0, vec![]);
    for case in 0..CASES {
        let tmp = tempfile::tempdir().unwrap();
        let mut c = robot(&format!("Random {case}"));
        // What the robot gets, decided before anything is built.
        let winch = rng.chance(3).then(|| rng.pick(3));
        let lift = rng.chance(5);
        let arm = rng.chance(5);
        let swerve = rng.chance(3);
        let far = rng.chance(4).then(|| rng.chance(2));
        let intake = rng.pick(7);
        let shaft = c.mates.iter().position(|m| m.name == "Shaft").unwrap();
        if winch.is_some() {
            let at = [-0.3, 0., 0.3];
            let w = c.drum("Bot/Climber/Winch pulley", at, 0.02, 0.05, 0.3);
            let m = c.mate("Winch", MateKind::Revolute, w, 0, at, Y);
            c.relations.push(Relation {
                name: "Winch belt".into(),
                kind: RelationKind::Belt,
                a: m,
                b: shaft,
                ratio: 60.,
            });
        }
        if lift {
            let carriage = c.brick("Bot/Lift/Carriage", [-0.2, 0., 0.5], [0.1, 0.3, 0.1], 1.);
            c.mate(
                "Lift",
                MateKind::Slider,
                carriage,
                0,
                [-0.2, 0., 0.5],
                [0., 0., 1.],
            );
        }
        if arm {
            // Hinged on the upper roller's shaft line.
            let plate = c.brick(
                "Bot/Arm/Arm plate",
                [0.48, 0.2, 0.45],
                [0.05, 0.01, 0.3],
                0.5,
            );
            c.mate(
                "Shoulder",
                MateKind::Revolute,
                plate,
                0,
                [0.48, 0., 0.335],
                Y,
            );
        }
        if swerve {
            let fork = c.brick("Bot/Module/Fork", [0.2, 0.2, 0.12], [0.06, 0.06, 0.04], 0.3);
            c.mate(
                "Azimuth",
                MateKind::Revolute,
                fork,
                0,
                [0.2, 0.2, 0.12],
                [0., 0., 1.],
            );
            let wheel = c.drum("Bot/Module/Module wheel", [0.2, 0.2, 0.05], 0.05, 0.03, 0.2);
            let wm = c.mate(
                "Module wheel",
                MateKind::Revolute,
                wheel,
                fork,
                [0.2, 0.2, 0.05],
                Y,
            );
            let pulley = c.drum("Bot/Module/Drive pulley", [0.2, 0.2, 0.2], 0.01, 0.01, 0.05);
            let sm = c.mate(
                "Drive shaft",
                MateKind::Revolute,
                pulley,
                0,
                [0.2, 0.2, 0.2],
                Y,
            );
            c.relations.push(Relation {
                name: "Drive belt".into(),
                kind: RelationKind::Belt,
                a: wm,
                b: sm,
                ratio: 6.,
            });
        }
        if far.is_some() {
            let at = [-0.2, 0., 0.75];
            let w = c.drum("Bot/Extra/Kicker roller", at, 0.03, 0.3, 0.3);
            c.mate("Kicker roller", MateKind::Revolute, w, 0, at, Y);
        }
        let (dir, a) = c.write(tmp.path());
        let mut s = links::suggest(&a);
        let mut set = |name: &str, f: &dyn Fn(&mut frc_sim::cad::Joint)| {
            f(s.joints.iter_mut().find(|j| j.name == name).unwrap())
        };
        // The oracle, joint by joint, from how the robot was built and nothing else.
        let mut want: Vec<(&str, Class)> = vec![];
        match winch {
            Some(0) => {
                set("Winch", &|j| j.role = JointRole::Climber);
                want.push(("Winch", Class::Beyond));
            }
            Some(1) => {
                // A bare pulley with no role, stating the intake motor and what the belt gives. It
                // goes along with the front roller only while that roller runs from that motor.
                set("Winch", &|j| j.role = JointRole::Other);
                want.push((
                    "Winch",
                    if intake == 5 {
                        Class::Open
                    } else {
                        Class::Along
                    },
                ));
            }
            Some(_) => {
                set("Winch", &|j| {
                    (j.role, j.ratio) = (JointRole::Other, Some(77.))
                });
                want.push(("Winch", Class::Open));
            }
            None => {}
        }
        if lift {
            want.push(("Lift", Class::Beyond));
        }
        if arm {
            set("Shoulder", &|j| {
                (j.role, j.limits) = (JointRole::Arm, Some([-0.5, 0.5]))
            });
            want.push(("Shoulder", Class::Beyond));
        }
        if swerve {
            set("Module wheel", &|j| j.role = JointRole::DriveWheel);
            set("Azimuth", &|j| j.role = JointRole::Other);
            set("Drive shaft", &|j| j.role = JointRole::Other);
            for name in ["Module wheel", "Azimuth", "Drive shaft"] {
                want.push((name, Class::Drive));
            }
        }
        if far.is_some() {
            // A motored wheel at the top of the tower: no piece gets there, chosen or not.
            set("Kicker roller", &|j| {
                (j.motor, j.motors, j.ratio, j.role) =
                    (Some("neo".into()), Some(1), Some(3.), JointRole::Feeder)
            });
            want.push(("Kicker roller", Class::Open));
        }
        // The intake itself: front roller on the motor, upper roller belted to the same shaft.
        let (front, upper, motor_shaft) = match intake {
            1 => {
                set("Upper roller", &|j| j.motors = Some(4));
                (Class::Tested, Class::Open, Class::Along)
            }
            2 => {
                set("Upper roller", &|j| j.ratio = None);
                (Class::Tested, Class::Open, Class::Along)
            }
            3 => {
                set("Upper roller", &|j| {
                    (j.motor, j.motors, j.ratio) = (None, None, None)
                });
                // Belted to the motor in the CAD, so it does not turn freely.
                (Class::Tested, Class::Open, Class::Along)
            }
            4 => {
                set("Shaft", &|j| j.ratio = Some(9.));
                (Class::Tested, Class::Tested, Class::Open)
            }
            5 => {
                set("Front roller", &|j| j.motor = Some("kraken-x60".into()));
                // The upper roller runs from the front one's motor, which is not what it states.
                (Class::Tested, Class::Open, Class::Open)
            }
            _ => (Class::Tested, Class::Tested, Class::Along),
        };
        want.push(("Front roller", front));
        want.push(("Upper roller", upper));
        want.push(("Shaft", motor_shaft));
        links::check(&a, &s).unwrap();

        // The intake, with the far wheel when it was chosen.
        let parts: Vec<u32> = (a.parts.iter())
            .filter(|p| {
                p.path.join("/").contains("/Intake/")
                    || (far == Some(true) && p.name == "Kicker roller")
            })
            .map(|p| p.id)
            .collect();
        let made = from_cad::made(&dir, &a, &s, &parts, &piece).unwrap();
        let cad = Cad {
            dir: &dir,
            a: &a,
            s: &s,
        };
        let seeds: Vec<u32> = (1..=10).collect();
        let mut r = report::run(&made.bench, &seeds, &AtomicBool::new(false), &|_| {}).unwrap();
        r.runs.clear();
        let origin = Origin::new(&a, &s, parts, made.bench.clone(), made.notes);
        let proof = Proof {
            stamp: Some(cut::stamp(&made.bench, Some(&origin), Some(cad), r.trials)),
            bench: made.bench,
            origin: Some(origin),
            report: Some(r.clone()),
            sweeps: vec![],
        };
        let l = cut::checklist(cad, std::slice::from_ref(&proof), &Context::default());
        // A test that did not pass proves nothing about any joint.
        let passed = r.success >= sweep::FEEDS;
        if !passed {
            for w in &mut want {
                if matches!(w.1, Class::Tested | Class::Along) {
                    w.1 = Class::Open;
                }
            }
        }
        let plain = |v: &[String]| -> BTreeSet<String> {
            v.iter()
                .map(|x| x.split(" (").next().unwrap().to_string())
                .collect()
        };
        let (open, beyond) = (plain(&l.untested), plain(&l.beyond));
        let (idlers, drive) = (plain(&l.idlers), plain(&l.drive));
        let along: BTreeSet<String> = (l.along.iter())
            .map(|x| x.split(" with ").next().unwrap().to_string())
            .collect();
        for (name, class) in &want {
            let n = name.to_string();
            let got = if drive.contains(&n) {
                Class::Drive
            } else if along.contains(&n) {
                Class::Along
            } else if idlers.contains(&n) {
                Class::Idler
            } else if beyond.contains(&n) {
                Class::Beyond
            } else if open.contains(&n) {
                Class::Open
            } else {
                Class::Tested
            };
            joints += 1;
            if got != *class {
                wrong.push(format!(
                    "case {case} (winch {winch:?}, lift {lift}, arm {arm}, swerve {swerve}, far {far:?}, intake {intake}, passed {passed}): {name} is {got:?}, the oracle says {class:?}"
                ));
            }
        }
        // Ready exactly when a test passed and nothing is left untested.
        let should = passed
            && !want
                .iter()
                .any(|w| matches!(w.1, Class::Open | Class::Beyond));
        if l.ready != should {
            wrong.push(format!(
                "case {case}: ready is {}, the oracle says {should}\n{}",
                l.ready,
                cut::text(&l)
            ));
        }
        ready += usize::from(l.ready);
    }
    println!(
        "{CASES} robots, {joints} joints sorted, {ready} robots ready, {} wrong",
        wrong.len()
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(
        ready > 0 && ready < CASES as usize,
        "both outcomes are covered"
    );
}

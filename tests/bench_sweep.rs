//! Sweeps of one bench setting, separate wheels on a shaft, and a motor that rides on its arm.
use frc_sim::bench::{
    materials, report, solve,
    sweep::{self, Knob, Sweep, Verdict},
    wheels, Bench,
};
use std::sync::atomic::AtomicBool;

fn example(name: &str) -> Bench {
    let all = materials::examples();
    all.into_iter().find(|b| b.name.contains(name)).unwrap()
}
fn swept(b: &Bench, part: &str, knob: Knob, values: Vec<f32>, seeds: u32) -> sweep::Swept {
    let s = Sweep {
        part: part.into(),
        knob,
        values,
    };
    let seeds: Vec<u32> = (1..=seeds).collect();
    let out = sweep::run(b, &s, &seeds, &AtomicBool::new(false), &|_| {}).unwrap();
    for p in &out.points {
        let r = p.report.as_ref();
        println!(
            "{:>8.4} {:?} fed {:?} squash {:?} gap {:?}",
            p.value,
            p.verdict,
            r.map(|r| (r.fed, r.pieces)),
            r.map(|r| r.squash),
            p.gap
        );
    }
    for line in &out.says {
        println!("  {line}");
    }
    out
}

#[test]
fn a_voltage_sweep_finds_where_the_low_roof_indexer_stops_stalling() {
    // The example stalls at 2.5 V. More voltage is more torque at a standstill.
    let b = example("too low");
    // The belt runs at -2.5 V. A sweep gives how hard it is driven, not which way.
    let out = swept(&b, "belt", Knob::Volts, vec![2.5, 4., 6., 9., 12.], 6);
    assert_eq!(out.current, Some(2.5));
    assert_eq!(out.points[0].verdict, Verdict::Stalls);
    assert_eq!(out.points[4].verdict, Verdict::Feeds);
    let w = out.works.as_ref().expect("a range that feeds");
    assert_eq!(w.to, 12.);
    assert!(w.from > 2.5 && w.below.is_some() && w.above.is_none());
    let at9 = sweep::set(&b, &out.sweep, 9.).unwrap();
    assert_eq!(at9.belts[0].drive.as_ref().unwrap().volts, -9.);
    assert!(out.margin.is_none(), "the sketch is outside the range");
    let text = out.says.join(" ");
    assert!(text.contains("the motor stalls"), "{text}");
    assert!(text.contains("outside the range that feeds"), "{text}");
    assert!(text.contains("Above that nothing was tried"), "{text}");
    assert!(!out.noise);
}

#[test]
fn a_roof_height_sweep_finds_the_compression_that_feeds() {
    let b = example("Belt indexer tunnel");
    let values = vec![-0.075, -0.06, -0.045, -0.03, -0.015, 0., 0.02];
    let out = swept(&b, "roof", Knob::Up, values, 6);
    let w = out.works.as_ref().expect("a range that feeds");
    // As drawn it feeds, and so does a roof a little higher; pressed far down it does not.
    assert!((w.from..=w.to).contains(&0.));
    assert!(w.below.is_some(), "the low end was found");
    assert_ne!(out.points[0].verdict, Verdict::Feeds);
    assert!(out.margin.is_some());
    // The lower the roof, the more the piece is squashed.
    let squash: Vec<f32> = (out.points.iter())
        .filter(|p| p.verdict == Verdict::Feeds)
        .map(|p| p.report.as_ref().unwrap().squash)
        .collect();
    assert!(
        squash.first().unwrap() > squash.last().unwrap(),
        "{squash:?}"
    );
    assert!(
        out.says.iter().any(|l| l.contains("squashed")),
        "{:?}",
        out.says
    );
    // The same seeds for every value: the point at 0 is the plain report of the bench.
    let seeds: Vec<u32> = (1..=6).collect();
    let plain = report::run(&b, &seeds, &AtomicBool::new(false), &|_| {}).unwrap();
    let at0 = out
        .points
        .iter()
        .find(|p| p.value == 0.)
        .unwrap()
        .report
        .as_ref()
        .unwrap();
    assert_eq!(
        (at0.fed, at0.stalled, at0.jammed),
        (plain.fed, plain.stalled, plain.jammed)
    );
    assert_eq!(
        at0.feed.as_ref().map(|f| f.median),
        plain.feed.as_ref().map(|f| f.median)
    );
}

#[test]
fn a_value_the_sketch_cannot_be_built_at_is_a_point_not_an_error() {
    let b = example("Two-roller intake");
    // At a radius of 0.2 m the front roller would reach into the top one.
    let out = swept(&b, "front", Knob::Radius, vec![0.03, 0.035, 0.2], 2);
    assert_eq!(out.points[2].verdict, Verdict::Invalid);
    assert!(out.points[2].problem.as_ref().unwrap().contains("overlap"));
    assert!(out.points[2].report.is_none());
    assert!(out.points[0].report.is_some());
    assert!(out.points[0].gap.is_some());
    assert_eq!(out.current, Some(0.03));
    // Few tries are called few.
    assert!(
        out.says.iter().any(|l| l.contains("Only 2 tries")),
        "{:?}",
        out.says
    );
}

#[test]
fn refusals_say_what_to_sweep_instead() {
    let b = example("Two-roller intake");
    let go = |part: &str, knob, values: Vec<f32>| {
        let s = Sweep {
            part: part.into(),
            knob,
            values,
        };
        format!(
            "{:#}",
            sweep::run(&b, &s, &[1], &AtomicBool::new(false), &|_| {}).unwrap_err()
        )
    };
    assert!(go("top", Knob::Volts, vec![1., 2.]).contains("it follows front. Sweep front instead"));
    assert!(go("bumper", Knob::Ratio, vec![1., 2.]).contains("no roller or belt called bumper"));
    assert!(go("front", Knob::Up, vec![0.]).contains("2 to 15 values"));
    assert!(go("front", Knob::Up, vec![0.01, 0.]).contains("must rise"));
    assert!(go("front", Knob::Volts, vec![-9., 3.]).contains("0 to 12"));
    assert!(go("nothing", Knob::Along, vec![0., 0.01]).contains("no part called nothing"));
}

#[test]
fn wheels_with_a_gap_let_a_piece_through_that_a_full_roller_grips() {
    // A flywheel 0.3 m wide against two 40 mm wheels at its ends: the ball in the middle of the
    // second one meets no wheel at all.
    let whole = example("Hooded flywheel");
    let split = wheels(&whole, "flywheel", &[[-0.15, -0.11], [0.11, 0.15]]).unwrap();
    solve::check(&split).unwrap();
    assert_eq!(split.rollers.len(), 2);
    assert_eq!(split.rollers[1].follows, Some(("flywheel".into(), 1.)));
    let total: f32 = split.rollers.iter().map(|r| r.inertia).sum();
    assert!((total - whole.rollers[0].inertia).abs() < 1e-6);
    let seeds: Vec<u32> = (1..=6).collect();
    let run = |b: &Bench| report::run(b, &seeds, &AtomicBool::new(false), &|_| {}).unwrap();
    let (a, b) = (run(&whole), run(&split));
    println!(
        "whole: fed {}/{} speed {:?}; wheels: fed {}/{} speed {:?}",
        a.fed,
        a.pieces,
        a.speed.as_ref().map(|s| s.median),
        b.fed,
        b.pieces,
        b.speed.as_ref().map(|s| s.median)
    );
    assert_eq!(a.fed, a.pieces);
    assert!(
        b.fed < a.fed,
        "a ball that falls between the wheels is not shot"
    );
    // Refusals.
    assert!(wheels(&whole, "flywheel", &[[-0.1, 0.05], [0., 0.1]]).is_err());
    assert!(wheels(&whole, "nothing", &[[-0.1, 0.], [0.05, 0.1]]).is_err());
}

#[test]
fn a_motor_on_the_arm_turns_the_arm_the_other_way() {
    let off = example("Sprung arm");
    let mut on = off.clone();
    on.rollers[0].drive.as_mut().unwrap().on_arm = Some(true);
    solve::check(&on).unwrap();
    // The roller turns clockwise and a piece holds it back, so the motor pushes it clockwise
    // and its mount, the arm, counter-clockwise: up.
    let lift = |b: &Bench, seed: u32| {
        let mut run = solve::Run::new(b, seed).unwrap();
        let (mut most, mut sum, mut n) = (0f32, 0f64, 0);
        while !run.done() {
            run.step();
            let a = run.frame().pivots[0];
            most = most.max(a);
            sum += f64::from(a);
            n += 1;
            // Never more energy than the motor and the floor put in.
            assert!(
                run.moving() <= run.given() + 0.05,
                "{} > {}",
                run.moving(),
                run.given()
            );
        }
        (most, sum / f64::from(n))
    };
    let (mut higher, mut all) = (0, 0);
    for seed in 1..=6 {
        let (a, b) = (lift(&off, seed), lift(&on, seed));
        println!("seed {seed}: arm mean {:.4} rad on the frame, {:.4} rad on the arm; most {:.3} and {:.3}", a.1, b.1, a.0, b.0);
        higher += usize::from(b.1 > a.1);
        all += 1;
    }
    assert_eq!(
        higher, all,
        "the arm rides higher with the motor on it, every time"
    );
    let seeds: Vec<u32> = (1..=10).collect();
    let run = |b: &Bench| report::run(b, &seeds, &AtomicBool::new(false), &|_| {}).unwrap();
    let (a, b) = (run(&off), run(&on));
    println!(
        "fed {}/{} with the motor on the frame, {}/{} on the arm; squash {:.3} and {:.3}",
        a.fed, a.pieces, b.fed, b.pieces, a.squash, b.squash
    );
    // Absent and false are the same bench.
    let mut no = off.clone();
    no.rollers[0].drive.as_mut().unwrap().on_arm = Some(false);
    let c = run(&no);
    assert_eq!(
        serde_json::to_value(&c.runs).unwrap(),
        serde_json::to_value(&a.runs).unwrap()
    );
}

/// S11: a value that is the sketch's own to within rounding is the sketch's own.
#[test]
fn a_value_tried_that_is_the_sketch_to_within_rounding_is_the_sketch() {
    let mut b = example("Two-roller intake");
    let radius = b.rollers[1].radius;
    // A radius as CAD gives it: not a round number.
    b.rollers[1].radius = radius + 2.2e-8;
    let values = sweep::spaced(radius - 0.002, radius + 0.002, 3);
    assert_ne!(values[1], b.rollers[1].radius);
    let out = swept(&b, "top", Knob::Radius, values, 2);
    assert_eq!(out.current, Some(b.rollers[1].radius));
    assert_eq!(out.points[1].value, b.rollers[1].radius);
    let text = out.says.join(" ");
    assert!(
        !text.contains("outside the range that feeds") || out.points[1].verdict != Verdict::Feeds,
        "{text}"
    );
    assert!(!text.contains("outside the values tried"), "{text}");
}

/// S11: the range that works is the one the sketch is in, and the other is named.
#[test]
fn the_range_that_holds_the_sketch_wins_over_a_longer_one() {
    use Verdict::*;
    let point = |value: f32, verdict| sweep::Point {
        value,
        verdict,
        report: None,
        problem: None,
        shares: vec![],
        gap: None,
    };
    let s = Sweep {
        part: "belt".into(),
        knob: Knob::Volts,
        values: vec![],
    };
    let points = vec![
        point(2., Feeds),
        point(3., Feeds),
        point(4., Stalls),
        point(5., Feeds),
        point(6., Feeds),
        point(7., Feeds),
    ];
    let out = sweep::judge(s.clone(), 3., 10, points.clone());
    let w = out.works.as_ref().unwrap();
    assert_eq!((w.from, w.to), (2., 3.));
    let text = out.says.join(" ");
    assert!(!text.contains("outside the range that feeds"), "{text}");
    assert!(text.contains("It also feeds at 5 V to 7 V"), "{text}");
    // With the sketch in neither, the longer run is the range.
    let out = sweep::judge(s, 4., 10, points);
    let w = out.works.as_ref().unwrap();
    assert_eq!((w.from, w.to), (5., 7.));
    assert!(out.says.join(" ").contains("It also feeds at 2 V to 3 V"));
}

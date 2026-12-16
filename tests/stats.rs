//! Statistics checked against independently calculated values.
//!
//! tests/fixtures/stats.json is written by tools/stats_fixture.py from Python's `statistics`
//! module and scipy's Student t quantile. Its data sets are synthetic arithmetic test vectors,
//! not simulation or field results.
use frc_sim::stats::*;
use serde_json::Value;

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/stats.json")).unwrap()
}
fn close(got: f64, want: f64) -> bool {
    (got - want).abs() <= 1e-10 * want.abs().max(1e-2)
}
fn numbers(v: &Value) -> Vec<f64> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
}
fn check_describe(name: &str, got: &Describe, want: &Value) {
    assert_eq!(got.n as u64, want["n"].as_u64().unwrap(), "{name} n");
    for (key, value) in [
        ("mean", got.mean),
        ("median", got.median),
        ("min", got.min),
        ("max", got.max),
        ("p10", got.p10),
        ("p25", got.p25),
        ("p75", got.p75),
        ("p90", got.p90),
    ] {
        let expected = want[key].as_f64().unwrap();
        assert!(
            close(value, expected),
            "{name} {key}: {value} vs {expected}"
        );
    }
    match (got.sd, want["sd"].as_f64()) {
        (Some(a), Some(b)) => assert!(close(a, b), "{name} sd: {a} vs {b}"),
        (None, None) => {}
        other => panic!("{name} sd presence {other:?}"),
    }
}

#[test]
fn fixture_is_independent_and_synthetic() {
    let f = fixture();
    assert!(f["note"].as_str().unwrap().contains("SYNTHETIC"));
    // The committed file must come from a source that is not this crate.
    let source = f["t_source"].as_str().unwrap();
    assert!(
        source.starts_with("scipy") || source.starts_with("mpmath") || source.starts_with("pure"),
        "{source}"
    );
    assert_eq!(
        f["min_direction_n"].as_u64().unwrap() as usize,
        MIN_DIRECTION_N
    );
    assert!(f["cases"].as_array().unwrap().len() >= 20);
}

#[test]
fn descriptive_and_paired_statistics_agree_with_the_independent_fixture() {
    for case in fixture()["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let (a, b) = (numbers(&case["baseline"]), numbers(&case["variant"]));
        let better = case["higher_is_better"].as_bool().unwrap();
        check_describe(name, &describe(&a).unwrap(), &case["describe_baseline"]);
        check_describe(name, &describe(&b).unwrap(), &case["describe_variant"]);
        let got = paired(&a, &b, better).unwrap();
        let want = &case["paired"];
        assert_eq!(got.n as u64, want["n"].as_u64().unwrap(), "{name}");
        for (key, value) in [
            ("mean", got.mean),
            ("median", got.median),
            ("min", got.min),
            ("max", got.max),
        ] {
            let expected = want[key].as_f64().unwrap();
            assert!(
                close(value, expected),
                "{name} paired {key}: {value} vs {expected}"
            );
        }
        for (key, value) in [("sd", got.sd), ("t_critical", got.t_critical)] {
            match (value, want[key].as_f64()) {
                (Some(x), Some(y)) => assert!(close(x, y), "{name} paired {key}: {x} vs {y}"),
                (None, None) => {}
                other => panic!("{name} paired {key} presence {other:?}"),
            }
        }
        match (got.ci95, want["ci95"].as_array()) {
            (Some([low, high]), Some(w)) => {
                let (l, h) = (w[0].as_f64().unwrap(), w[1].as_f64().unwrap());
                assert!(
                    close(low, l) && close(high, h),
                    "{name} ci [{low}, {high}] vs [{l}, {h}]"
                );
            }
            (None, None) => {}
            other => panic!("{name} ci presence {other:?}"),
        }
        for (key, value) in [
            ("better", got.better),
            ("equal", got.equal),
            ("worse", got.worse),
        ] {
            assert_eq!(value as u64, want[key].as_u64().unwrap(), "{name} {key}");
        }
        assert_eq!(
            serde_json::to_value(got.verdict).unwrap(),
            want["verdict"],
            "{name} verdict"
        );
    }
}

#[test]
fn t_critical_values_agree_with_the_fixture_for_every_df() {
    let f = fixture();
    let table = f["t_critical"].as_array().unwrap();
    assert_eq!(table.len(), 99);
    for row in table {
        let df = row["df"].as_u64().unwrap() as usize;
        let (got, want) = (t_critical_95(df).unwrap(), row["t"].as_f64().unwrap());
        assert!(
            (got - want).abs() <= 1e-12 * want,
            "df {df}: {got} vs {want}"
        );
    }
    assert!(t_critical_95(0).is_none() && t_critical_95(100).is_none());
    // Not the normal approximation: small samples need far wider intervals than 1.96.
    assert!((t_critical_95(1).unwrap() - 12.706_204_736).abs() < 1e-8);
    assert!((t_critical_95(4).unwrap() - 2.776_445_105).abs() < 1e-8);
    assert!(t_critical_95(99).unwrap() > 1.984);
    assert!((1..99).all(|df| t_critical_95(df) > t_critical_95(df + 1)));
}

/// A second check that shares nothing with the fixture or the table: the Student t density
/// integrated numerically in this test. With `x = sqrt(df) * tan(a)` the central probability is
/// the ratio of the integrals of `cos(a)^(df - 1)` over `[0, atan(t / sqrt(df))]` and
/// `[0, pi / 2]`. For the two-sided 95% critical value that ratio is 0.95.
#[test]
fn t_critical_values_enclose_95_percent_of_the_density() {
    fn simpson(f: impl Fn(f64) -> f64, to: f64) -> f64 {
        let steps = 4000;
        let h = to / steps as f64;
        let inner: f64 = (1..steps)
            .map(|k| f(k as f64 * h) * if k % 2 == 1 { 4. } else { 2. })
            .sum();
        (f(0.) + f(to) + inner) * h / 3.
    }
    for df in 1..=99usize {
        let t = t_critical_95(df).unwrap();
        let density = |a: f64| a.cos().powi(df as i32 - 1);
        let central = simpson(density, (t / (df as f64).sqrt()).atan())
            / simpson(density, std::f64::consts::FRAC_PI_2);
        assert!((central - 0.95).abs() < 1e-9, "df {df}: {central}");
    }
}

#[test]
fn quantiles_interpolate_linearly_between_closest_ranks() {
    let d = describe(&[4., 1., 3., 2.]).unwrap();
    assert_eq!((d.p25, d.median, d.p75), (1.75, 2.5, 3.25));
    assert!(close(d.p10, 1.3) && close(d.p90, 3.7));
    assert_eq!(quantile(&[5.], 0.9), Some(5.));
    assert_eq!(quantile(&[], 0.5), None);
    assert_eq!(quantile(&[1., 2.], -3.), Some(1.));
    assert_eq!(quantile(&[1., 2.], 7.), Some(2.));
    let one = describe(&[7.5]).unwrap();
    assert_eq!(
        (one.n, one.mean, one.min, one.max, one.sd),
        (1, 7.5, 7.5, 7.5, None)
    );
    assert_eq!((one.p10, one.p25, one.p75, one.p90), (7.5, 7.5, 7.5, 7.5));
}

#[test]
fn verdict_follows_the_documented_rule() {
    // One pair: no interval, never a verdict.
    let one = paired(&[1.], &[9.], true).unwrap();
    assert_eq!(
        (one.n, one.sd, one.ci95, one.t_critical),
        (1, None, None, None)
    );
    assert_eq!(one.verdict, Verdict::Inconclusive);
    assert_eq!(
        paired(&[4.], &[4.], true).unwrap().verdict,
        Verdict::Inconclusive
    );
    // Every difference exactly zero.
    let same = paired(&[3., 8.], &[3., 8.], true).unwrap();
    assert_eq!(
        (same.verdict, same.sd, same.ci95),
        (Verdict::NoDifference, Some(0.), Some([0., 0.]))
    );
    assert_eq!((same.better, same.equal, same.worse), (0, 2, 0));
    // A clear difference needs at least five pairs.
    let a = [10., 12., 11., 13., 9.];
    let b = [15., 18., 16., 17., 15.];
    assert_eq!(
        paired(&a[..4], &b[..4], true).unwrap().verdict,
        Verdict::Inconclusive
    );
    assert_eq!(
        paired(&a, &b, true).unwrap().verdict,
        Verdict::FavorsVariant
    );
    assert_eq!(
        paired(&b, &a, true).unwrap().verdict,
        Verdict::FavorsBaseline
    );
    // The same numbers where lower is better point the other way.
    let lower = paired(&a, &b, false).unwrap();
    assert_eq!(lower.verdict, Verdict::FavorsBaseline);
    assert_eq!((lower.better, lower.worse), (0, 5));
    // An interval that contains zero is inconclusive however many pairs there are.
    let noisy = paired(&[0.; 6], &[5., -4., 3., -5., 4., -2.], true).unwrap();
    assert_eq!(noisy.verdict, Verdict::Inconclusive);
    assert!(noisy.ci95.unwrap()[0] < 0. && noisy.ci95.unwrap()[1] > 0.);
    // Zero variance with a non-zero shift: a zero-width interval, no NaN.
    let shift = paired(&[1., 2., 3., 4., 5.], &[3., 4., 5., 6., 7.], true).unwrap();
    assert_eq!((shift.sd, shift.ci95), (Some(0.), Some([2., 2.])));
    assert_eq!(shift.verdict, Verdict::FavorsVariant);
}

#[test]
fn bad_input_gives_none_and_json_never_holds_nan_or_infinity() {
    assert!(describe(&[]).is_none());
    assert!(describe(&[1., f64::NAN]).is_none());
    assert!(describe(&[1., f64::INFINITY]).is_none());
    assert!(
        describe(&[f64::MAX, f64::MAX / 2.]).is_none(),
        "overflowing sum"
    );
    // A constant sample is exact even at the largest magnitude.
    let huge = describe(&[f64::MAX, f64::MAX]).unwrap();
    assert_eq!((huge.mean, huge.sd), (f64::MAX, Some(0.)));
    assert!(
        paired(&[-f64::MAX, 0.], &[f64::MAX, 0.], true).is_none(),
        "overflowing difference"
    );
    assert!(paired(&[], &[], true).is_none());
    assert!(paired(&[1., 2.], &[1.], true).is_none());
    assert!(paired(&[1.], &[f64::NAN], true).is_none());
    assert!(
        paired(&[0.; 101], &[1.; 101], true).is_none(),
        "beyond the t table"
    );
    assert!(paired(&[0.; 100], &[1.; 100], true).is_some());
    for case in fixture()["cases"].as_array().unwrap() {
        let (a, b) = (numbers(&case["baseline"]), numbers(&case["variant"]));
        let text =
            serde_json::to_string(&(describe(&a), describe(&b), paired(&a, &b, true))).unwrap();
        assert!(!text.contains("NaN") && !text.contains("inf"), "{text}");
        // serde_json writes a non-finite float as null; the only nulls allowed are the
        // documented absences for a single sample.
        let nulls = text.matches("null").count();
        assert_eq!(nulls, if a.len() == 1 { 5 } else { 0 }, "{text}");
    }
}

#[test]
fn limitations_are_plain_and_cover_sample_size_simulation_and_inputs() {
    let base = Caveats {
        pairs: 10,
        uncertain: false,
        uncalibrated: 2,
        robots: 4,
        no_spread: false,
    };
    let nominal = limitations(base);
    assert!(nominal
        .iter()
        .any(|s| s.contains("simulated matches, not field results")));
    assert!(nominal.iter().any(|s| s.starts_with("Nominal inputs")));
    assert!(nominal
        .iter()
        .any(|s| s.contains("2 of 4 robots use uncalibrated")));
    assert!(!nominal.iter().any(|s| s.contains("too few")));
    assert!(nominal.iter().any(|s| s.contains("provisional")));
    let uncertain = limitations(Caveats {
        uncertain: true,
        uncalibrated: 0,
        ..base
    });
    assert!(uncertain.iter().any(|s| s.starts_with("Uncertain inputs")));
    assert!(!uncertain.iter().any(|s| s.contains("uncalibrated builder")));
    assert!(limitations(Caveats { pairs: 1, ..base })[0].contains("One seed"));
    assert!(limitations(Caveats { pairs: 3, ..base })[0].contains("3 seeds are too few"));
    assert!(limitations(Caveats { pairs: 0, ..base })[0].contains("nothing to compare"));
    assert!(limitations(Caveats {
        no_spread: true,
        ..base
    })
    .iter()
    .any(|s| s.contains("Every seed gave the same difference")));
}

#[test]
fn a_quantile_probability_that_is_not_a_number_gives_none() {
    assert_eq!(quantile(&[1., 2., 3.], f64::NAN), None);
    assert_eq!(quantile(&[1., 2., 3.], f64::INFINITY), Some(3.));
    assert_eq!(quantile(&[1., 2., 3.], f64::NEG_INFINITY), Some(1.));
}

/// experiment-3: equal paired differences on one metric say nothing about the seeds' spread on
/// the others, so the sentence is about the metric.
#[test]
fn a_constant_difference_is_described_as_this_metric_not_the_seeds() {
    let line = limitations(Caveats {
        pairs: 10,
        no_spread: true,
        ..Caveats::default()
    })
    .into_iter()
    .find(|s| s.starts_with("Every seed gave the same difference"))
    .unwrap();
    assert!(line.contains("on this metric"), "{line}");
    assert!(!line.contains("the seeds carry no variability"), "{line}");
}

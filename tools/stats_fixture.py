#!/usr/bin/env python3
"""Independent reference values for src/stats.rs.

Writes tests/fixtures/stats.json, which tests/stats.rs compares against the Rust
implementation. Nothing here shares code with the Rust side:

- descriptive statistics come from Python's `statistics` module (exact rational
  arithmetic for mean and variance, `quantiles(..., method="inclusive")` for percentiles);
- Student t critical values come from `scipy.stats.t.ppf` when scipy is installed,
  otherwise from mpmath, otherwise from a pure-Python Simpson integration of the t
  density with bisection. The source actually used is recorded in the file.

The data sets are SYNTHETIC: fixed hand-written lists plus lists from `random.Random`
with fixed seeds. They are arithmetic test vectors, not simulation or field results.

Usage:
    python3 tools/stats_fixture.py                # rewrite tests/fixtures/stats.json
    python3 tools/stats_fixture.py --rust-table   # print the constant table used by src/stats.rs
                                                  # (needs mpmath; 30-digit root finding)
"""
import json
import math
import random
import statistics
import sys
from pathlib import Path

CONFIDENCE = 0.95
MIN_DIRECTION_N = 5


def t_source():
    try:
        from scipy import stats as scipy_stats
        import scipy

        return f"scipy {scipy.__version__} stats.t.ppf", lambda df: float(scipy_stats.t.ppf(0.975, df))
    except ImportError:
        pass
    try:
        import mpmath

        return f"mpmath {mpmath.__version__} betainc root", t_mpmath
    except ImportError:
        return "pure Python Simpson integration and bisection", t_simpson


def t_mpmath(df, digits=30):
    import mpmath

    mpmath.mp.dps = digits
    nu = mpmath.mpf(df)

    def cdf(t):
        x = nu / (nu + t * t)
        return 1 - mpmath.betainc(nu / 2, mpmath.mpf(1) / 2, 0, x, regularized=True) / 2

    return mpmath.findroot(lambda t: cdf(t) - mpmath.mpf("0.975"), 2.0 if df > 2 else 6.0)


def t_simpson(df):
    log_c = math.lgamma((df + 1) / 2) - math.lgamma(df / 2) - 0.5 * math.log(df * math.pi)

    def pdf(t):
        return math.exp(log_c - (df + 1) / 2 * math.log1p(t * t / df))

    def cdf(t, steps=20000):
        h = t / steps
        total = pdf(0) + pdf(t)
        for k in range(1, steps):
            total += pdf(k * h) * (4 if k % 2 else 2)
        return 0.5 + total * h / 3

    low, high = 1.0, 20.0
    for _ in range(80):
        mid = (low + high) / 2
        if cdf(mid) < 0.975:
            low = mid
        else:
            high = mid
    return (low + high) / 2


def percentile(data, p):
    """p in 1..99. Linear interpolation between closest ranks, h = (n - 1) * p / 100."""
    if len(data) == 1:
        return float(data[0])
    return float(statistics.quantiles(data, n=100, method="inclusive")[p - 1])


def describe(data):
    return {
        "n": len(data),
        "mean": float(statistics.mean(data)),
        "median": float(statistics.median(data)),
        "min": float(min(data)),
        "max": float(max(data)),
        "p10": percentile(data, 10),
        "p25": percentile(data, 25),
        "p75": percentile(data, 75),
        "p90": percentile(data, 90),
        "sd": float(statistics.stdev(data)) if len(data) > 1 else None,
    }


def paired(baseline, variant, higher_is_better, critical):
    d = [b - a for a, b in zip(baseline, variant)]
    n = len(d)
    mean = float(statistics.mean(d))
    sd = float(statistics.stdev(d)) if n > 1 else None
    t = critical(n - 1) if n > 1 else None
    interval = None
    if n > 1:
        half = t * sd / math.sqrt(n)
        interval = [mean - half, mean + half]
    up = sum(1 for x in d if x > 0)
    down = sum(1 for x in d if x < 0)
    if n >= 2 and all(x == 0 for x in d):
        verdict = "NoDifference"
    elif n >= MIN_DIRECTION_N and (interval[0] > 0 or interval[1] < 0):
        verdict = "FavorsVariant" if (mean > 0) == higher_is_better else "FavorsBaseline"
    else:
        verdict = "Inconclusive"
    return {
        "n": n,
        "mean": mean,
        "median": float(statistics.median(d)),
        "min": float(min(d)),
        "max": float(max(d)),
        "sd": sd,
        "t_critical": t,
        "ci95": interval,
        "better": up if higher_is_better else down,
        "equal": n - up - down,
        "worse": down if higher_is_better else up,
        "verdict": verdict,
    }


def cases():
    out = [
        ("one pair", [12.0], [15.0], True),
        ("one pair, no change", [7.0], [7.0], True),
        ("two pairs", [3.0, 9.0], [5.0, 8.0], True),
        ("identical arms", [4.0, 9.0, 1.0, 6.0, 6.0], [4.0, 9.0, 1.0, 6.0, 6.0], True),
        ("constant shift, zero variance", [10.0, 14.0, 9.0, 21.0, 3.0, 8.0], [13.0, 17.0, 12.0, 24.0, 6.0, 11.0], True),
        ("constant arms", [5.0] * 8, [5.0] * 8, False),
        ("clear gain, five seeds", [30.0, 33.0, 27.0, 36.0, 30.0], [39.0, 45.0, 36.0, 42.0, 42.0], True),
        ("clear gain, four seeds stays inconclusive", [30.0, 33.0, 27.0, 36.0], [39.0, 45.0, 36.0, 42.0], True),
        ("lower is better", [4.2, 5.1, 3.9, 4.8, 4.4, 5.0], [3.1, 3.9, 3.0, 3.6, 3.7, 3.5], False),
        ("mixed signs", [12.0, 15.0, 9.0, 18.0, 21.0, 6.0, 12.0], [15.0, 12.0, 12.0, 15.0, 24.0, 3.0, 12.0], True),
        ("negative values", [-3.5, -1.25, 0.0, 2.75, -8.0], [-4.5, -1.0, 0.5, 1.75, -9.5], True),
        ("large magnitude", [1.0e9 + k * 37.5 for k in range(9)], [1.0e9 + k * 37.25 + 3 for k in range(9)], True),
        ("tiny fractions", [k / 7 for k in range(11)], [k / 7 + (0.001 if k % 3 else -0.002) for k in range(11)], True),
    ]
    for seed, n in [(1, 3), (2, 5), (3, 10), (4, 30), (5, 30), (6, 61), (7, 100)]:
        rng = random.Random(seed)
        a = [float(rng.randint(0, 60)) for _ in range(n)]
        b = [x + rng.randint(-6, 9) for x in a]
        out.append((f"seeded integers {seed} n={n}", a, b, seed % 2 == 1))
    for seed, n in [(11, 7), (12, 30), (13, 99)]:
        rng = random.Random(seed)
        a = [rng.gauss(40, 8) for _ in range(n)]
        b = [x + rng.gauss(1.5, 4) for x in a]
        out.append((f"seeded normals {seed} n={n}", a, b, True))
    return out


def rust_table():
    print("// Generated by tools/stats_fixture.py --rust-table (mpmath, 30-digit root finding).")
    print("const T_975: [f64; 99] = [")
    for df in range(1, 100):
        print(f"    {float(t_mpmath(df))!r},")
    print("];")


def main():
    if "--rust-table" in sys.argv:
        return rust_table()
    source, critical = t_source()
    doc = {
        "note": "SYNTHETIC arithmetic test vectors generated by tools/stats_fixture.py. "
        "Independent of src/stats.rs: Python statistics module for descriptive values, "
        "the recorded t source for critical values. Not simulation or field data.",
        "python": sys.version.split()[0],
        "t_source": source,
        "quantile_method": "linear interpolation between closest ranks, h = (n - 1) * p "
        "(statistics.quantiles method='inclusive'; Hyndman and Fan type 7)",
        "confidence": CONFIDENCE,
        "min_direction_n": MIN_DIRECTION_N,
        "t_critical": [{"df": df, "t": critical(df)} for df in range(1, 100)],
        "cases": [
            {
                "name": name,
                "higher_is_better": better,
                "baseline": a,
                "variant": b,
                "describe_baseline": describe(a),
                "describe_variant": describe(b),
                "paired": paired(a, b, better, critical),
            }
            for name, a, b, better in cases()
        ],
    }
    path = Path(__file__).resolve().parent.parent / "tests" / "fixtures" / "stats.json"
    path.write_text(json.dumps(doc, indent=1) + "\n")
    print(f"wrote {path} ({len(doc['cases'])} cases, t source: {source})")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Opens the page behind each vendor figure in data/parts.json and looks for the figure on it.

    python3 tools/parts_check.py               every vendor mass and motor
    python3 tools/parts_check.py --sample 25   a random 25 of them (--seed repeats a choice)

A mass counts as confirmed when the page states a weight, in any unit, that rounds to it. For
Shopify stores the weight field of the listing counts as well. Swerve ratios are not checked:
several vendors publish them as pictures. Needs the network, only the standard library, and is not
part of the test suite, because shops change their pages. Exit code 1 if a figure was not found.
"""
import argparse, html, json, math, pathlib, random, re, sys, time, urllib.request

DATA = pathlib.Path(__file__).resolve().parent.parent / "data" / "parts.json"
UNIT = {"kg": 1000, "g": 1, "gram": 1, "lb": 453.59237, "pound": 453.59237, "oz": 28.349523, "ounce": 28.349523}
WEIGHT = re.compile(r"(?<![\w.])(\d+(?:[.,]\d+)?|\.\d+)\s*(?:-\s*)?(kg|kilograms?|grams?|g|lbs?|pounds?|oz|ounces?)\b", re.I)
pages = {}


def get(url):
    request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0 (compatible; parts-check)"})
    for wait in (2, 6, 0):
        try:
            with urllib.request.urlopen(request, timeout=30) as r:
                return r.read().decode("utf-8", "replace")
        except Exception as e:
            error = e
            time.sleep(wait)
    return f"FAILED {error}"


def page(url):
    """The page as text, the weights on it in grams with their rounding, and any error."""
    if url in pages:
        return pages[url]
    grams, error, raw = [], None, ""
    if "motors.ctr-electronics.com" in url:  # the page fills its table from this file
        url = "https://motors.ctr-electronics.com/assets/motor_data/motors.json"
    if "/products/" in url and "revrobotics" not in url:
        raw = get(url.split("?")[0] + ".json")
        try:
            product = json.loads(raw)["product"]
            raw = product["body_html"] or ""
            for v in product["variants"]:
                # Shopify keeps the figure the shop typed and its unit.
                unit = UNIT.get(v.get("weight_unit"), 1)
                grams.append((v.get("weight", 0) * unit, 0.51 if unit == 1 else 0.0051 * unit))
        except (ValueError, KeyError):
            error = raw[:80] if raw.startswith("FAILED") else "no product data"
    else:
        raw = get(url + ".md" if url.startswith("https://docs.") and not url.endswith((".md", ".html")) else url)
        if raw.startswith("FAILED") and url.startswith("https://docs."):
            raw = get(url)
        error = raw[:80] if raw.startswith("FAILED") else None
    text = re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", " ", re.sub(r"(?s)<(script|style).*?</\1>", " ", raw))))
    for number, unit in WEIGHT.findall(text + " " + " ".join(re.findall(r'"weight[^{}]{0,80}', raw))):
        number = number.replace(",", ".")
        unit = unit.lower().rstrip("s")
        unit = {"kilogram": "kg"}.get(unit, unit)
        digits = len(number.partition(".")[2])
        grams.append((float(number) * UNIT[unit], 0.51 * 10**-digits * UNIT[unit]))
    # "Weight: 0.3, 0.5 lbs." names the unit once for the whole list.
    for part in re.findall(r"(?i)weights?\b(.{0,140})", text):
        for m in re.finditer(r"\d*\.?\d+", part):
            unit = re.search(r"(?i)\b(kg|g|lb|oz|pound|gram)s?\b", part[m.end():])
            if unit:
                digits = len(m[0].partition(".")[2])
                each = UNIT[unit[1].lower()]
                grams.append((float(m[0]) * each, 0.51 * 10**-digits * each))
    pages[url] = text, grams, error
    time.sleep(0.4)
    return pages[url]


def checks(data):
    """Name, page, and what to look for: grams, or a list of numbers."""
    for e in data["entries"]:
        if e["basis"] == "vendor" and e.get("mass"):
            yield e["id"], e["source"], e["mass"] * 1000
    for w in data["wheels"]:
        if w["basis"] == "vendor":
            for s in w["sizes"]:
                if s.get("basis", "vendor") != "vendor":
                    continue
                for a, g in s.get("grams", {}).items():
                    size = "x".join(map(str, s["in"]))
                    yield f"{w['id']}-{size}" + ("" if a == "any" else f"-{a}a"), s.get("pages", {}).get(a) or s.get("source", w["source"]), g
    for m in data["motors"]:
        if m["basis"] == "vendor":
            rpm = m["free_speed"] * 30 / math.pi
            yield m["id"] + " (motor)", m["source"], [rpm, m["stall_torque"], m["stall_current"]]


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--sample", type=int)
    p.add_argument("--seed", type=int, default=0)
    p.add_argument("--only", help="check ids that contain this text")
    a = p.parse_args()
    todo = [c for c in checks(json.loads(DATA.read_text())) if not a.only or a.only in c[0]]
    if a.sample:
        todo = random.Random(a.seed).sample(todo, min(a.sample, len(todo)))
    missing = 0
    for name, url, want in todo:
        text, grams, error = page(url)
        if isinstance(want, list):
            numbers = [float(x.replace(",", "")) for x in re.findall(r"\d[\d,]*\.?\d*", text) if x.strip(",")]
            lost = [x for x in want if not any(abs(n - x) <= 0.006 * x for n in numbers)]
            ok, said = not lost, "" if not lost else "not on the page: " + ", ".join(f"{x:.4g}" for x in lost)
        else:
            ok = any(abs(g - want) <= max(slack, 0.006 * want) for g, slack in grams)
            near = sorted({round(g, 1) for g, _ in grams if g}, key=lambda g: abs(g - want))[:4]
            said = f"{want:.4g} g" + ("" if ok else f", page says {near}")
        missing += not ok
        print("ok     " if ok else "MISSING", name, "|", error or said, "|", url, flush=True)
    print(f"{len(todo) - missing} of {len(todo)} confirmed")
    sys.exit(missing > 0)


if __name__ == "__main__":
    main()

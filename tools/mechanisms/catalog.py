"""Rebuild web/mechanisms.json onto the catalog schema (web/mechanism.ts).

Run from the repository root:  python3 tools/mechanisms/catalog.py

Idempotent. For every existing entry it adds search fields (keywords, aliases, tags), its place in the
family tree (level, parentId) and, where the game itself settles it, a status. Then it merges each
researched batch in tools/mechanisms/research-*.json: new ids are appended, ids that already exist only
gain search fields, examples, specs, COTS rows and sources (renumbered to follow the entry's own).
Existing summaries, details and simulator values are never overwritten.

Keywords and aliases are search aids written for this catalog, not sourced claims. Seasons and game
pieces are derived from each entry's cited examples. Status is set here only when a season-only game
element decides it; anything else comes from a research batch with its source, or stays unset.
"""
import glob
import json
import os

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
LIB = os.path.join(ROOT, "web", "mechanisms.json")
LATEST = 2026

# Game pieces of each game, for the gamePieces tag. Keyed by the game names the examples use.
PIECES = {
    "Triple Play": ["tetra"], "Rack 'n' Roll": ["inner tube"], "Breakaway": ["ball"], "Logo Motion": ["inner tube"],
    "Rebound Rumble": ["ball"], "Ultimate Ascent": ["disc"], "Aerial Assist": ["ball"], "Recycle Rush": ["tote", "container"],
    "Stronghold": ["boulder", "ball"], "Steamworks": ["fuel", "gear", "ball"], "Power Up": ["cube"],
    "Deep Space": ["cargo", "hatch panel", "ball"], "Infinite Recharge": ["power cell", "ball"], "Rapid React": ["cargo", "ball"],
    "Charged Up": ["cone", "cube"], "Crescendo": ["note"], "Reefscape": ["coral", "algae"], "Rebuilt": ["fuel", "ball"],
}
ACTION = {"drive": "traverse", "intake": "collect", "storage": "index", "shooter": "launch", "arm": "place", "endgame": "climb"}

# id: (level, parentId, keywords, aliases, status)
# Status only where a one-season game element settles it: that element is gone after its season.
O = "obsolete"
META = {
    # Arm and lift
    "elevator-single-stage": ("variant", None, ["elevator", "lift", "one stage", "carriage", "vertical slide", "chain or belt lift"], ["1 stage elevator", "single stage lift"], None),
    "elevator-continuous": ("variant", None, ["elevator", "multi stage lift", "continuous rigging", "belt elevator", "tall reach", "telescoping stages"], ["continuous elevator", "2 stage elevator"], None),
    "elevator-cascade": ("variant", None, ["elevator", "multi stage lift", "cascade rigging", "fast stages", "tall reach"], ["cascade elevator", "cascade lift"], None),
    "elevator-tilted": ("variant", None, ["elevator", "slanted lift", "angled elevator", "reach forward and up", "scoring height"], ["tilted elevator", "slanted elevator", "angled elevator"], None),
    "elevator-wrist": ("variant", None, ["elevator", "wrist", "end effector angle", "pivoting intake on lift", "scoring height"], ["elevator and wrist"], None),
    "laterator": ("variant", None, ["horizontal elevator", "sideways slide", "extend forward", "linear extension", "reach"], ["horizontal elevator", "lateral elevator"], None),
    "elevator-arm": ("variant", None, ["elevator", "arm on lift", "pivot on carriage", "reach and height", "scoring both sides"], ["elevator with arm", "elevator plus arm"], None),
    "pivot-arm": ("family", None, ["arm", "pivot", "single joint", "shoulder", "swing to score"], ["single jointed arm", "pivot arm", "shoulder arm"], None),
    "double-jointed-arm": ("variant", "pivot-arm", ["arm", "two joints", "shoulder and elbow", "reach any height", "articulated"], ["double jointed arm", "dja", "two jointed arm"], None),
    "telescoping-arm": ("variant", None, ["arm", "extending arm", "telescope", "pivot and extend", "reach"], ["pink arm", "telescopic arm", "2910 arm", "extending arm"], None),
    "four-six-bar-linkage": ("variant", None, ["linkage", "four bar", "six bar", "parallel arm", "keeps end level"], ["4 bar", "6 bar", "fourbar", "sixbar"], None),
    "roller-claw": ("variant", None, ["claw", "rollers", "grab and spit", "end effector", "gripper"], ["roller gripper", "roller end effector"], None),
    "pneumatic-claw": ("variant", None, ["claw", "pneumatics", "pincher", "grab", "gripper"], ["pneumatic gripper", "piston claw"], None),
    "hatch-panel-2019": ("season-specific", None, ["hatch panel", "velcro", "deep space", "disc placer", "2019"], ["hatch mechanism", "hatch grabber"], O),
    "coral-algae-end-effector-2025": ("season-specific", None, ["coral", "algae", "reefscape", "end effector", "2025", "reef"], ["coral end effector", "algae end effector"], O),
    # Drive
    "swerve-drive": ("family", None, ["swerve", "holonomic", "modules", "strafe", "field oriented", "coaxial"], ["swerve drive", "coaxial swerve"], None),
    "swerve-sds-mk4-family": ("product", "swerve-drive", [], [], None),
    "swerve-sds-mk5": ("product", "swerve-drive", ["swerve module", "mk5", "mk5n", "mk5i", "sds", "2026"], ["MK5", "Mark 5"], None),
    "swerve-rev-maxswerve": ("product", "swerve-drive", ["swerve module", "rev", "maxswerve", "3 in wheel", "neo vortex"], ["MAXSwerve", "max swerve", "REV swerve"], None),
    "swerve-wcp-x2": ("product", "swerve-drive", ["swerve module", "wcp", "x2", "x2i", "x2t", "west coast products"], ["Swerve X2", "X2i", "X2t", "WCP swerve"], None),
    "kop-tank-am14u": ("product", None, ["tank", "kit of parts", "kitbot", "chassis", "rookie", "beginner drivetrain"], ["AM14U", "kitbot", "KOP chassis", "kop drive"], None),
    "west-coast-drive-6wd": ("variant", None, ["tank", "six wheel", "drop center", "skid steer", "differential"], ["WCD", "west coast", "6wd", "drop center"], None),
    "tank-8wd": ("variant", None, ["tank", "eight wheel", "skid steer", "pushing", "differential"], ["8wd", "eight wheel drive"], None),
    "tank-two-speed-shifting": ("variant", None, ["tank", "shifting gearbox", "two speed", "high and low gear", "pushing"], ["shifter", "2 speed", "dog shifter"], None),
    "mecanum-drive": ("family", None, ["mecanum", "holonomic", "strafe", "rollers at 45 degrees", "four wheel"], ["mecanum", "mechanum", "macanum"], None),
    "omni-holonomic-kiwi": ("family", None, ["omni wheels", "holonomic", "x drive", "kiwi", "three wheel", "strafe"], ["x-drive", "kiwi drive", "killough"], None),
    "h-drive-slide": ("family", None, ["omni wheels", "h drive", "slide drive", "center strafe wheel", "strafe"], ["h-drive", "slide drive"], None),
    "butterfly-octocanum": ("family", None, ["butterfly", "octocanum", "switchable drive", "mecanum and traction", "strafe"], ["octocanum", "butterfly drive"], None),
    "tank-treads": ("variant", None, ["treads", "tracks", "tank", "rough terrain", "obstacles"], ["tracked drive", "track drive", "tank tracks"], None),
    "crab-drive": ("variant", "swerve-drive", ["crab", "all wheels steer together", "unicorn", "strafe", "steering"], ["crab steering", "unison swerve"], None),
    "two-wheel-caster": ("variant", None, ["two wheel", "caster", "simple drive", "differential", "beginner drivetrain"], ["casterbot", "2wd"], None),
    # Endgame
    "rope-climber-ratchet-winch": ("variant", None, ["rope climb", "winch", "spool", "ratchet", "steamworks", "2017"], ["rope climber", "winch climber"], O),
    "telescoping-hook-climber": ("family", None, ["climber", "hook", "telescoping", "hang", "bar", "rung"], ["telescoping climber", "hook climber"], None),
    "traversal-rung-climber": ("season-specific", "telescoping-hook-climber", ["traversal", "rung to rung", "rapid react", "2022", "hang", "bar"], ["traversal climber", "high bar climber"], O),
    "hab-stilts-lift": ("season-specific", None, ["stilts", "legs", "hab", "deep space", "2019", "level 3"], ["stilt climber", "hab lift", "climbing legs"], O),
    "elevator-driven-hab-lift": ("season-specific", "hab-stilts-lift", ["hab", "elevator climb", "deep space", "2019", "level 3"], ["elevator climber"], O),
    "buddy-climb-forks": ("variant", None, ["buddy climb", "forks", "ramp", "lift partner", "carry teammate"], ["buddy lift", "forklift", "ramps"], None),
    "chain-hook-climber-trap": ("season-specific", "telescoping-hook-climber", ["chain", "hook", "trap", "crescendo", "2024", "stage"], ["chain climber", "trap climber"], O),
    "cage-claw-climber": ("season-specific", None, ["cage", "deep cage", "shallow cage", "reefscape", "2025", "claw"], ["cage climber", "deep climb"], O),
    "drive-on-balance-platform": ("season-specific", None, ["balance", "charge station", "bridge", "drive on", "platform", "auto balance"], ["charge station", "balance bridge"], O),
    "pyramid-ladder-climber": ("season-specific", None, ["pyramid", "ladder climb", "ultimate ascent", "2013", "bars"], ["pyramid climber"], O),
    "tower-rung-climber": ("season-specific", "telescoping-hook-climber", [], [], None),
    # Intake
    "full-width-otb-roller": ("family", None, ["intake", "over the bumper", "full width", "roller", "floor pickup", "ground intake"], ["OTB", "full width intake", "slapdown"], None),
    "linear-deploy-otb": ("variant", "full-width-otb-roller", ["intake", "over the bumper", "linear slide", "rack and pinion", "deploy", "floor pickup"], ["linear intake", "sliding intake"], None),
    "narrow-end-effector-intake": ("variant", None, ["intake", "end effector", "narrow", "on the arm", "center pickup"], ["end effector intake", "arm intake"], None),
    "under-the-bumper": ("family", None, ["intake", "under the bumper", "in frame", "floor pickup", "touch it own it"], ["UTB", "under bumper", "in-frame intake"], None),
    "rear-side-intake": ("variant", None, ["intake", "rear", "side", "back of robot", "floor pickup"], ["side intake", "rear intake"], None),
    "dual-intake": ("variant", "full-width-otb-roller", ["intake", "two intakes", "front and back", "both sides", "floor pickup"], ["double intake", "front and back intake"], None),
    "ground-roller-claw": ("variant", None, ["intake", "claw", "pincher", "ground pickup", "cube", "cone"], ["ground claw", "pincher intake"], None),
    "suction-vacuum": ("variant", None, ["suction", "vacuum", "gripper", "suction cup", "pump"], ["vacuum gripper", "suction cup"], None),
    "station-funnel-chute": ("variant", None, ["funnel", "chute", "human player", "station", "source", "feeder"], ["funnel intake", "station intake", "chute"], None),
    "mecanum-vectoring-centering": ("variant", "full-width-otb-roller", ["intake", "centering", "vectoring", "mecanum rollers", "omni rollers", "funnel pieces"], ["vectoring intake", "centering wheels"], None),
    "compliant-flex-wheel-roller": ("variant", "full-width-otb-roller", ["intake", "compliant wheels", "flex wheels", "grip", "roller"], ["compliant wheel intake", "flex wheel"], None),
    "tube-roller-tubing": ("variant", "full-width-otb-roller", ["intake", "tube roller", "surgical tubing", "silicone", "roller"], ["tubing roller", "surgical tubing intake"], None),
    "polycord-belt-intake": ("variant", "full-width-otb-roller", ["intake", "polycord", "round belt", "belts", "roller"], ["polycord", "round belt intake"], None),
    # Storage
    "single-piece-holder": ("variant", None, ["storage", "one piece", "end effector", "beam break", "holder"], ["single holder"], None),
    "two-piece-serializer-2022": ("season-specific", "beam-break-conveyor-indexer", ["serializer", "two balls", "color sorting", "rapid react", "2022", "reject opponent cargo"], ["serializer", "color sorter"], O),
    "five-ball-belt-tower-2020": ("season-specific", "beam-break-conveyor-indexer", ["tower", "five balls", "belt indexer", "infinite recharge", "2020", "vertical"], ["ball tower", "vertical indexer"], O),
    "spindexer": ("variant", "beam-break-conveyor-indexer", ["spindexer", "rotating drum", "spinning floor", "indexer", "balls"], ["spindexor", "spin indexer"], None),
    "large-hopper-roller-floor": ("family", None, ["hopper", "magazine", "roller floor", "lots of balls", "fuel"], ["hopper", "magazine"], None),
    "expanding-net-hopper-2026": ("season-specific", "large-hopper-roller-floor", ["hopper", "net", "expanding", "rebuilt", "2026", "fuel"], ["net hopper", "expanding hopper"], None),
    "big-dumper": ("variant", "large-hopper-roller-floor", ["dumper", "dump", "bulk hopper", "empty all at once", "low goal"], ["dumper", "dump bed"], None),
    "beam-break-conveyor-indexer": ("family", None, ["indexer", "conveyor", "beam break", "sensors", "feed shooter"], ["indexer", "conveyor", "magazine"], None),
    # Shooter
    "single-flywheel-fixed-hood": ("family", None, ["shooter", "flywheel", "hood", "fixed angle", "launcher", "balls"], ["fixed hood shooter", "flywheel shooter"], None),
    "single-flywheel-adjustable-hood": ("variant", "single-flywheel-fixed-hood", ["shooter", "flywheel", "adjustable hood", "variable angle", "shoot from anywhere"], ["adjustable hood", "variable hood shooter"], None),
    "flywheel-with-hood-rollers": ("variant", "single-flywheel-fixed-hood", ["shooter", "flywheel", "hood rollers", "backspin", "top roller"], ["backspin shooter", "hood roller shooter"], None),
    "dual-counter-rotating-wheels": ("variant", "single-flywheel-fixed-hood", ["shooter", "two wheels", "counter rotating", "pinch shooter", "matched speed"], ["dual wheel shooter", "counter rotating shooter"], None),
    "differential-top-bottom-wheels": ("variant", "single-flywheel-fixed-hood", ["shooter", "top and bottom wheels", "spin control", "differential speed", "note"], ["differential shooter", "split speed shooter"], None),
    "turreted-shooter": ("variant", "single-flywheel-fixed-hood", ["shooter", "turret", "aim while driving", "shoot on the move", "rotating"], ["turret", "turret shooter"], None),
    "wide-drum-multilane": ("variant", "single-flywheel-fixed-hood", [], [], None),
    "linear-disc-shooter": ("season-specific", None, ["frisbee", "disc", "linear shooter", "ultimate ascent", "2013"], ["frisbee shooter", "disc shooter"], O),
    "catapult": ("family", None, ["catapult", "throw", "arm launcher", "spring", "big ball"], ["catapult", "launcher arm"], None),
    "linear-puncher": ("variant", None, ["puncher", "kicker", "linear", "spring", "punch"], ["puncher", "kicker"], None),
    "pneumatic-launcher": ("variant", "catapult", ["pneumatics", "cylinder", "launcher", "punch", "catapult"], ["pneumatic catapult", "piston launcher"], None),
    "low-goal-roller-spitter": ("variant", None, ["low goal", "spitter", "reverse intake", "roller", "eject"], ["spitter", "low goal scorer"], None),
    "pivoting-note-shooter": ("season-specific", "single-flywheel-fixed-hood", ["shooter", "pivot", "note", "crescendo", "2024", "angle"], ["pivot shooter", "note shooter"], O),
}
# The 2026 game elements are current.
CURRENT = {"expanding-net-hopper-2026", "tower-rung-climber", "wide-drum-multilane"}


def clean(words):
    out = []
    for w in words:
        w = w.strip().lower()
        if w and w not in out:
            out.append(w)
    return out


def merge_into(entry, batch):
    """Adds a research batch's fields to an existing entry without touching its own text or sim values."""
    used = {s["id"] for s in entry["sources"]}
    by_url = {s["url"]: s["id"] for s in entry["sources"]}
    remap = {}
    for s in batch.get("sources", []):
        if s["url"] in by_url:
            remap[s["id"]] = by_url[s["url"]]
            continue
        n = max(used) + 1
        used.add(n)
        by_url[s["url"]] = n
        remap[s["id"]] = n
        entry["sources"].append({**s, "id": n})

    def ref(x):
        if "source" in x and x["source"] is not None:
            x = {**x, "source": remap[x["source"]]}
        return x

    for key in ("examples", "specs", "cots"):
        have = entry.setdefault(key, [])
        for x in batch.get(key, []):
            x = ref(x)
            same = (lambda a: (a["team"], a["year"]) == (x["team"], x["year"])) if key == "examples" else (lambda a: a.get("label", a.get("product")) == x.get("label", x.get("product")))
            if not any(same(a) for a in have):
                have.append(x)
    if "weightKg" in batch and "weightKg" not in entry:
        entry["weightKg"] = ref(batch["weightKg"])
    entry["keywords"] = clean(entry.get("keywords", []) + batch.get("keywords", []))
    entry["aliases"] = list(dict.fromkeys(entry.get("aliases", []) + batch.get("aliases", [])))
    for k in ("level", "parentId", "status"):
        if k in batch:
            entry[k] = batch[k]
    if "relatedIds" in batch:
        entry["relatedIds"] = list(dict.fromkeys(entry.get("relatedIds", []) + batch["relatedIds"]))
    if "statusNote" in batch:
        note = batch["statusNote"]
        for old, new in remap.items():
            note = note.replace(f"[{old}]", f"[{new}]")
        entry["statusNote"] = note


def derive_tags(entry):
    tags = entry.setdefault("tags", {})
    seasons = sorted({e["year"] for e in entry.get("examples", [])} | set(tags.get("seasons", [])))
    pieces = list(tags.get("gamePieces", []))
    for e in entry.get("examples", []):
        for p in PIECES.get(e["game"], []):
            if p not in pieces:
                pieces.append(p)
    tags["seasons"] = seasons
    tags["gamePieces"] = pieces
    tags["actions"] = list(dict.fromkeys(tags.get("actions", []) + [ACTION[entry["system"]]]))


def main():
    lib = json.load(open(LIB))
    by = {m["id"]: m for m in lib}
    for id_, (level, parent, keywords, aliases, status) in META.items():
        m = by[id_]
        m["level"] = level
        if parent:
            m["parentId"] = parent
        m["keywords"] = clean(m.get("keywords", []) + keywords)
        m["aliases"] = list(dict.fromkeys(m.get("aliases", []) + aliases))
        if status and id_ not in CURRENT and "status" not in m:
            m["status"] = status
            m["statusNote"] = "Built for a game element that only that season used."
            years = [e["year"] for e in m.get("examples", [])]
            if years:
                m["until"] = max(years)
    researched = {b["id"] for path in glob.glob(os.path.join(os.path.dirname(__file__), "research-*.json")) for b in json.load(open(path))}
    missing = set(by) - set(META) - researched
    assert not missing, f"no catalog metadata for {sorted(missing)}"
    for path in sorted(glob.glob(os.path.join(os.path.dirname(__file__), "research-*.json"))):
        for b in json.load(open(path)):
            if b.get("merge"):
                merge_into(by[b["id"]], b)
            elif b["id"] in by:
                pass  # Already appended by an earlier run.
            else:
                entry = {k: v for k, v in b.items() if k != "merge"}
                entry["keywords"] = clean(entry["keywords"])
                lib.append(entry)
                by[entry["id"]] = entry
    for m in lib:
        derive_tags(m)
    with open(LIB, "w") as f:
        json.dump(lib, f, indent=1, ensure_ascii=False)
        f.write("\n")
    print(f"{len(lib)} entries written to {os.path.relpath(LIB, ROOT)}")


if __name__ == "__main__":
    main()

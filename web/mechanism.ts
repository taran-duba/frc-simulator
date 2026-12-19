// Catalog schema for web/mechanisms.json. Entries are built and merged by tools/mechanisms/catalog.py.
// The research behind the newer entries is summarized in docs/MECHANISM_CATALOG.md.
import type { Spec, System } from "./library";

/** Where an entry sits in the family tree. */
export type Level = "family" | "variant" | "product" | "season-specific";
/** Whether teams can and do still build it. Unset means no source settled it. */
export type Status = "active" | "declining" | "obsolete" | "restricted" | "illegal" | "discontinued";
/** How a number was obtained. */
export type Provenance = "measured" | "team-reported" | "derived" | "estimated" | "unknown";

/** A simulator value with where it came from. */
export type SimValue<T> = {
  /** Null when unknown. */
  value: T | null;
  /** SI unit as the simulator expects it: m, kg, rad, m/s, m/s^2, rad/s, ticks (0.01 s). */
  unit?: string;
  provenance: Provenance;
  /** The math or reasoning; present for derived and estimated values. */
  basis?: string;
  /** Id in the entry's own sources. */
  source?: number;
};

/** Sourced simulator values per system, in the engine's units. Unknown values stay null, never guessed. */
export type SimValues = {
  drive?: {
    type: SimValue<"Swerve" | "Differential">;
    speed: SimValue<number>;
    accel: SimValue<number>;
    yawRate: SimValue<number>;
    grip: SimValue<number>;
  };
  intake?: {
    edge: SimValue<"Front" | "Rear" | "Left" | "Right">;
    width: SimValue<number>;
    height: SimValue<number>;
    reach: SimValue<number>;
    pickupTicks: SimValue<number>;
    pickupBatch: SimValue<number>;
  };
  storage?: { capacity: SimValue<number>; transferTicks: SimValue<number> };
  shooter?: {
    rps: SimValue<number>;
    wheelD: SimValue<number>;
    transfer: SimValue<number>;
    elevation: SimValue<number>;
    fireTicks: SimValue<number>;
    lanes: SimValue<number>;
    elevationSpread: SimValue<number>;
    shootOnMove: SimValue<boolean>;
  };
  arm?: {
    reach: SimValue<number>;
    height: SimValue<number>;
    ticks: SimValue<number>;
    place: SimValue<boolean>;
  };
  endgame?: {
    climb: SimValue<boolean>;
    lift: SimValue<number>;
    stroke: SimValue<number | null>;
  };
  /** Behavior the current simulator values cannot express. */
  unmodeled?: string[];
};

/** Catalog fields every entry may carry on top of the builder's Part fields. */
export type CatalogFields = {
  level?: Level;
  /** Family or variant this entry belongs to; always an id in the catalog. */
  parentId?: string;
  /** Alternatives worth comparing; always ids in the catalog. */
  relatedIds?: string[];
  /** Lowercase words a user might type: purpose, motion, game piece, season, slang. */
  keywords?: string[];
  /** Other names, abbreviations, product names and common misspellings. */
  aliases?: string[];
  tags?: {
    /** Derived from the games of the cited examples. */
    gamePieces?: string[];
    /** Derived from the years of the cited examples. */
    seasons?: number[];
    actions?: string[];
    actuation?: string[];
    skill?: "beginner" | "intermediate" | "advanced";
    cost?: "low" | "medium" | "high";
  };
  /** Last season it was common, when it faded out. */
  until?: number | null;
  status?: Status;
  statusNote?: string;
  /** Official rules behind a restricted or illegal status. */
  ruleRefs?: { season: number; rule: string; source: number }[];
  /** Ordered steps of its motion or power path. */
  howItWorks?: string[];
  components?: { part: string; typical: string; source?: number }[];
  cots?: {
    vendor: string;
    product: string;
    url?: string;
    yearsSold?: string;
    available: boolean | null;
    source?: number;
  }[];
  /** kg */
  weightKg?: SimValue<number>;
  /** m */
  footprint?: {
    widthM?: SimValue<number>;
    depthM?: SimValue<number>;
    heightM?: SimValue<number>;
  };
  designTips?: string[];
  /** Sourced simulator values, for entries researched on this schema. Older entries carry `set` instead. */
  sim?: SimValues;
  /**
   * How an entry with `sim` becomes something the builder can fit. "inherit": the parent's settings,
   * with every known `sim` value on top. "reference": shown for reading only, never fitted.
   */
  fit?: "inherit" | "reference";
};

/** The builder settings a `sim` block names, leaving out every unknown value. */
export function knownSettings(sim: SimValues | undefined): Partial<Spec> {
  if (!sim) return {};
  const out: Partial<Spec> = {};
  const put = <K extends keyof Spec>(k: K, v: SimValue<Spec[K]> | undefined) => {
    if (v && v.value !== null && v.provenance !== "unknown") out[k] = v.value as Spec[K];
  };
  const { drive: d, intake: i, storage: s, shooter: h, arm: a, endgame: e } = sim;
  if (d) (put("drive", d.type), put("speed", d.speed), put("accel", d.accel), put("yaw_rate", d.yawRate), put("grip", d.grip));
  if (i)
    (put("intake_edge", i.edge),
      put("intake_width", i.width),
      put("intake_height", i.height),
      put("reach", i.reach),
      put("pickup_ticks", i.pickupTicks),
      put("pickup_batch", i.pickupBatch));
  if (s) (put("capacity", s.capacity), put("transfer_ticks", s.transferTicks));
  if (h)
    (put("rps", h.rps),
      put("wheel_d", h.wheelD),
      put("transfer", h.transfer),
      put("elevation", h.elevation),
      put("fire_ticks", h.fireTicks),
      put("lanes", h.lanes),
      put("elevation_spread", h.elevationSpread),
      put("shoot_on_move", h.shootOnMove));
  if (a) (put("arm_reach", a.reach), put("arm_height", a.height), put("arm_ticks", a.ticks), put("place", a.place));
  if (e) (put("climb", e.climb), put("lift", e.lift), put("stroke", e.stroke as SimValue<number | null>));
  return out;
}
/** The system on/off switch each system's settings imply. */
export const switchOf: Partial<Record<System, Partial<Spec>>> = {
  intake: { intake: true },
  shooter: { shooter: true },
  arm: { arm: true },
};

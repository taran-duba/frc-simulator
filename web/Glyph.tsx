import type { Glyph as Kind } from "./library";

// Plan-view line drawings, 48×40, one stroke weight. Red marks the part that
// moves or does the work; yellow is a game piece.
const ink = { fill: "none", stroke: "currentColor", strokeWidth: 2, strokeLinecap: "round", strokeLinejoin: "round" } as const;
const red = { ...ink, stroke: "var(--red)" };
const piece = { fill: "var(--hl)", stroke: "currentColor", strokeWidth: 1.5 };
const frame = <rect x="10" y="6" width="28" height="28" rx="3" {...ink} />;
const drawings: Record<Kind, React.ReactNode> = {
  swerve: (
    <>
      {frame}
      {[[14, 10], [34, 10], [14, 30], [34, 30]].map(([x, y]) => (
        <g key={x + "-" + y}>
          <circle cx={x} cy={y} r="4.5" {...ink} />
          <path d={`M${x - 3} ${y + 3}L${x + 3} ${y - 3}`} {...red} />
        </g>
      ))}
    </>
  ),
  tank: (
    <>
      {frame}
      {[10, 20, 30].flatMap((y) => [
        <rect key={"l" + y} x="5" y={y - 3} width="5" height="6" rx="1" {...red} />,
        <rect key={"r" + y} x="38" y={y - 3} width="5" height="6" rx="1" {...red} />,
      ])}
    </>
  ),
  mecanum: (
    <>
      {frame}
      {[[7, 8, 1], [37, 8, -1], [7, 26, -1], [37, 26, 1]].map(([x, y, d]) => (
        <g key={x + "-" + y}>
          <rect x={x} y={y} width="5" height="8" rx="1" {...ink} />
          <path d={`M${x} ${y + (d > 0 ? 8 : 0)}L${x + 5} ${y + (d > 0 ? 0 : 8)}`} {...red} />
        </g>
      ))}
    </>
  ),
  omni: (
    <>
      <circle cx="24" cy="20" r="13" {...ink} />
      {[0, 120, 240].map((a) => (
        <rect key={a} x="20" y="3" width="8" height="5" rx="1" transform={`rotate(${a} 24 20)`} {...red} />
      ))}
    </>
  ),
  tread: (
    <>
      {frame}
      <rect x="4" y="6" width="6" height="28" rx="3" {...red} />
      <rect x="38" y="6" width="6" height="28" rx="3" {...red} />
    </>
  ),
  roller: (
    <>
      <rect x="12" y="14" width="26" height="22" rx="3" {...ink} />
      <path d="M8 9H40M8 13H40" {...red} />
      <circle cx="24" cy="4.5" r="3.5" {...piece} />
    </>
  ),
  claw: (
    <>
      <rect x="14" y="20" width="20" height="16" rx="3" {...ink} />
      <path d="M18 20L14 8L21 4M30 20L34 8L27 4" {...red} />
      <circle cx="24" cy="9" r="3.5" {...piece} />
    </>
  ),
  funnel: (
    <>
      <path d="M8 6L18 22V34H30V22L40 6" {...ink} />
      <path d="M18 22H30" {...red} />
      <circle cx="24" cy="12" r="3.5" {...piece} />
    </>
  ),
  none: <path d="M12 20H36" {...ink} strokeDasharray="3 4" />,
  hopper: (
    <>
      <path d="M8 8V34H40V8" {...ink} />
      {[[16, 28], [24, 28], [32, 28], [20, 21], [28, 21], [24, 14]].map(([x, y]) => (
        <circle key={x + "-" + y} cx={x} cy={y} r="3.3" {...piece} />
      ))}
    </>
  ),
  indexer: (
    <>
      <rect x="16" y="4" width="16" height="32" rx="2" {...ink} />
      <path d="M13 8V32" {...red} />
      <circle cx="24" cy="13" r="3.5" {...piece} />
      <circle cx="24" cy="25" r="3.5" {...piece} />
    </>
  ),
  single: (
    <>
      <rect x="14" y="10" width="20" height="20" rx="3" {...ink} />
      <circle cx="24" cy="20" r="4.5" {...piece} />
    </>
  ),
  flywheel: (
    <>
      <circle cx="17" cy="23" r="10" {...ink} />
      <path d="M17 13A20 20 0 0 1 40 26" {...red} />
      <circle cx="31" cy="11" r="3.5" {...piece} />
    </>
  ),
  turret: (
    <>
      <circle cx="24" cy="24" r="12" {...ink} />
      <path d="M24 24L38 8" {...red} strokeWidth="4" />
      <circle cx="24" cy="24" r="3" {...ink} />
    </>
  ),
  catapult: (
    <>
      <path d="M6 34H42" {...ink} />
      <path d="M14 34L30 12" {...red} />
      <path d="M26 12H34V8" {...ink} />
      <circle cx="31" cy="5" r="3.3" {...piece} />
    </>
  ),
  puncher: (
    <>
      <rect x="6" y="14" width="14" height="12" rx="2" {...ink} />
      <path d="M20 20H28M28 13V27" {...red} />
      <circle cx="36" cy="20" r="6" {...piece} />
    </>
  ),
  elevator: (
    <>
      <path d="M14 36V4M34 36V4" {...ink} />
      <rect x="17" y="12" width="14" height="8" rx="1" {...red} />
      <path d="M8 36H40" {...ink} />
    </>
  ),
  pivot: (
    <>
      <path d="M8 36H40M14 36V26" {...ink} />
      <circle cx="14" cy="24" r="3" {...ink} />
      <path d="M14 24L36 8" {...red} />
    </>
  ),
  telescope: (
    <>
      <path d="M8 36H40" {...ink} />
      <path d="M12 32L26 20" {...ink} strokeWidth="5" />
      <path d="M26 20L38 10" {...red} />
    </>
  ),
  fourbar: (
    <>
      <path d="M8 36H40M12 34V24M12 34L12 24" {...ink} />
      <path d="M12 24L34 12M12 32L34 20M34 12V20" {...red} />
    </>
  ),
  hook: (
    <>
      <path d="M6 6H42" {...ink} />
      <path d="M24 36V14C24 9 30 9 30 13" {...red} />
      <rect x="14" y="30" width="20" height="8" rx="2" {...ink} />
    </>
  ),
  winch: (
    <>
      <path d="M24 4V24" {...red} />
      <circle cx="24" cy="29" r="7" {...ink} />
      <circle cx="24" cy="29" r="2" {...ink} />
    </>
  ),
};
export function Glyph({ kind, size = 48 }: { kind: Kind; size?: number }) {
  return (
    <svg viewBox="0 0 48 40" width={size} height={(size * 40) / 48} aria-hidden="true" className="glyph">
      {drawings[kind]}
    </svg>
  );
}

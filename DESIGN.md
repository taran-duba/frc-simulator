# Fieldlab design

**Bumpers on a spec sheet.** Robots wear their alliance bumpers: red or blue Cordura with heavy white numerals. Everything you can measure is set like the one-page robot spec sheet a team tapes to the pit wall: ruled rows, monospaced numbers with units, and a highlighter on what you changed. Tokens live in `web/style.css` `:root`.

## Scene

Students and mentors around one laptop in a lit shop, classroom or gym, often offline on kickoff day. That forces a light work surface, a dark field so the robots read, and self-hosted fonts.

## Color

| Token | Hex | Job |
|---|---|---|
| `--ink` | `#17171A` | Top bar, primary buttons, section rules (2px), selected tabs |
| `--paper` | `#F6F6F2` | Work area ground |
| `--sheet` | `#FFFFFF` | Inspector panel, inputs |
| `--line` | `#D9D9D2` | 1px row hairlines, slider track (decorative only) |
| `--edge` | `#878882` | Input, number box and dropdown borders (3.6:1, meets the 3:1 control rule) |
| `--muted` | `#5C5D58` | Hints, explanation lines (≥ 6:1 on sheet) |
| `--blue` / `--red` | `#1F5FB5` / `#C8232A` | Alliance, and A (blue) against B (red) on a comparison result: score blocks, bumper band, chips, field robots |
| `--blue-tint` / `--red-tint` | `#D6E1F2` / `#F4D6D7` | Unselected bumper chips, with `--blue-ink` / `--red-ink` text |
| `--carpet` | `#2E312E` | Field stage (2D and 3D floor) |
| `--hl` | `#F5D63D` | Highlighter: changed values, edited-system dot, game pieces |
| `--warn*`, `--ok*`, `--err*` | | Review notes, success notices, errors |

Red and blue never mean warning or error. Warnings use amber on cream. Text drawn on the carpet uses the light alliance tints `#8DB4F0` / `#F4999C` (6:1+), never the saturated alliance colors.

## Type

- **Archivo** (variable, `wdth` 62–125, `wght` 400–900), self-hosted in `web/fonts/`. UI at 100% width. Bumper numerals (`.n`) at 62% width, weight 900. Wordmark at 75%/800.
- **Martian Mono** (87.5% width) only for measured values, units, key hints and the one-line explanations under controls (`.m`). Never for prose or labels.
- Scale: 11 / 12 / 13 / 14 / 15 / 17 / 20 / 26 / 58 px. Headings in panels: 13px bold over a 2px ink rule.

## Layout

- 52px ink top bar: wordmark (goes Home), four jobs with icons (Drive, Build, Prototype, Compare), then Controls and the game button (the open game's name and, when one is open, the save's name; opens the Library).
- Home is a hub of six illustrated cards (Drive, Build, bring in CAD, test a mechanism, Compare, full match) plus the lesson card. Each card is a drawing, a title and one short line.
- Left: status line (state dot, mode and driver pills, season badge with an info tip), scoreboard (blue | clock | red), view toolbar, field stage with the assist HUD in its top-left corner, transport, key caps (two lines reserved).
- Right inspector (440–520px, 2px ink left rule; Compare widens to 620px, and an open result takes the full page, 1080px at most, until Back to field): sticky full-width sub-tabs for the job, then the page. Below 900px the shell stacks and the page scrolls; the field keeps a fixed share of the width.
- Everything in the inspector sits inside its 16px margins. Loose buttons keep their natural width; side-by-side buttons sit in a wrapping row with an 8px gap.
- Spacing on a 4px grid. Radii: 3px controls, 4px stage and scoreboard, 6px cards and dialogs, 7px chips, 12px bumper band.

## Signature: the bumper band

The selected robot's band is a full-width alliance-colored block with its slot id in 58px condensed numerals, a name, and a monospace spec line (`HOLONOMIC · 125 LB · 29×29 IN`). It counts unapplied changes. Robot slots above it are bumper chips.

## Controls

- Every setting is a spec row: label and an info tip at left; slider with a value readout, or a number box with its unit, at right. The tip holds the plain hint and what the number means ("crosses the 54 ft field in 3.9 s"); the row itself stays short.
- Changed values get the highlighter, a tick on the slider at the old value, and "was X" leading the explanation line.
- Imperial is the default display; a toggle under the bumper band switches to metric. The sim stores SI.
- Robot systems are a 3×2 tab grid (system, then the fitted part's short name in mono, plus the highlighter dot when edited). Arrow keys move between tabs.
- Dropdowns are `web/Select.tsx` (Radix Select, styled here), never native `<select>`: a field-like trigger with a chevron, a sheet menu with an ink highlight and a check on the current choice. Inside a modal dialog the menu renders in the dialog.
- Results lead with a chart: blue against red bars for points by phase, one bar per robot for direct points, A against B bars for a comparison. The full numbers-by-robot table (rows are metrics, columns are robots with alliance-colored headers, tabular numerals) opens in a sheet.
- Driver assists are switches: Auto aim (robots with a shooter) and Auto align (robots with a placing arm). Both default on, show over the field and in Setup for the driven robot, and are saved per robot from the Shooter and Arm tabs.
- Explanations live in info tips (`Tip` in `web/ui.tsx`), opened on hover or focus. An open tip floats above everything at fixed coordinates, so a scrolling panel never clips it.
- Questions are in-app confirmation sheets (`ask` in `web/confirm.tsx`), never `window.confirm`, which the desktop WebView can answer "no" without showing. Destructive answers are red.
- **Games and saves.** A game is a field, its pieces and its rules; a save is your robots, auto paths and setup for one game. The Library shows game cards (the practice field included) with the selected game's saves under it, a Continue strip for the quick save, and Add a game / Import or export in sheets. Game rules (formerly Edit season) is its second tab. The words "season" and "project" stay out of the interface.
- Robot edits stay pending across the Build tabs (the Robot tab carries a highlighter dot); leaving Build, switching robots or applying anything else asks first. Secondary tools (seed, field state, referee tools, rule coverage, calibration, saved experiments, event log) live in sheets (`Modal`), one click from where they are needed.
- Compare starts a four-step wizard: kind (picture cards), what changes, seeds and question, check and run. Each step blocks only on its own problems.

## Motion

160ms `cubic-bezier(0.2, 0.8, 0.2, 1)` for state changes. The highlighter sweeps in left to right (clip-path, 220ms) when a value changes. Nothing loops. `prefers-reduced-motion` removes all transitions.

## Don't

- No grid on the field, no gradients, glows, glass, or shadows on cards.
- No uppercase tracked labels except the monospace bumper spec line and status tags.
- No unicode or emoji icons: mechanism glyphs are authored SVG in `web/Glyph.tsx`, one stroke weight.
- No modals for picking parts: the library opens inside the inspector. Sheets are for tools and long reference lists, never for the main task of a page.
- No native `<select>`; no full-width buttons except menu rows.

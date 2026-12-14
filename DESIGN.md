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
| `--line` | `#D9D9D2` | 1px row hairlines, slider track |
| `--muted` | `#5C5D58` | Hints, explanation lines (≥ 6:1 on sheet) |
| `--blue` / `--red` | `#1F5FB5` / `#C8232A` | Alliance only: score blocks, bumper band, chips, field robots |
| `--blue-tint` / `--red-tint` | `#D6E1F2` / `#F4D6D7` | Unselected bumper chips, with `--blue-ink` / `--red-ink` text |
| `--carpet` | `#2E312E` | Field stage (2D and 3D floor) |
| `--hl` | `#F5D63D` | Highlighter: changed values, edited-system dot, game pieces |
| `--warn*`, `--ok*`, `--err*` | | Review notes, success notices, errors |

Red and blue never mean warning or error. Warnings use amber on cream.

## Type

- **Archivo** (variable, `wdth` 62–125, `wght` 400–900), self-hosted in `web/fonts/`. UI at 100% width. Bumper numerals (`.n`) at 62% width, weight 900. Wordmark at 75%/800.
- **Martian Mono** (87.5% width) only for measured values, units, key hints and the one-line explanations under controls (`.m`). Never for prose or labels.
- Scale: 11 / 12 / 13 / 14 / 15 / 17 / 20 / 26 / 58 px. Headings in panels: 13px bold over a 2px ink rule.

## Layout

- 52px ink top bar: wordmark, three jobs (Drive, Build robot, Compare), then Controls, Help and the project button (opens Projects and Seasons).
- Left: status line, scoreboard (blue | clock | red), view toolbar, field stage, transport, one-line key hints.
- Right inspector (380–480px, 2px ink left rule): sub-tabs for the job, then the page.
- Spacing on a 4px grid. Radii: 3px controls, 4px stage and scoreboard, 7px chips, 12px bumper band.

## Signature: the bumper band

The selected robot's band is a full-width alliance-colored block with its slot id in 58px condensed numerals, a name, and a monospace spec line (`HOLONOMIC · 125 LB · 29×29 IN`). It counts unapplied changes. Robot slots above it are bumper chips.

## Controls

- Every setting is a spec row: label + plain hint at left; slider with a value readout, or a number box with its unit, at right; one monospace line below saying what the number means ("crosses the 54 ft field in 3.9 s"). That line never wraps.
- Changed values get the highlighter, a tick on the slider at the old value, and "was X" leading the explanation line.
- Imperial is the default display; a footer toggle switches to metric. The sim stores SI.
- Assists are not options: shooters auto-aim. There is no toggle.

## Motion

160ms `cubic-bezier(0.2, 0.8, 0.2, 1)` for state changes. The highlighter sweeps in left to right (clip-path, 220ms) when a value changes. Nothing loops. `prefers-reduced-motion` removes all transitions.

## Don't

- No grid on the field, no gradients, glows, glass, or shadows on cards.
- No uppercase tracked labels except the monospace bumper spec line and status tags.
- No unicode or emoji icons: mechanism glyphs are authored SVG in `web/Glyph.tsx`, one stroke weight.
- No modals for picking parts: the library opens inside the inspector.

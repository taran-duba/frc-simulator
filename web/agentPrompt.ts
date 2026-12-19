// The text people paste into their own coding agent to author a season from the official files.
import instructions from "../kit/AGENT_PROMPT.md?raw";

export const agentPrompt = `Build a game ("season") for Fieldlab FRC, a local FRC robot simulator.

You have been given:
- KIT_ROOT: the "Fieldlab season kit" folder. It holds the frc-sim CLI (frc-sim.exe on Windows), the STEP converter, kit/ (season.schema.json, MECHANICS.md, this prompt) and seasons/ (example seasons). Treat it as read-only. Paths below such as kit/... and seasons/... are inside KIT_ROOT.
- The official field CAD (.step), the game manual with every team update, and the WPILib AprilTag layout (.json) for this game. If any of these is missing, ask for it; do not download or invent a substitute.

Work in a new empty folder outside KIT_ROOT; work/ and export/ below are inside it. Start with "$KIT_ROOT/frc-sim" --help.

Deliverable: do not install into the app. When the package validates, copy the import-season output folder (season.json, apriltags.json, assets/, manifest.json, validation.json) to export/<id>@<revision>/ and zip that folder as export/<id>@<revision>.zip with the folder at the top of the zip. Fieldlab installs either one from "Add a game". Put the manual audit, review summary and human review checklist in export/ beside them, not inside the package folder. Finish by telling me the export paths.

Instructions:

${instructions}`;

# Fieldlab FRC
## Users and task
YETI Robotics students and mentors need to learn an unfamiliar season, drive a simulated robot, and compare scoring throughput after changing one robot setting. The first use may be offline on kickoff day. Make the effect of the change legible alongside assumptions and uncertainty.

Design students also need to know whether a mechanism works before they cut it. They bring the robot they are drawing (Onshape, SolidWorks or STEP), drive it, and test one mechanism at a time with game pieces and wheels that squash. They compare designs; they do not get a promise about the real robot.
## Platform
Web UI inside a local Tauri desktop app, macOS first. The Rust core owns all state: Rapier for rigid bodies, one soft-body solver for what deforms. A field and one contextual inspector share a laptop display. Keep the import and autonomous tools reachable. No accounts and no team ranking predictions. The app works offline; importing from Onshape is the only feature that needs a network, and it uses the team's own key.
## What we leave to other tools
Robot code. MapleSim answers "does our code work" and AdvantageScope shows what it did. Fieldlab does not generate, edit, tune, run or deploy robot code.

# Local development build
FIRST owns the game materials. This source tree and bundle exclude downloaded FIRST and WPILib fixtures. Local imports are for review. Check rights before redistributing any derived materials.
The native conversion helper includes CPython (PSF), cadquery-ocp-novtk and proxy 7.9.3.1.1 (Apache 2.0 wrapper), Open CASCADE Technology (LGPL 2.1 with OCCT exception), and the PyInstaller bootloader (GPL with distribution exception). See tools/requirements.txt and tools/bundle.sh for local rebuild. Source projects include https://github.com/CadQuery/OCP and https://github.com/Open-Cascade-SAS/OCCT.
Rapier 3D uses Apache 2.0. Tauri uses Apache 2.0 or MIT. React, Radix UI, Three.js and Vite use MIT. Exact dependency graphs are in Cargo.lock and package-lock.json. A complete third-party license, corresponding source and redistribution review is pending. Do not publish this development artifact.

The converter's trim recovery also uses Shapely (BSD 3-Clause), GEOS (LGPL 2.1) and NumPy (BSD 3-Clause and bundled component notices). Check the exact wheel license files before distribution.

The interface bundles the Archivo (Omnibus-Type) and Martian Mono (Evil Martians) typefaces, both under the SIL Open Font License 1.1, as latin-subset WOFF2 files in web/fonts. Mechanism entries in web/mechanisms.json were researched from the sources cited in each entry (team technical binders, vendor specifications, game manuals and Chief Delphi threads) and the frc-meta-lab knowledge base; famous-robot presets cite each team's published description.

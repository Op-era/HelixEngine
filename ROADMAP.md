# HelixEngine roadmap

Milestones are ordered. Later milestones depend on the DNA, region, and storage contracts from A. This file does not expand the scope of the current pull request.

## A. Foundation

Done. The Godot 4.4+ GDExtension loads, the DNA and region schema, chunked heat sim, plant genome API, cargo tests, and headless Godot proof all pass.

## B. Plant genome growth

Done. A seed grows from soil hardness, mud, swamp or dry ground, wind, rain, snow, and storms, including roots, leaning, and toppling. Growth is species biology: thermal-time phenology, photosynthesis and transpiration, phyllotaxis, apical dominance, leaf area, allometry, reproduction, and senescence. Presets: upland cotton, Douglas-fir, and switchgrass.

## C. Structural fracture

Done. Grain-aware voxel bonds break under an approximate load path, unsupported clusters become Jolt rigid-body debris that keep their DNA and stay in the heat sim, and plants that snap or topple use the same detach path.

## D. Material DNA editor

Done. A Godot editor plugin authors `HelixMaterial` resources visually: SI fields, temperature bands, baked 1 K curves, handbook range warnings, consistency checks, derived diffusivity / sound speed / melt energy, and live drop, cantilever, ignition, and quench benches that run the Rust sim.

## E. Compartment fire

### E1. Ignition and compartment fire core

Done when: piloted ignition matches cone-calorimeter times for softwood, red oak, and PMMA within 25% from temperature-dependent properties rather than a species fudge; air voxels carry O2, N2, CO2, CO, water vapor, fuel vapor, and soot only where the gas differs from ambient; combustion is limited by oxygen and Huggett's 13.1 MJ/kg; flaming stops near 14% O2 while smoldering continues; a sealed room can go fuel-rich; opening a door can backdraft; a hot upper layer can flash over near 500-600 °C or 20 kW/m² at the floor; water, CO2, dry chemical, and foam extinguish by different mechanisms; and water on hot oil spreads the fire while foam reduces it.

### E2. Smoke, leaks, and flowing water

Done when: smoke is rendered as a volumetric medium with visibility and incandescence, gas leaks and BLEVE can fail pressure vessels, water flows, pools, and soaks in, and a hose applies reaction force.

This pull request implements that list: Mulholland soot extinction in a FogVolume, blackbody emission, propane and methane leaks with NFPA 497 limits, a propane-cylinder BLEVE on the steel DNA curve and CCPS fireball, sparse flowing water, and a hose whose reaction is checked against IFSTA.

## F. Atmosphere and weather

Done when: steam, smoke, and humid air are gas voxels rendered as volumetric fog or clouds, with buoyant rise, adiabatic cooling, dew-point condensation, precipitation, pressure-driven wind, fire convection and pyrocumulus, weather inputs for plant growth, and thunderstorms whose mixed-phase graupel and ice collisions near -10 to -20 °C separate charge until the field breaks down, a stepped leader reaches ground along the field and toward tall or conductive targets, the strike deposits energy that can flame-ignite voxels or leave a smoldering holdover fire, thunder arrives later at the speed of sound, and pyrocumulus can produce lightning.

## G. Electricity and magnetism

Done when: current flows through voxel conductors with Joule heating and temperature-dependent resistance, wiring overload and shorts can ignite insulation, arcs form when dielectric strength is exceeded, lightning follows conductive paths and grounding, and ferromagnets lose magnetization above the Curie temperature.

## H. Aging and decay

Done when: wood decays when moisture stays above about 20% with temperature-dependent mass and strength loss and nutrient return to soil, metals corrode with humidity and salt, materials creep and fatigue, freeze-thaw cracks them, erosion and mudslides move soil, friction depends on wet or icy surfaces, and creaking warns before failure.

## I. Voxel characters

Done when: bone, flesh, hair, and blood use the rigid, soft, strand, and fluid behavior classes on the existing DNA and region fields.

## J. Mesh-to-DNA voxelizer

Done when: an imported mesh is solid-filled, every interior voxel receives DNA and a tissue region, characters get procedural internal anatomy, and cuts open soft tissue, expose bone, and bleed.

## K. LOD

Done when: voxel worlds and characters can drop to coarser chunk and far-field representations without changing the simulation grid contract.

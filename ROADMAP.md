# HelixEngine roadmap

Milestones are ordered. Later milestones depend on the DNA, region, and storage contracts from A. This file does not expand the scope of the current pull request.

## A. Foundation

Done. The Godot 4.4+ GDExtension loads, the DNA and region schema, chunked heat sim, plant genome API, cargo tests, and headless Godot proof all pass.

## B. Plant genome growth

Done. A seed grows from soil hardness, mud, swamp or dry ground, wind, rain, snow, and storms, including roots, leaning, and toppling. Growth is species biology: thermal-time phenology, photosynthesis and transpiration, phyllotaxis, apical dominance, leaf area, allometry, reproduction, and senescence. Presets: upland cotton, Douglas-fir, and switchgrass.

## C. Structural fracture

Done. Grain-aware voxel bonds break under an approximate load path, unsupported clusters become Jolt rigid-body debris that keep their DNA and stay in the heat sim, and plants that snap or topple use the same detach path.

## D. Atmosphere and weather

Done when: steam, smoke, and humid air are gas voxels rendered as volumetric fog or clouds, with buoyant rise, adiabatic cooling, dew-point condensation, precipitation, pressure-driven wind, fire convection and pyrocumulus, weather inputs for plant growth, and thunderstorms whose mixed-phase graupel and ice collisions near -10 to -20 °C separate charge until the field breaks down, a stepped leader reaches ground along the field and toward tall or conductive targets, the strike deposits energy that can flame-ignite voxels or leave a smoldering holdover fire, thunder arrives later at the speed of sound, and pyrocumulus can produce lightning.

## E. Voxel characters

Done when: bone, flesh, hair, and blood use the rigid, soft, strand, and fluid behavior classes on the existing DNA and region fields.

## F. Mesh-to-DNA voxelizer

Done when: an imported mesh is solid-filled, every interior voxel receives DNA and a tissue region, characters get procedural internal anatomy, and cuts open soft tissue, expose bone, and bleed.

## G. LOD

Done when: voxel worlds and characters can drop to coarser chunk and far-field representations without changing the simulation grid contract.

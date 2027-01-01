# HelixEngine roadmap

Milestones are ordered. Later milestones depend on the DNA, region, and storage contracts from A. This file does not expand the scope of the current pull request.

## A. Foundation

Done. The Godot 4.4+ GDExtension loads, the DNA and region schema, chunked heat sim, plant genome API, cargo tests, and headless Godot proof all pass.

## B. Plant genome growth

Done. A seed grows from soil hardness, mud, swamp or dry ground, wind, rain, snow, and storms, including roots, leaning, and toppling. Growth is species biology: thermal-time phenology, photosynthesis and transpiration, phyllotaxis, apical dominance, leaf area, allometry, reproduction, and senescence. Presets: upland cotton, Douglas-fir, and switchgrass.

## C. Structural fracture

Done. Grain-aware voxel bonds break under an approximate load path, unsupported clusters become Jolt rigid-body debris that keep their DNA and stay in the heat sim, and plants that snap or topple use the same detach path.

## D. Material DNA editor

Done when: a Godot editor plugin authors material resources visually, including stress-strain and temperature curves, thermal bands, phase, combustion, fuel geometry, moisture, thermal, electrical, and magnetic properties, and behavior class, with SI units, physical-consistency checks, handbook presets, and a live heat, load, quench, and ignition bench.

## E. Compartment fire

Done when: combustion consumes oxygen in air voxels, burning becomes ventilation-limited, smoldering and backdraft occur, a hot smoke layer can flash over near 500-600 °C and about 20 kW/m² at the floor, radiation is a first-class heat mode, smoke carries soot, CO, and visibility, incandescence follows blackbody color, fuel-specific chemistry covers grease-water eruption and metal fires worsened by water, gas leaks and BLEVE can fail pressure vessels, water flows, pools, and soaks in, and a hose applies reaction force.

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

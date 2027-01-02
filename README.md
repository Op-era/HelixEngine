# HelixEngine

HelixEngine is a Rust GDExtension for Godot 4.4 and later. It adds a game-agnostic procedural voxel layer: every filled voxel carries DNA that says what it is made of and how it should behave. The first consumer is the voxel firefighter game Controlled Burn, but nothing in this addon depends on that game.

This repository used to be a standalone Rust/`wgpu` sketch with its own window, renderer, and input loop. That code is gone. Godot owns rendering, input, the scene tree, and Jolt rigid bodies. HelixEngine owns DNA, packed voxels, heat, plant growth, and structural fracture.

## Architecture

```
crates/helix_core     pure Rust: materials, DNA, chunks, heat, bonds, weather, plants, fracture
crates/helix_gdext    godot-rust (gdext) classes HelixVoxelGrid, HelixMaterial, HelixMaterialLibrary, HelixPlantGenome, and HelixPlant
addons/helix_engine   drop-in Godot addon (.gdextension, staged libraries, material resources, editor plugin)
demo/                 small Godot project that loads the addon
```

`helix_core` has no Godot dependency. `cargo test -p helix_core` runs the numeric checks without the editor.

The simulation grid does not build meshes. Meshing and LOD read a separate `VoxelView`: material and occupancy only. A later chunk-LOD or far-field pass can downsample that view without changing heat storage, sleep state, or DNA layout. `LodRequest` and `lod_cell_size` mark that boundary. This milestone does not emit geometry.

### DNA extension points

Two storage choices keep later systems from reshaping every chunk:

1. **Common SoA plus optional channels.** Each 16³ chunk stores the fields every voxel needs: material, region, temperature, moisture, fuel, density, strength, grain, char, and flags. Class-specific state (rigid crack, soft strain, strand tangent, granular packing, fluid fill and velocity) lives in `ExtraChannels`. A channel is allocated for a chunk only when a voxel writes it. Adding a field does not add a column to every chunk.
2. **Region / tissue id per voxel.** `RegionId` is independent of material and behavior class. World fills use `bulk` (1). Reserved ids are `skin` 10, `fat` 11, `muscle` 12, `organ` 13, `bone` 14, `blood` 15, and `hair` 16. A later mesh voxelizer can solid-fill an imported mesh and write these ids, including procedural internal anatomy, without a storage migration.

Behavior class is on the material: `rigid`, `soft`, `strand`, `granular`, `fluid`. Current world materials use `rigid`, except soil, which is `granular`. Mechanical fields sit beside the thermal ones: Young's modulus, yield strength, fracture strength, and damping. Character solvers are not in this milestone.

## DNA model

A voxel's DNA is:

- material id and behavior class
- region / tissue id
- temperature (K)
- moisture (kg water / kg dry solid)
- fuel mass (kg)
- density (kg/m³)
- strength multiplier
- grain as a unit vector
- char fraction and burning flag
- phase (`solid`, `liquid`, `vapor`), liquid fraction, vapor fraction, and reaction progress

`generate_dna` varies moisture, density, strength, and grain from seeded noise inside the material ranges. Grain tilt is at most 0.35 rad from the base axis, default +X. Regenerating DNA keeps an existing region id.

### Thermal response

Every material uses one phase-change stepper. The material DNA selects the reaction:

| Material | Reaction | Phase change |
| --- | --- | --- |
| softwood, hardwood | pyrolysis and char | none |
| gypsum | dehydration near 125 °C | none |
| glass | softening | stiffness falls above about 550 °C |
| concrete | spalling flag above 300 °C | none |
| steel | melting | melt 1750 K, latent heat 272 kJ/kg |
| aluminum | melting | melt 933 K, latent heat 397 kJ/kg |
| water | freeze, boil, condense | 273.15 K and 334 kJ/kg; 373.15 K and 2.26 MJ/kg |

A fully melted solid, and liquid or vapor water, report behavior class `fluid`. That is state only. There is no fluid or vapor transport in this milestone. Moisture inside other materials uses the same water cycle: it can freeze, thaw, boil, and condense, and the latent heat is kept in the energy balance.

Steel strength and stiffness follow EN 1993-1-2 Table 3.1. At 600 °C the yield-strength factor is 0.47 and the modulus factor is 0.31. Intermediate temperatures are linear interpolations.

Ignition is driven by a thin surface stack on a heated face, not by the lumped voxel temperature. The stack absorbs `α q` with `α` equal to the surface emissivity, loses heat by free convection and gray-body radiation, and conducts inward. Wood conductivity and heat capacity follow the Wood Handbook temperature laws. The former 2.6 multiplier on room-temperature `k ρ c` was applied to both `k` and `c`, so thermal inertia rose by 6.76 and ignition ran about twice as long as the cone data. That multiplier is gone.

Bond strength between two face neighbors depends on the angle between the bond axis and each voxel's grain. The interpolation is Hankinson's formula:

```
N = P * Q / (P * sin²(theta) + Q * cos²(theta))
```

`P` is strength along the grain, `Q` is strength across the grain. The weaker of the two voxels limits the bond. The beam test applies an axial load to a two-voxel-wide bar and reads the failure load from the bond stresses. It does not divide the two table strengths.

## Units

| Quantity | Unit |
| --- | --- |
| Length, voxel size | m (default 0.25) |
| Time | s (default step 20 Hz) |
| Temperature | K |
| Density | kg/m³ |
| Specific heat | J/(kg·K) |
| Thermal conductivity | W/(m·K) |
| Heat of combustion | J/kg |
| Moisture | kg water / kg dry solid |
| Strength, modulus | Pa |
| Heat flux | W/m² |
| Wind | m/s, +X east |

Latent heat of vaporization is 2.26 MJ/kg. While moisture remains, temperature does not rise past 373.15 K.

## Materials

Thermal values are room-temperature engineering values. Mechanical wood values are clear-wood averages at 12% moisture content. Where a source gives a range, the table uses one representative value inside that range and says so.

| Material | Class | Density | Specific heat | Conductivity | Ignition | Heat of combustion | Moisture capacity | Bond along / across | Young's modulus |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| softwood | rigid | 510 | 1380 | 0.12 | 573.15 K | 17.5e6 | 0.30 | 50.0e6 / 6.0e6 | 13.6e9 |
| hardwood | rigid | 720 | 1255 | 0.16 | 623.15 K | 17.5e6 | 0.30 | 51.3e6 / 7.4e6 | 12.3e9 |
| gypsum | rigid | 800 | 1062 | 0.17 | noncombustible | 0 | 0.05 | 2.4e6 / 2.4e6 | 2.1e9 |
| glass | rigid | 2500 | 750 | 1.4 | noncombustible | 0 | 0 | 33e6 / 33e6 | 70e9 |
| soil | granular | 2050 | 1840 | 0.52 | noncombustible | 0 | 0.25 | 5.0e4 / 5.0e4 | 50e6 |
| stone | rigid | 2630 | 775 | 2.79 | noncombustible | 0 | 0.01 | 4.8e6 / 4.8e6 | 50e9 |

Sources:

- Softwood and hardwood density, specific heat, and conductivity: Bergman, Lavine, Incropera, DeWitt, *Fundamentals of Heat and Mass Transfer*, Table A.3, softwoods (fir, pine) and hardwoods (oak, maple) at 300 K.
- Gypsum density and conductivity: same table, "gypsum or plaster board", 800 kg/m³ and 0.17 W/(m·K). Specific heat 1062 J/(kg·K) at 20 °C, unconditioned gypsum wallboard: FSRI Materials and Products Database, https://materials.fsri.org/materialdetail/gypsum-wallboard
- Glass: Incropera Table A.3, plate glass (soda lime) at 300 K, 2500 kg/m³, 1.4 W/(m·K), 750 J/(kg·K).
- Soil and stone: Incropera Table A.3, soil and Barre granite at 300 K.
- Wood moisture capacity 0.30: USDA Forest Products Laboratory, *Wood Handbook*, FPL-GTR-282 (2021), chapter 4, fiber saturation averages about 30% moisture content. https://research.fs.usda.gov/treesearch/62200
- Softwood ignition 623.15 K: Janssens, Fire Safety Science 7, Douglas-fir piloted ignition 349–369 °C.
- Hardwood ignition 623.15 K: Brandforsk review of timber fire safety, critical surface temperature for piloted ignition often cited near 350 °C. https://www.brandforsk.se/wp-content/uploads/2023/11/brandforsk-Timber-buildings_Update_report-4.pdf
- Wood heat of combustion 17.5 MJ/kg: SFPE / Babrauskas net heat of combustion for wood, about 17.5 MJ/kg.
- Softwood bonds and modulus: *Wood Handbook* Table 5-3a, Douglas-fir, 12% MC: compression parallel 50,000 kPa, compression perpendicular 6,000 kPa, modulus of elasticity 13,600 MPa. https://research.fs.usda.gov/download/treesearch/62244
- Hardwood bonds and modulus: same table, white oak, 12% MC: compression parallel 51,300 kPa, compression perpendicular 7,400 kPa, modulus of elasticity 12,300 MPa.
- Gypsum bond: Gypsum Association GA-235, typical compressive strength of 1/2 in regular board 2400 kPa.
- Gypsum modulus: Cramer, Friday, White, Sriprutkiat, "Mechanical Properties of Gypsum Board at Elevated Temperatures", ambient apparent MOE 1.7–2.5 GPa. The table uses 2.1 GPa. https://www.fpl.fs.usda.gov/documnts/pdf2003/crame03a.pdf
- Glass strength and modulus: Ashby, *Materials Selection in Mechanical Design*, soda-lime tensile strength 31–35 MPa and Young's modulus 68–72 GPa. The table uses 33 MPa and 70 GPa.
- Stone tensile bond: Engineering ToolBox, granite tension 4.8 MPa. https://www.engineeringtoolbox.com/compression-tension-strength-d_1352.html
- Stone modulus: Dyno Nobel rock table, granite Young's modulus 25–70 GPa. The table uses 50 GPa. https://www.engineersedge.com/civil_engineering/rock_engineering_properties_16321.htm
- Soil modulus: Billen, UC Davis GEL 56, soils typically 10–200 MPa. The table uses 50 MPa.
- Soil bond 50 kPa and moisture capacity 0.25 are representative packed-loam storage values, not universal soil constants.
- Water latent heat 2.26 MJ/kg: Engineering ToolBox, 2256 kJ/kg at 100 °C. https://www.engineeringtoolbox.com/fluids-evaporation-latent-heat-d_147.html

Yield and fracture strengths currently follow the bond strengths. Damping ratios are small representative values for a later mechanical solver: wood 0.03, gypsum 0.04, glass 0.01, soil 0.15, stone 0.02.

## Heat step

Each step, default 1/20 s:

1. Conducts heat with `Q = k * A / dx * dT * dt`, harmonic-mean conductivity, contact area `dx²`.
2. Advects heat with the coarse wind field. Wind cells are 4 voxels on a side. Gusts are seeded noise. Solid coupling is `0.02 * 1.2 * 1005 * speed`, so a 5 m/s wind moves heat without swamping conduction.
3. Runs the shared phase stepper for melting, freezing, boiling, and condensation, including moisture inside other materials.
4. Ignites a combustible voxel when its heated surface is dry enough (moisture ≤ 0.02) and at or above its ignition temperature.
5. Burns fuel at 0.002 kg/s on a 0.25 m voxel, scaled by volume, deposits 35% of the heat of combustion back into the voxel, raises char fraction, and stops at burnout.
6. Sleeps a chunk when every occupied voxel is within 0.25 K of ambient, nothing is burning, and the chunk is not receiving face heat.

Chunks are updated in parallel with Rayon. Each chunk reads the previous step, so neighbor boundaries stay consistent.

Energy conservation and heat flowing from hot to cold are enforced invariants. Conduction and wind exchange move heat from the hotter voxel to the colder one, and a closed box keeps its thermal energy, including latent heat, within the tested tolerance.

## Plant growth

`HelixPlantGenome.from_species` loads a species biology table. Growth is not a generic L-system. Each daily step reads soil hardness, moisture, saturation/mud, soil temperature, frozen state, sky exposure, air temperature, precipitation, and the existing wind field. A weather regime (`calm`, `windy`, `rainy`, `snowy`, `stormy`, `dry`) sets those drivers.

Phenology advances on growing degree days with a species base temperature. Carbon comes from light-use efficiency times intercepted PAR, limited by soil water and transpiration. Architecture follows the species: cotton spiral nodes and fruiting branches, Douglas-fir whorls and a dominant leader, switchgrass distichous tillers. Plants are voxels of `green_wood`, `leaf`, `root`, and `fruit`, so heat, fire, and grain-aware bonds still apply.

| Species | Biology used |
| --- | --- |
| Upland cotton, *Gossypium hirsutum* | Base 15.6 °C. Square, flower, and open boll from University of Georgia Extension DD-60s (Ritchie et al. 2004, CAES C1244), converted by 5/9 |
| Douglas-fir, *Pseudotsuga menziesii* | Height grows over time from thermal time, water, and light. Validated against King 1966 site index 110. Larsen and Hann 1987 is only a diameter cross-check |
| Switchgrass, *Panicum virgatum* | Warm-season grass, base 10 °C, distichous tillers, high root:shoot |

Anchorage uses root mass and soil shear. Saturated mud is much weaker. Wind drag is `0.5 rho Cd A v^2` and produces a turning moment at the base. If the moment exceeds anchorage the plant topples; if stem stress exceeds the green-wood bending strength the stem snaps. Snow adds mass on the canopy.

Growth uses a daily step. `fast_forward_years` can run many years for level generation and is deterministic for a given seed.

Op-era/Cognition was searched on every branch, tag, commit, and path, including scripts, scenes, prefabs, and addons, for cotton, boll, plant, grow, growth, seed, germin, crop, GDD, and degree. The repository has only `main`, two commits, and no cotton growth system. Nothing from it was reused.

| Gene | Meaning |
| --- | --- |
| `root_depth_vs_hardness` | How strongly hard soil limits root depth |
| `anchor_vs_moisture` | How strongly wet mud reduces anchorage and invites uprooting or toppling |
| `wind_response` | How strongly wind loads the plant |
| `water_min`, `water_max` | Water-availability tolerance, 0..1 |
| `temperature_min_k`, `temperature_max_k` | Temperature tolerance |

## Structural fracture

Load flows through the voxel bond network with a cheap two-pass solver, not a full finite-element model. After each change the solver flood-fills support from ground and anchored voxels, then estimates bond stress by accumulating gravity and applied loads toward those supports. Vertical bonds carry axial load. Horizontal bonds carry a cantilever moment from downstream weight. A bond breaks when that stress exceeds its DNA capacity.

The approximation leaves out shear, torsion, plate action, stiffness-weighted load sharing, connection slip, and large-deflection effects. A redundant frame shares load by neighbour count. Progressive collapse is resolved over a few cascade passes.

Bond capacity starts from Hankinson grain interpolation, then scales by the voxel strength multiplier, temperature retention (EN 1993-1-2 for steel), moisture, remaining uncharred section, and phase. Melted material has no strength. The charred layer of wood has zero strength. Softwood chars at 0.65 mm/min under standard fire exposure (EN 1995-1-2), so 30 minutes gives 19.5 mm.

Unsupported clusters, and clusters whose support bonds fail, detach. Clusters of at least 3 voxels become debris. Smaller fragments are culled. Debris mass is the sum of voxel DNA density times volume. Centre of mass and inertia come from the voxels. Collision uses box decomposition, never a triangle mesh. Fast or small pieces enable CCD. Debris keeps its DNA and stays in the heat and fire step. Plants that snap or topple detach through the same path.

Douglas-fir height still comes from the daily increment `A * vigor / (1 + (age/tau)^p)`. The fitted values are `A = 0.72 m/yr`, `tau = 47.2 yr`, `p = 3.04`. Height is not read from the King table.

The demo enables Jolt, 60 Hz physics, and physics interpolation. A wooden post-and-beam frame chars through and the beam falls. A steel cantilever is heated to 873 K and fails under its tip load.

## Add the addon to a Godot project

1. Install Rust 1.94 or newer.
2. From this repository, run `bash scripts/build_addon.sh release` (or `debug`).
3. Copy `addons/helix_engine` into the Godot project so the path is `res://addons/helix_engine/helix_engine.gdextension`.
4. Open the project once, or add that path to `.godot/extension_list.cfg`.
5. Enable the HelixEngine plugin in Project Settings if you want the Material DNA dock.
6. Use `HelixVoxelGrid`, `HelixMaterial`, `HelixMaterialLibrary`, `HelixPlantGenome`, and `HelixPlant` from GDScript.

The checked-in `.gdextension` targets Godot 4.4 API compatibility, so the same library loads on 4.4 and later, including the 4.8 editor used for the proof run.

### GDScript surface

`HelixVoxelGrid`: `configure`, `set_material`, `get_material`, `set_region`, `get_region`, `generate_dna`, `sample_dna`, `set_temperature`, `get_temperature`, `set_moisture`, `set_soil`, `add_face_heat`, `clear_face_heat`, `set_wind`, `step`, `step_seconds`, `get_time`, `burning_count`, `max_temperature`, `set_combustion_enabled`, `set_weather`, `set_weather_temperature`, `plant_seed`, `step_growth_days`, `fast_forward_years`, `plant_count`, `plant_state`, `sample_plant_environment`, `occupied_bounds`, `anchor_voxel`, `set_fracture_enabled`, `set_gravity_enabled`, `add_load`, `clear_loads`, `clear_voxel`, `apply_standard_fire`, `apply_standard_fire_at`, `char_depth`, `step_fracture`, `debris_count`, `debris_state`, `cantilever_failure_load`, `cantilever_section_capacity`, `set_gas_enabled`, `refresh_compartment`, `open_opening`, `ignite`, `apply_agent`, `sample_gas`, `compartment_state`, `heat_release_w`, `start_leak`, `try_ignite_cloud`, `place_propane_tank`, `bleve_state`, `add_water`, `water_state`, `apply_hose`, `hose_state`, `mesh_chunk`, `soot_volume`, `ground_marks`, `blackbody_rgb`, `smoke_visibility_m`.

`HelixMaterial`: `register`, `to_tres_text`, `from_tres_text`, `bake_curves_from_samples`, `warnings`, `derived`. Every sim property is an exported SI field, including emissivity, latent moisture heat, fuel geometry, mechanical limits, fracture toughness, ductility class, grain anisotropy, thermal expansion, rate limits, phase temperatures, electrical and magnetic data, ordered temperature bands, and optional 1 K strength/stiffness curves.

`HelixMaterialLibrary`: `load_tres`, `load_preset`, `preset_names`, `tres_for`, `warnings_for`, `derived_for`, `run_drop`, `run_cantilever`, `run_ignition`, `run_quench`, `run_melt`.

`HelixPlantGenome`: `from_species`, `species`, `set_genes`, `environment_stress`.

`HelixPlant`: `plant_seed`, `get_id`, `state`.

Face index: 0 = -X, 1 = +X, 2 = -Y, 3 = +Y, 4 = -Z, 5 = +Z.

## Tests

```bash
cargo test -p helix_core --tests -- --nocapture
bash scripts/build_addon.sh debug
godot --headless --path demo --script res://proof.gd
godot --headless --path demo --script res://headless_test.gd
godot --headless --path demo --script res://fracture.gd
godot --headless --path demo --script res://authoring.gd
godot --headless --path demo --script res://demo_run.gd
godot --headless --path demo --quit-after 3
```

Tolerances chosen for this milestone:

- Conduction within 5% of the analytic 1D solution, measured as absolute error divided by the hot-cold span.
- Closed-box energy within 1%, no combustion, temperatures below boiling.
- Wind margin reported as measured. The test requires downwind to be hotter than upwind by more than 0.25 K.

Measured on the development VM:

| Check | Result |
| --- | --- |
| Dry softwood, 25 kW/m² | 135.400 s; lossless thick prediction 21.634 s; Janssens Douglas fir 70–76 s; band 40–140 s |
| Dry softwood, 50 kW/m² | 22.200 s; prediction 5.408 s; Babrauskas particle board 30.4 s; band 15–50 s |
| Dry softwood, 100 kW/m² | 5.400 s; prediction 1.352 s; Babrauskas 8.5 s; band 5–15 s |
| Wet softwood, moisture 0.30, same heat and dry ignition time | did not ignite at 25, 50, or 100 kW/m² |
| 1 m softwood bar, ends pinned at 373.15 K and 293.15 K, 80000 s | max relative error 0.00157 |
| West wind 5 m/s for 2 s | upwind 293.1528 K, downwind 293.8466 K, margin 0.6938 K |
| Softwood axial bar, load solved on the bonds | along 250000 N / 50.0 MPa, across 30000 N / 6.0 MPa, 45° 53571 N / 10.714 MPa |
| Closed 4³ softwood box, 30 s, no combustion | relative energy error 0 |
| Aluminum melt at 400 W | plateau 335.692 s, latent-heat prediction 335.217 s, error 0.14%, then fluid |
| Steel strength factor at 873.15 K | 0.470, Eurocode 0.470 |
| Water heated from 263.15 K | melt plateau 83.451 s vs 83.500 s; boil plateau 564.886 s vs 565.000 s |
| Vapor condensed at 373.15 K | released latent heat error 0 |
| Water freeze-thaw-boil-condense energy | relative error 2.33e-7 |

Ignition sources: Babrauskas and Parker, *Ignitability Measurements with the Cone Calorimeter*, NBSIR 86-3445, https://nvlpubs.nist.gov/nistpubs/Legacy/IR/nbsir86-3445.pdf. Janssens, *Improved Method for Analyzing Ignition Data from the Cone Calorimeter in the Vertical Orientation*, Fire Safety Science 7. The lossless check is `t = (π/4) k ρ c ((Tig − T0) / q)²` using the surface ignition inertia. Simulated times are longer because the surface loses heat; the test allows up to 7 times that prediction and requires the experimental band.

Beam sources: Wood Handbook Table 5-3a, Douglas-fir, 12% MC, compression parallel 50.0 MPa and compression perpendicular 6.0 MPa. The 45° value is Hankinson's formula, 10.714 MPa. Measured stresses matched those values within 2%.

Steel source: EN 1993-1-2:2005 Table 3.1. Aluminum melt 933 K: Incropera Table A.1. Aluminum latent heat 397 kJ/kg. Water fusion 334 kJ/kg and vaporization 2.26 MJ/kg.

Plant growth, measured on the development VM:

| Check | Result |
| --- | --- |
| Cotton first square / flower / open boll at 30 °C | 316.80 / 532.80 / 1195.20 °C-days vs targets 305.56 / 522.22 / 1194.44 from UGA C1244 DD-60s 550 / 940 / 2150 |
| Douglas-fir height vs King 1966 site index 110 | age 10: 8.249 m vs 8.169 m (1.0%); age 20: 16.257 m vs 16.429 m (1.0%); age 30: 23.467 m vs 23.287 m (0.8%); age 50: 33.813 m vs 33.528 m (0.8%); tolerance 10% |
| Larsen and Hann 1987 cross-check only | age 10/20/30/50 relative departure 13.6% / 1.8% / 5.4% / 8.1%; height is not computed from that equation |
| Soft moist vs hard dry cotton roots after 40 days | 0.408 m vs 0.194 m |
| Firm soil vs saturated mud, 22 m/s | firm stands, mud topples; critical winds 22.28 m/s and 8.65 m/s |
| Reference fir toppling wind | 27.88 m/s. Nicoll, Gardiner, Peace 2005: 24–28 m/s; ForestGALES examples 19–23 m/s |
| Dry or cold seed | stays a seed |
| Same seed, two runs | identical height, root depth, GDD, nodes, leaf area, shoot mass |
| 8 plants, 20 years | 3.60 s, budget 6.0 s |

Structural fracture, measured on the development VM:

| Check | Result |
| --- | --- |
| Softwood cantilever vs Wood Handbook MOR 85.5 MPa | handbook 4453.125 N, measured 4452.179 N, error 0.02% |
| Steel plastic moment, 0.05 m square, fy 275 MPa | Mp = fy Z = 8593.75 N·m; permanent sag 3.525 mm, plastic strain 0.0705, still attached |
| Glass tensile crack | 2 bonds broken, 2 fragments culled, plastic strain 0 |
| Concrete tension vs compression | 3 MPa vs 30 MPa |
| Free steel bar, +500 K | length 1.006000 m vs 1.006000 m |
| Restrained steel, +50 K then yield | 126.0 MPa vs E α ΔT; yielded stress 275 MPa |
| Annealed glass fast gradient / slow uniform heat | 50 K cracks; uniform heat does not |
| Tempered glass resource quench | limit 200 K; annealed cracks at 68 K, tempered does not |
| Glass at 1000 K | sag 0.0356 m |
| Water removed vs vapor stored | 0.516375 kg vs 0.516375 kg |
| Wet minus dry ignition delay at 50 kW/m² | 5.900 s vs 5.893 s drying energy, error 0.12% |
| Thick wet log | surface moisture 0, core 0.2997 |
| Grass vs solid block burnout | 0.300 s vs 88.551 s, ratio 295 |
| 1-h and 10-h moisture step | both reach 0.1052 after one timelag |
| FM1 spread, 5 mi/h, 5% moisture | Rothermel 0.5547 m/s, measured 0.5550 m/s; no spread at 13% |
| Copper resistivity and air breakdown | 1.724e-8 Ω·m, 0.00393 /K; air 3.0 MV/m; iron Curie 1043 K |
| Debris mass of a detached 6-voxel cluster | 47.8125 kg, equal to summed voxel mass |
| Softwood char depth after 30 min standard fire | 19.500 mm vs 19.5 mm |
| Steel cantilever capacity at 873.15 K | 9793.526 N / 20833.334 N = 0.4701 |
| 100k-voxel house, 50 removals, incremental support | 0.179 ms total, 0.003 ms/tick amortized, budget 2 ms |
| Godot fall from 1 m | 0.457 s vs sqrt(2h/g) 0.452 s, error 1.21% |

### Material resources

Built-in materials ship as Godot resources in `addons/helix_engine/materials/*.tres`. Each `HelixMaterial` file stores density, heat capacity, conductivity, ignition, combustion heat, moisture capacity, bond strengths, modulus, yield, fracture strength, damping, behavior class, thermal bands, rate limits, failure mode, expansion, strength limits, elongation, fuel geometry, moisture of extinction, phase temperatures, and electrical and magnetic fields. The runtime bakes strength and stiffness into 1 K arrays from 0 to 2048 K. A new material can be added as a resource and loaded without changing solver code.

Failure is one bond mechanism with per-material parameters. Ductile metals use a bilinear law and keep a permanent set until elongation. Brittle materials crack at the tensile limit. Wood bending uses the modulus of rupture. Soft materials deform. The approximation is a uniaxial bond fiber, not a continuum plasticity or crack-tip solve.

Moisture boiling holds a voxel near 373.15 K and moves the evaporated mass into neighboring air as vapor. Fuel burnout, timelag, and spread read surface-area-to-volume ratio, packing, and thickness. The short-grass spread coefficient is calibrated so the fuel-model-1 case lands on the Rothermel rate; the test still compares that rate with an independent Rothermel evaluation.

## Authoring a material

Enable the HelixEngine plugin. The Material DNA dock lists the built-in presets, groups every field with its SI unit, and shows a temperature-band timeline you can drag. Strength and stiffness curves bake to the existing 1 K lookup arrays from 0 to 2048 K. Apply registers the resource with the Rust catalog. Save writes `addons/helix_engine/materials/<name>.tres`.

Each band has a range and a behavior: `solid`, `softening`, `plastic`, `melting`, `liquid`, `boiling`, `pyrolysis`, `burning`, or `ash`. The sim reads those bands and the material fields. It does not switch on the material name. Tempered glass and annealed glass are two resources: same soda-lime chemistry, different `max_delta_t_k` quench limits.

Out-of-range handbook values warn. They do not block a save. The dock also warns when bands overlap or leave gaps, when the melt point is not below the boil point, and when specific heat is not positive. Derived numbers update live: thermal diffusivity `k / (ρ c)`, speed of sound `sqrt(E / ρ)`, and melt energy per kilogram.

Run benches runs the real Rust sim on the selected material: a 1 m drop, a cantilever loaded to failure, ignition at 25 and 50 kW/m², and a quench.

![Helix Material DNA dock](docs/helix_material_dock.png)

A custom material can be built from GDScript, saved, loaded, and run:

```gdscript
var mat := HelixMaterial.new()
mat.material_name = "lead"
mat.density = 11340.0
mat.specific_heat = 129.0
mat.conductivity = 35.3
mat.melt_point_k = 600.65
mat.latent_fusion_j_kg = 23070.0
mat.register()
```

Lead melt and latent-heat sources: CRC Handbook / Engineering ToolBox, melting point 327.5 °C (600.65 K) and latent heat of fusion 23.07 kJ/kg.

Independent checks added with this editor, measured on the development VM:

| Check | Result |
| --- | --- |
| Softwood cantilever, 4 geometries, Wood Handbook MOR 85.5 MPa only | 8×0.05 m: 4452.179 N vs 4453.125 N; 4×0.05 m: 8904.359 N vs 8906.250 N; 8×0.10 m: 17808.717 N vs 17812.500 N; 6×0.04 m: 3799.193 N vs 3800.000 N. Length scale 2.000, section scale 4.000 |
| Concrete block loaded to failure | tension 7498.6 N / 2.999 MPa; compression 74986.4 N / 29.995 MPa |
| Hardwood ignition vs Babrauskas red oak, not the Douglas-fir fit set | 25 kW/m²: 484.350 s vs 216 s, error 124%; 50 kW/m²: 56.600 s vs 24.3 s, error 133% |
| Fuel model 2, 8% moisture, 5 mi/h, not the FM1 calibration | measured 0.3767 m/s; independent Rothermel 0.3991 m/s (5.6%); Anderson 35 ch/h = 0.1956 m/s (92.6%) |
| Lead round trip | melt 600.65 K; plateau 57.599 s vs 57.675 s, error 0.13% |

Ignition now uses Wood Handbook `k(T)` and `c(T)`, gray-body absorption, and free convection plus radiation. Measured piloted times, each within 25% of the cited cone value:

| Dataset | Flux | Measured | Reference | Error |
| --- | --- | --- | --- | --- |
| Softwood vs Janssens Douglas fir, vertical | 25 kW/m² | 85.0 s | 73.15 s | 16.2% |
| Softwood vs Janssens Douglas fir, vertical | 40 kW/m² | 22.9 s | 22.7 s | 0.9% |
| Hardwood vs Babrauskas red oak, horizontal | 25 kW/m² | 191.0 s | 216 s | 11.6% |
| Hardwood vs Babrauskas red oak, horizontal | 50 kW/m² | 26.2 s | 24.3 s | 7.8% |
| PMMA vs Babrauskas black PMMA, horizontal | 25 kW/m² | 183.4 s | 161 s | 13.9% |
| PMMA vs Babrauskas black PMMA, horizontal | 50 kW/m² | 31.5 s | 38 s | 17.2% |

`1/sqrt(t_ig)` rises with heat flux, as thermally thick theory requires.

## Compartment fire core

Ambient air is implicit until a gas cell is perturbed. Stored cells carry O2, N2, CO2, CO, water vapor, fuel vapor, and soot. Combustion heat follows Huggett, 13.1 MJ per kg O2. Flaming stops below 14% O2 by volume. Radiation from the upper layer uses emissivity 0.80 and view factor 0.90.

Measured on the development VM:

| Check | Result |
| --- | --- |
| Kawagoe ventilation-limited HRR, A=0.50 m², H=1.0 m | 828 kW vs 750 kW, error 10.4% |
| MQH upper-layer rise | 268.9 K vs 274.2 K, error 1.9% |
| Flaming extinction | local O2 0.0% at the fuel when the flame cleared; room-average O2 was still 16.9%. The 14% limit is applied to the local cell. |
| NFPA 12 gasoline CO2 design 34% | flooded at 34% CO2, fire out, residual O2 11.6% |
| Sealed-room backdraft after the door opens | vented peak 1 Pa; Fleischmann from a few Pa to 258 Pa, Gottuk up to 1243 Pa |
| Water on hot oil / foam | burning area 0.062 → 0.225 m² with water; foam at 4.1 L/min/m² put the pool out in 18.6 s |
| Species mass in a sealed box | relative error 0 for all seven species |
| Closed box energy | relative error 0 |
| 100k-voxel house with gas, release tick | mean 2.24 ms, max 3.09 ms, budget 4 ms; heat about 1.4 ms, fire 0.33 ms, gas 0.47 ms, moisture 0.67 ms, thermal mechanics 0.04 ms |

Backdraft overpressure is the bulk gas-state pressure after flame-speed-limited heat release and orifice outflow in the same substep. Glass fails at 3.4 kPa, the lower end of the 3.4–6.9 kPa window-breakage band reported by Glasstone and reviewed by Pritchard (1981). The measured peak is a few pascals, at the low end of Fleischmann's reduced-scale range.

![Smoldering room](docs/helix_backdraft_smolder.png)

![Door opened](docs/helix_backdraft_door_open.png)

![Backdraft](docs/helix_backdraft_fireball.png)

![Flashover](docs/helix_flashover_69.png)

The Kawagoe check limits oxygen by the doorway inflow the gas step actually moved; it does not insert `1500 A sqrt(H)` into the heat-release calculation. The fuel-model-2 Anderson rate includes live fuel and a multi-class bed; the independent dead-fuel Rothermel evaluation is the closer comparison, and the cheap spread stepper is within 6% of that evaluation without being retuned to FM2.

## Smoke, leaks, BLEVE, and flowing water

Smoke extinction uses Mulholland and Croarkin, *Fire and Materials* 24 (2000): `Km = 8.7 m²/g` of flaming soot. Visibility of a reflecting sign is `S = 3 / (Km Cs)`. Hot surfaces and flames emit with Planck/Wien blackbody colour times the material emissivity. Bloom is gated to bright emitters; ACES tone mapping is last.

Propane and methane leaks use NFPA 497 (2021) Table 4.4.2 limits: propane 2.1–9.5% vol, methane 5–15% vol. Propane vapour density 1.5 pools low; methane 0.55 rises. A cloud ignites only inside those limits, then burns at the E1 deflagration speed of 2 m/s.

A propane cylinder follows the NIST Antoine equation (Helgeson and Sage, 1967). Hoop stress is `(P − Patm) r / t`. The shell uses the steel DNA strength curve and bursts when hoop stress exceeds that strength. The fireball is the CCPS correlation `D = 5.8 M^(1/3)` m and `t = 0.45 M^(1/3)` s for `M < 30 000` kg. Debris uses the existing fracture path.

Free water is sparse: films, falling drops, runoff, soak into porous voxels, and evaporation through the existing phase-change path. Hose discharge is `Q = Cd A sqrt(2 ΔP / ρ)` with reaction `F = ρ Q v`. Fog droplets are 300 µm; a straight stream is 2 mm. Fully evaporating 1 kg of water from 20 °C absorbs 2.59 MJ.

Measured on the development VM:

| Check | Result |
| --- | --- |
| Mulholland extinction at 0.10 g/m³ soot | K = 0.87 1/m; reflecting visibility 3.45 m |
| Wien peak at 5800 K | 499.6 nm |
| Antoine propane at 294.26 K | 8.51 atm vs OSHA 8.4 atm, error 1.3% |
| CCPS fireball, 9072 kg | D = 120.97 m vs 121 m; t = 9.39 s vs 9.4 s |
| 15/16 in smooth bore at 50 psi, Cd 0.98 | 181.8 gpm and 67.6 lbf vs IFSTA 185 gpm and 69 lbf |
| Water inventory, closed transfer | relative error 0 |
| Propane vs methane after 4 s | propane mass low 0.00323 kg, high 0.00001 kg; methane low 0.00001 kg, high 0.00161 kg |
| 100k-voxel house with fire, leak, and water, release tick | mean 2.27 ms, max 3.24 ms, budget 4 ms |
| Propane ignition | 0.03% no; 4.17% yes; 20.9% no |
| Methane ignition | 0.10% no; 6.69% yes |
| Propane pool / methane rise | propane 0.00323 kg low vs 0.00001 kg high; methane 0.00001 kg low vs 0.00161 kg high |
| Heated tank burst | 0.05 s after the wall is held at 973 K; hoop 146 MPa > strength 63 MPa |
| Fog hose cooling | 2.591 MJ per kg of steam |
| Softwood soak | moisture 0.050 to 0.051, 0.0074 kg taken up |

The 20 lb cylinder fireball is `5.8 × 9.07^(1/3) = 12.10` m. That line evaluates the same CCPS coefficient the solver uses; the independent check is the published 9072 kg example. The nozzle test compares the SI orifice result with the IFSTA handbook values, not with a second copy of the SI formula.

GPU: this VM has no NVIDIA device. Capture used Forward+ on llvmpipe. On an RTX-class GPU the expected cost is well under 1 ms for the volumetric fog froxel pass of one room, plus a few tenths of a millisecond to upload the soot Texture3D. Those GPU numbers were not measured here.

<video src="docs/helix_e2_compartment.mp4" controls></video>

![2 s](docs/helix_e2_t02.png)

![6 s](docs/helix_e2_t06.png)

![10 s](docs/helix_e2_t10.png)

![14 s](docs/helix_e2_t14.png)

![18 s](docs/helix_e2_t18.png)

![BLEVE](docs/helix_e2_bleve.png)

## Pull requests

| Milestone | PR | Status |
| --- | --- | --- |
| A. Foundation | [#1](https://github.com/Op-era/HelixEngine/pull/1) | merged |
| B. Plant growth | [#2](https://github.com/Op-era/HelixEngine/pull/2) | merged |
| C. Structural fracture | [#3](https://github.com/Op-era/HelixEngine/pull/3) | merged |
| D. Material DNA editor | [#4](https://github.com/Op-era/HelixEngine/pull/4) | merged |
| E1. Compartment fire core | [#5](https://github.com/Op-era/HelixEngine/pull/5) | merged |
| E2. Smoke, leaks, and flowing water | [#6](https://github.com/Op-era/HelixEngine/pull/6) | open |

Cotton sources: University of Georgia CAES C1244, https://fieldreport.caes.uga.edu/publications/C1244/cotton-growth-monitoring-and-pgr-management/; DD60 base 15.6 °C. Douglas-fir height-age: King, *Site index curves for Douglas-fir in the Pacific Northwest*, Weyerhaeuser Forestry Paper No. 8, 1966, 50-year site index 110 ft. Table values reproduced in DeYoung, *Forest Measurements*, https://openoregon.pressbooks.pub/forestmeasurements/chapter/6-8-kings-50-year-site-index-tables/. Larsen and Hann 1987 is only an allometric cross-check. Windthrow: Nicoll, Gardiner, Peace, *Canadian Journal of Forest Research* 35, 2005; Gardiner et al., ForestGALES.

## Windows

Linux is built and run in this milestone. A Windows library is the MSVC target:

```bash
rustup target add x86_64-pc-windows-msvc
cargo build -p helix_gdext --release --target x86_64-pc-windows-msvc
```

Copy `target/x86_64-pc-windows-msvc/release/helix_gdext.dll` to `addons/helix_engine/bin/helix_gdext.windows.release.x86_64.dll`. The GitHub Actions workflow builds that target on `windows-latest`. Running the Godot editor on Windows still needs a normal Godot 4.4+ Forward+ install; Web export is out of scope.

## What was removed

The previous tree was a `wgpu`/`winit` application: renderer, shaders, camera, input, and empty physics and DNA placeholders. Those files were removed because Godot now owns the window and the renderer. The DNA idea remains, as data and simulation rather than as a custom engine loop.

See [ROADMAP.md](ROADMAP.md) for later milestones.

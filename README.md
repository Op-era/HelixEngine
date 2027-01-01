# HelixEngine

HelixEngine is a Rust GDExtension for Godot 4.4 and later. It adds a game-agnostic procedural voxel layer: every filled voxel carries DNA that says what it is made of and how it should behave. The first consumer is the voxel firefighter game Controlled Burn, but nothing in this addon depends on that game.

This repository used to be a standalone Rust/`wgpu` sketch with its own window, renderer, and input loop. That code is gone. Godot owns rendering, input, and the scene tree. HelixEngine owns DNA, packed voxels, and the heat simulation.

## Architecture

```
crates/helix_core     pure Rust: materials, DNA, chunks, heat, bonds, plant genome
crates/helix_gdext    godot-rust (gdext) classes HelixVoxelGrid and HelixPlantGenome
addons/helix_engine   drop-in Godot addon (.gdextension + staged libraries)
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

`generate_dna` varies moisture, density, strength, and grain from seeded noise inside the material ranges. Grain tilt is at most 0.35 rad from the base axis, default +X. Regenerating DNA keeps an existing region id.

Bond strength between two face neighbors depends on the angle between the bond axis and each voxel's grain. The interpolation is Hankinson's formula:

```
N = P * Q / (P * sin²(theta) + Q * cos²(theta))
```

`P` is strength along the grain, `Q` is strength across the grain. The weaker of the two voxels limits the bond. An axial softwood beam therefore fails at `along / across = 50.0 / 6.0 = 8.333` times the across-grain load.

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
- Softwood ignition 573.15 K: *Wood Handbook* chapter 18, piloted ignition surface temperatures commonly 300–400 °C. The table uses the low end, 300 °C.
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
3. Evaporates moisture at 2.26 MJ/kg before temperature can pass 373.15 K.
4. Ignites a combustible voxel when it is dry enough (moisture ≤ 0.02) and at or above its ignition temperature.
5. Burns fuel at 0.002 kg/s on a 0.25 m voxel, scaled by volume, deposits 35% of the heat of combustion back into the voxel, raises char fraction, and stops at burnout.
6. Sleeps a chunk when every occupied voxel is within 0.25 K of ambient, nothing is burning, and the chunk is not receiving face heat.

Chunks are updated in parallel with Rayon. Each chunk reads the previous step, so neighbor boundaries stay consistent.

## Plant genome

`HelixPlantGenome` stores genes only. There is no growth simulation in this milestone.

| Gene | Meaning |
| --- | --- |
| `root_depth_vs_hardness` | How strongly hard soil limits root depth |
| `anchor_vs_moisture` | How strongly wet mud reduces anchorage and invites uprooting or toppling |
| `wind_response` | How strongly wind loads the plant |
| `water_min`, `water_max` | Water-availability tolerance, 0..1 |
| `temperature_min_k`, `temperature_max_k` | Temperature tolerance |

A later growth step will read `soil_hardness`, `soil_moisture`, `wind`, `water_availability`, and `temperature_k`. `environment_stress` reports tolerance exceedance and response weights. It does not grow the plant.

## Add the addon to a Godot project

1. Install Rust 1.94 or newer.
2. From this repository, run `bash scripts/build_addon.sh release` (or `debug`).
3. Copy `addons/helix_engine` into the Godot project so the path is `res://addons/helix_engine/helix_engine.gdextension`.
4. Open the project once, or add that path to `.godot/extension_list.cfg`.
5. Use `HelixVoxelGrid` and `HelixPlantGenome` from GDScript.

The checked-in `.gdextension` targets Godot 4.4 API compatibility, so the same library loads on 4.4 and later, including the 4.8 editor used for the proof run.

### GDScript surface

`HelixVoxelGrid`: `configure`, `set_material`, `get_material`, `set_region`, `get_region`, `generate_dna`, `sample_dna`, `set_temperature`, `get_temperature`, `set_moisture`, `add_face_heat`, `clear_face_heat`, `set_wind`, `step`, `step_seconds`, `get_time`, `burning_count`, `max_temperature`, `set_combustion_enabled`.

`HelixPlantGenome`: `set_genes`, `environment_stress`.

Face index: 0 = -X, 1 = +X, 2 = -Y, 3 = +Y, 4 = -Z, 5 = +Z.

## Tests

```bash
cargo test -p helix_core --test foundation -- --nocapture
bash scripts/build_addon.sh debug
godot --headless --path demo --script res://proof.gd
godot --headless --path demo --script res://headless_test.gd
godot --headless --path demo --quit-after 3
```

Tolerances chosen for this milestone:

- Conduction within 5% of the analytic 1D solution, measured as absolute error divided by the hot-cold span.
- Closed-box energy within 1%, no combustion, temperatures below boiling.
- Wind margin reported as measured. The test requires downwind to be hotter than upwind by more than 0.25 K.

Measured on the development VM:

| Check | Result |
| --- | --- |
| Dry softwood ignition, 100 kW/m², 0.05 m voxels, 4³ block | ignited at 98.900 s, max 573.31 K |
| Wet softwood, moisture 0.30, same heat and time | did not ignite, max 373.15 K |
| 1 m softwood bar, ends pinned at 373.15 K and 293.15 K, 80000 s | max relative error 0.00157 |
| West wind 5 m/s for 2 s | upwind 293.1528 K, downwind 293.8466 K, margin 0.6938 K |
| Softwood axial beam | along 3,125,000 N, across 375,000 N, ratio 8.33333 |
| Closed 4³ softwood box, 30 s, no combustion | relative energy error 0 |

The ignition window asserted by the test is 60–180 s for that flux and mesh.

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

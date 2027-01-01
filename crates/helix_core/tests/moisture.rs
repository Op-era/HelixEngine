use helix_core::material::MaterialId;
use helix_core::VoxelGrid;

fn wet_block() -> VoxelGrid {
    let mut grid = VoxelGrid::new(0.05);
    grid.combustion_enabled = false;
    for z in 0..3 {
        for y in 0..3 {
            for x in 0..3 {
                grid.set_material(x, y, z, MaterialId::SOFTWOOD);
                grid.set_moisture(x, y, z, 0.30);
                grid.set_temperature(x, y, z, 373.15);
            }
        }
    }
    grid
}

#[test]
fn evaporated_water_equals_vapor_added_to_air() {
    let mut grid = wet_block();
    let before = grid.bound_water_kg();
    for _ in 0..40 {
        // Keep the block at boiling so moisture leaves as vapor.
        for z in 0..3 {
            for y in 0..3 {
                for x in 0..3 {
                    if grid.get_material(x, y, z) == MaterialId::SOFTWOOD {
                        grid.set_temperature(x, y, z, 393.15);
                    }
                }
            }
        }
        grid.step_moisture(0.05);
    }
    let after = grid.bound_water_kg();
    let vapor = grid.air_vapor_kg();
    let removed = before - after;
    let rel = (removed - vapor).abs() / removed.max(1.0e-8);
    println!(
        "WATER_BALANCE before_kg={before:.6} after_kg={after:.6} removed_kg={removed:.6} vapor_kg={vapor:.6} rel_err={rel:.6}"
    );
    assert!(removed > 0.0);
    assert!(rel <= 0.001, "water removed {removed} kg != vapor {vapor} kg");
}

#[test]
fn wet_surface_ignition_delay_matches_drying_energy() {
    let flux = 50_000.0f32;
    let dry = ignite(0.0, flux);
    let wet = ignite(0.30, flux);
    // The exposed stack node is 0.4 mm. Ignition waits until that node dries.
    let dx = 0.05f32;
    let area = dx * dx;
    let skin = 0.0004f32;
    let mass = 510.0 * area * skin;
    let water = 0.30 * mass;
    // Wood Handbook dry-wood heat capacity at the boiling point, plus the
    // moisture rule of mixtures used by the surface stack.
    let c_dry = helix_core::surface::wood_specific_heat_j_kgk(373.15);
    let c = (c_dry + 0.30 * 4184.0) / 1.30;
    let energy = mass * c * (373.15 - 293.15)
        + water * 4184.0 * (373.15 - 293.15)
        + water * 2.26e6;
    let expected = energy / (flux * area);
    let extra = wet - dry;
    let rel = (extra - expected).abs() / expected.max(1.0e-3);
    println!(
        "DRYING dry_s={dry:.3} wet_s={wet:.3} extra_s={extra:.3} expected_s={expected:.3} rel_err={rel:.4}"
    );
    assert!(wet > dry, "wet surface should ignite later than dry wood");
    assert!(rel <= 0.25, "drying delay {extra} s outside 25% of {expected} s");
}

fn ignite(moisture: f32, flux: f32) -> f32 {
    let mut grid = VoxelGrid::new(0.05);
    grid.set_material(0, 1, 0, MaterialId::SOFTWOOD);
    grid.set_moisture(0, 1, 0, moisture);
    grid.add_face_heat(0, 1, 0, 0, flux);
    let dt = 1.0 / grid.sim_hz;
    for step in 0..4000 {
        // Surface stack dries from the face heat. Also advance bulk moisture.
        grid.step();
        if grid.burning_count() > 0 {
            return (step + 1) as f32 * dt;
        }
    }
    4000.0 * dt
}

#[test]
fn thick_wet_log_core_stays_wet_when_surface_dries() {
    let mut grid = VoxelGrid::new(0.05);
    for x in 0..6 {
        grid.set_material(x, 1, 0, MaterialId::SOFTWOOD);
        grid.set_moisture(x, 1, 0, 0.30);
    }
    grid.set_temperature(0, 1, 0, 393.15);
    for _ in 0..20 {
        grid.set_temperature(0, 1, 0, 393.15);
        grid.step_moisture(0.05);
    }
    let surface = grid.moisture(0, 1, 0);
    let core = grid.moisture(5, 1, 0);
    println!("LOG_DRY surface_moisture={surface:.4} core_moisture={core:.4}");
    assert!(surface < core);
    assert!(core > 0.20, "core moisture {core} should stay above 0.20");
}

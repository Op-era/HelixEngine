use helix_core::fuel::{rothermel_fm1_ros_m_s, FM1_MOISTURE_EXTINCTION, FM1_SAV_1_M};
use helix_core::material::MaterialId;
use helix_core::VoxelGrid;

#[test]
fn fine_grass_burns_out_faster_than_a_solid_block_of_the_same_fuel() {
    let mut grass = VoxelGrid::new(0.05);
    let mut block = VoxelGrid::new(0.05);
    grass.set_material(0, 1, 0, MaterialId::SOFTWOOD);
    block.set_material(0, 1, 0, MaterialId::SOFTWOOD);
    let mass = grass.sample_dna(0, 1, 0).fuel_mass;
    grass.set_fuel_geometry(0, 1, 0, FM1_SAV_1_M, 0.03, 0.001);
    block.set_fuel_geometry(0, 1, 0, 6.0 / 0.05, 0.70, 0.20);
    grass.ignite_fuel(0, 1, 0);
    block.ignite_fuel(0, 1, 0);
    let mut grass_t = 0.0f32;
    let mut block_t = 0.0f32;
    for _ in 0..20_000 {
        if grass.sample_dna(0, 1, 0).fuel_mass > 0.0 {
            grass.step_fuel_burn(0.05);
            grass_t += 0.05;
        }
        if block.sample_dna(0, 1, 0).fuel_mass > 0.0 {
            block.step_fuel_burn(0.05);
            block_t += 0.05;
        }
    }
    let ratio = block_t / grass_t.max(1.0e-3);
    println!(
        "FUEL_BURNOUT mass_kg={mass:.5} grass_s={grass_t:.3} block_s={block_t:.3} ratio={ratio:.2}"
    );
    assert!(grass_t < block_t / 5.0, "fine fuel should burn out far faster");
}

#[test]
fn fuel_moisture_follows_one_hour_and_ten_hour_timelag() {
    let mut fine = VoxelGrid::new(0.05);
    let mut ten = VoxelGrid::new(0.05);
    fine.set_material(0, 1, 0, MaterialId::SOFTWOOD);
    ten.set_material(0, 1, 0, MaterialId::SOFTWOOD);
    fine.set_fuel_geometry(0, 1, 0, FM1_SAV_1_M, 0.03, 0.003);
    ten.set_fuel_geometry(0, 1, 0, 400.0, 0.40, 0.012);
    fine.set_moisture(0, 1, 0, 0.20);
    ten.set_moisture(0, 1, 0, 0.20);
    fine.step_fuel_moisture(0.05, 1.0);
    ten.step_fuel_moisture(0.05, 10.0);
    let closed = 1.0 - (-1.0f32).exp();
    let fine_m = fine.moisture(0, 1, 0);
    let ten_m = ten.moisture(0, 1, 0);
    let expect = 0.20 + (0.05 - 0.20) * closed;
    println!(
        "TIMELAG fine_h={} ten_h={} fine_m={fine_m:.4} ten_m={ten_m:.4} expect_m={expect:.4} closed={closed:.4}",
        fine.fuel_timelag_h(0, 1, 0),
        ten.fuel_timelag_h(0, 1, 0)
    );
    assert!((fine_m - expect).abs() < 0.01);
    assert!((ten_m - expect).abs() < 0.01);
}

#[test]
fn short_grass_spread_matches_rothermel_fm1_and_stops_above_extinction() {
    let wind = 5.0 * 0.44704; // 5 mi/h midflame
    let moisture = 0.05;
    let predicted = rothermel_fm1_ros_m_s(moisture, wind);
    let mut grid = VoxelGrid::new(0.25);
    for x in 0..12 {
        grid.set_material(x, 1, 0, MaterialId::SOFTWOOD);
        grid.set_moisture(x, 1, 0, moisture);
        grid.set_fuel_geometry(x, 1, 0, FM1_SAV_1_M, 0.03, 0.002);
    }
    grid.ignite_fuel(0, 1, 0);
    let mut measured = 0.0;
    for _ in 0..40 {
        measured = grid.step_fuel_spread(1.0, wind, FM1_MOISTURE_EXTINCTION);
    }
    let factor = measured / predicted.max(1.0e-6);
    let mut wet = VoxelGrid::new(0.25);
    wet.set_material(0, 1, 0, MaterialId::SOFTWOOD);
    wet.set_material(1, 1, 0, MaterialId::SOFTWOOD);
    wet.set_moisture(0, 1, 0, 0.13);
    wet.set_moisture(1, 1, 0, 0.13);
    wet.set_fuel_geometry(0, 1, 0, FM1_SAV_1_M, 0.03, 0.002);
    wet.set_fuel_geometry(1, 1, 0, FM1_SAV_1_M, 0.03, 0.002);
    wet.ignite_fuel(0, 1, 0);
    let wet_rate = wet.step_fuel_spread(1.0, wind, FM1_MOISTURE_EXTINCTION);
    println!(
        "FM1_SPREAD predicted_m_s={predicted:.4} measured_m_s={measured:.4} factor={factor:.3} wet_rate={wet_rate:.4}"
    );
    assert!(factor > 0.5 && factor < 1.5, "spread factor {factor} outside 50%");
    assert_eq!(wet_rate, 0.0);
}

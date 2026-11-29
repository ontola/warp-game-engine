//! Bake standard and phone meshes from one Warp Vegetation specimen.
use render::woodland_tree::Source;
use std::{env, fs, path::Path};

fn run(args: &[String]) -> Result<(), String> {
    if args.len() != 9 {
        return Err("bake_woodland_tree SPECIES SEED AGE HEIGHT TRUNK_RADIUS STANDARD_TRIS PHONE_TRIS OUTPUT.json".into());
    }
    let species = &args[1];
    let seed = args[2].parse::<u64>().map_err(|e| e.to_string())?;
    let age = args[3].parse::<u32>().map_err(|e| e.to_string())?;
    let height = args[4].parse::<f32>().map_err(|e| e.to_string())?;
    let radius = args[5].parse::<f32>().map_err(|e| e.to_string())?;
    let regular = args[6].parse::<usize>().map_err(|e| e.to_string())?;
    let phone = args[7].parse::<usize>().map_err(|e| e.to_string())?;
    if !(3..=100).contains(&age)
        || !(0.5..=50.).contains(&height)
        || !(0.015..=1.5).contains(&radius)
        || !(48..=4000).contains(&regular)
        || !(48..=regular).contains(&phone)
    {
        return Err("age, dimensions or triangle budgets outside supported range".into());
    }
    let s = Source::grow(species, seed, age, height, radius)?;
    let output = serde_json::json!({"species":species,"botanical_name":s.botanical_name,"source":s.growth_model,"age":age,"seed":seed,
        "height":height,"trunk_radius":radius,"source_leaf_samples":s.leaf_sample_count(),
        "standard":s.tier(regular)?,"phone":s.tier(phone)?});
    let path = Path::new(&args[8]);
    fs::write(
        path,
        serde_json::to_vec(&output).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

fn main() -> Result<(), String> {
    run(&env::args().collect::<Vec<_>>())
}

use spaceracer::generation::Generated;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let g = Generated::new(a[1].parse().unwrap(), &a[2], "city");
    let d: f64 = a[3].parse().unwrap();
    for k in [-300., -150., 0., 150., 300.] {
        let n = g.track.sample(d + k);
        println!("{:+5} {} / {} rails {} width {:.0} shape {:.2}", k, n.feature, n.section, n.rails, n.geometry.width, n.geometry.shape_angle);
    }
}

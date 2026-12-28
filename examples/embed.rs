fn main() -> Result<(), String> {
    let f = rmojo::IntFunction::new(include_str!("math.rmojo"), "total", 1)?;
    for n in [10, 1000000] {
        println!("{}", f.call(&[n])?)
    }
    Ok(())
}

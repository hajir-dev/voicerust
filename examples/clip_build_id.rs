#[path = "../src/clip_build.rs"]
mod clip_build;

fn main() -> std::io::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .expect("path to packaged executable");
    let key = clip_build::build_key(std::path::Path::new(&path))?;
    println!("{}", clip_build::build_id(&key));
    Ok(())
}

#[cfg(not(target_os="android"))]
fn main()->eframe::Result<()>{oe_studio::run_desktop()}
#[cfg(target_os="android")]
fn main(){}

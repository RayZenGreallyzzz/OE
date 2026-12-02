//! Cached previews of the actual resident diagnostic meshes/materials.
//! One bounded CPU frame, no additional per-frame rendering.
use eframe::egui::{self,ColorImage,TextureHandle,TextureOptions};
use oe_core::{assets::Assets,budget::Budget,camera::Camera,math::{Quat,Transform,Vec3},
    playground::{BALL_MESH,FLOOR_MESH},render::{Draw,MaterialId},software::{Frame,RasterError}};
pub const WIDTH:u32=96;
pub const HEIGHT:u32=64;
const CLEAR:[u8;4]=[15,19,28,255];
pub fn pixels(assets:&Assets,example:Draw,budget:&Budget)->Result<[ColorImage;3],RasterError>{
    let mut frame=Frame::new(WIDTH,HEIGHT,budget)?;
    let rot=Quat::from_axis_angle(Vec3::new(1.,0.,0.),-0.55).unwrap()
        .compose(Quat::from_axis_angle(Vec3::new(0.,1.,0.),0.45).unwrap());
    let camera=Camera::orthographic(rot.rotate(Vec3::new(0.,0.,5.)),rot,3.6,2.4,0.1,20.).unwrap();
    let mut render=|mesh,material,scale|{
        frame.clear(CLEAR);
        frame.draw(assets,&[Draw{mesh,material,model:Transform{scale,..Transform::default()}.matrix(),..example}],camera.view_projection(),440)?;
        Ok::<_,RasterError>(ColorImage::from_rgba_unmultiplied([WIDTH as usize,HEIGHT as usize],frame.rgba()))
    };
    let sphere=render(BALL_MESH,MaterialId(20),Vec3::ONE*0.85)?;
    let floor=render(FLOOR_MESH,MaterialId(23),Vec3::new(2.,0.24,2.))?;
    let mut palette=ColorImage::new([WIDTH as usize,HEIGHT as usize],egui::Color32::from_rgb(CLEAR[0],CLEAR[1],CLEAR[2]));
    for i in 0..4{
        let c=assets.material(MaterialId(20+i)).ok_or(RasterError::MissingAsset)?.color;
        let x0=8+(i as usize%2)*42;let y0=7+(i as usize/2)*26;
        for y in y0..y0+23{for x in x0..x0+38{
            palette.pixels[y*WIDTH as usize+x]=egui::Color32::from_rgb(c[0],c[1],c[2]);
        }}
    }
    Ok([sphere,floor,palette])
}
pub fn load(ctx:&egui::Context,assets:&Assets,example:Draw,budget:&Budget)->Result<[TextureHandle;3],RasterError>{
    Ok(pixels(assets,example,budget)?.map(|im|ctx.load_texture("resident-asset-preview",im,TextureOptions::LINEAR)))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn thumbnails_use_actual_assets_and_release_scratch(){
        let budget=Budget::new(1024*1024);
        let mut assets=Assets::new(budget.clone(),6);
        oe_core::playground::add_assets(&mut assets).unwrap();
        let scene=oe_core::playground::Playground::new().unwrap();let mut draws=Vec::new();scene.extract(&mut draws);
        let before=budget.used();
        let images=pixels(&assets,draws[0],&budget).unwrap();
        assert_eq!(budget.used(),before);
        for im in &images{
            assert_eq!(im.size,[96,64]);
            assert!(im.pixels.iter().any(|p|*p!=egui::Color32::from_rgb(CLEAR[0],CLEAR[1],CLEAR[2])));
        }
        assert_ne!(images[0].pixels,images[1].pixels);
        assert!(images[2].pixels.contains(&egui::Color32::from_rgb(235,145,40)));
    }
}

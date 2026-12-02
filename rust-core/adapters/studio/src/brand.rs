//! Original approved concept crop: 780x82 source, 390x41 JPEG rendition.
//! Decorative pixels only; interactive controls are drawn independently.
use eframe::egui::{self,ColorImage,TextureHandle,TextureOptions};
const JPEG:&[u8]=include_bytes!("../assets/inferno-brand.jpg");
pub fn decode()->ColorImage{
    let img=image::load_from_memory_with_format(JPEG,image::ImageFormat::Jpeg)
        .expect("validated embedded INFERNO brand").to_rgba8();
    assert_eq!(img.dimensions(),(390,41));
    ColorImage::from_rgba_unmultiplied([390,41],img.as_raw())
}
pub fn load(ctx:&egui::Context)->TextureHandle{
    ctx.load_texture("inferno-approved-brand",decode(),TextureOptions::LINEAR)
}
#[cfg(test)]
mod tests{
    #[test]
    fn artwork_decodes_and_has_color(){
        let im=super::decode();
        assert_eq!(im.size,[390,41]);
        assert!(im.pixels.iter().any(|p|p.r()>200&&p.g()<150));
        assert!(im.pixels.iter().any(|p|p.r()>200&&p.g()>200&&p.b()>200));
    }
}

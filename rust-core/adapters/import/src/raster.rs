//! Static RGBA8 decoding of common raster formats. GIF and other
//! multi-frame/container formats expose only the decoder's default image.
use crate::{ImportedImage,PngLimits,ImportError};
use oe_core::budget::Budget;
use image::{ImageFormat,io::{Reader,Limits}};
use std::io::Cursor;

pub fn extension(format:ImageFormat)->Option<&'static str>{
    match format{
        ImageFormat::Jpeg=>Some("jpg"),ImageFormat::Bmp=>Some("bmp"),ImageFormat::Gif=>Some("gif"),
        ImageFormat::WebP=>Some("webp"),ImageFormat::Tiff=>Some("tiff"),ImageFormat::Tga=>Some("tga"),
        ImageFormat::Ico=>Some("ico"),ImageFormat::Pnm=>Some("pnm"),_=>None,
    }
}
pub fn is_image_extension(s:&str)->bool{
    matches!(s,"png"|"jpg"|"jpeg"|"bmp"|"gif"|"webp"|"tif"|"tiff"|"tga"|"ico"|"pnm"|"ppm"|"pgm"|"pbm"|"pam")
}
pub fn detect(bytes:&[u8],hint:Option<&str>)->Option<ImageFormat>{
    if let Ok(f)=image::guess_format(bytes){return extension(f).map(|_|f);}
    // TGA has no reliable fixed magic; decode only with explicit suffix.
    (hint.is_some_and(|x|x.eq_ignore_ascii_case("tga"))).then_some(ImageFormat::Tga)
}
pub fn decode(bytes:&[u8],format:ImageFormat,limits:PngLimits,budget:&Budget)->Result<ImportedImage,ImportError>{
    if extension(format).is_none(){return Err(ImportError::Unsupported);}
    if bytes.len()>limits.max_input_bytes{return Err(ImportError::Limit);}
    let max=limits.max_dimension.min(16384);
    let mut l=Limits::default();l.max_image_width=Some(max);l.max_image_height=Some(max);
    l.max_alloc=Some(limits.decoder_bytes as u64);
    let _work=budget.reserve(limits.decoder_bytes).map_err(ImportError::Budget)?;
    let mut header=Reader::with_format(Cursor::new(bytes),format);header.limits(l.clone());
    let (width,height)=header.into_dimensions().map_err(|_|ImportError::Unsupported)?;
    let pixels=(width as usize).checked_mul(height as usize).ok_or(ImportError::Overflow)?;
    if width==0||height==0||width>max||height>max||pixels>limits.max_pixels{return Err(ImportError::Limit);}
    let size=pixels.checked_mul(4).ok_or(ImportError::Overflow)?;
    let reservation=budget.reserve(size).map_err(ImportError::Budget)?;
    let mut reader=Reader::with_format(Cursor::new(bytes),format);reader.limits(l);
    let decoded=reader.decode().map_err(|_|ImportError::Unsupported)?.into_rgba8();
    if decoded.dimensions()!=(width,height){return Err(ImportError::Limit);}
    let rgba=decoded.into_raw();
    if rgba.len()!=size{return Err(ImportError::Limit);}
    Ok(ImportedImage{width,height,rgba,_reservation:reservation})
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn common_formats_decode_and_release(){
        for f in [ImageFormat::Jpeg,ImageFormat::Bmp,ImageFormat::Gif,ImageFormat::Tiff,ImageFormat::Tga,ImageFormat::Ico,ImageFormat::Pnm]{
            let im=if matches!(f,ImageFormat::Gif|ImageFormat::Ico){image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(3,2,image::Rgba([220,70,40,255])))}else{image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(3,2,image::Rgb([220,70,40])))};
            let mut bytes=Cursor::new(Vec::new());im.write_to(&mut bytes,f).unwrap();
            let bytes=bytes.into_inner();assert_eq!(detect(&bytes,extension(f)),Some(f));
            let b=Budget::new(32*1024*1024);
            let decoded=decode(&bytes,f,PngLimits::default(),&b).unwrap_or_else(|e|panic!("{f:?} decode: {e:?}"));
            assert_eq!((decoded.width(),decoded.height()),(3,2));assert_eq!(decoded.rgba().len(),24);
            drop(decoded);assert_eq!(b.used(),0);
            assert!(decode(&bytes,f,PngLimits{max_dimension:1,..PngLimits::default()},&b).is_err());
            assert_eq!(b.used(),0);
        }
    }
}

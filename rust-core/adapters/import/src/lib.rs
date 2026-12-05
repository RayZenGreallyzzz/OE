//! Optional bounded PNG import. Core remains dependency-free.
#![forbid(unsafe_code)]
pub mod glb;
pub mod hdr;
pub mod registry;
pub mod raster;
pub mod static_mesh;
use oe_core::{assets::{Assets,AssetError,TextureId},budget::{Budget,BudgetExceeded,Reservation}};
use png::{ColorType,BitDepth,Decoder,Transformations};
use std::io::Cursor;

#[derive(Debug,Clone,Copy)]
pub struct PngLimits {
    pub max_input_bytes:usize,
    pub max_dimension:u32,
    pub max_pixels:usize,
    pub decoder_bytes:usize,
}
impl Default for PngLimits {
    fn default()->Self {Self{max_input_bytes:16*1024*1024,max_dimension:4096,
        max_pixels:4*1024*1024,decoder_bytes:16*1024*1024}}
}
#[derive(Debug)]
pub enum ImportError {
    InvalidPng, Unsupported, Limit, Overflow, Allocation,
    Budget(BudgetExceeded), Decode(png::DecodingError), Asset(AssetError),
}
pub struct ImportedImage {
    width:u32,height:u32,rgba:Vec<u8>,_reservation:Reservation,
}
impl ImportedImage {
    pub fn width(&self)->u32{self.width}
    pub fn height(&self)->u32{self.height}
    pub fn rgba(&self)->&[u8]{&self.rgba}
}
fn mul(a:usize,b:usize)->Result<usize,ImportError>{a.checked_mul(b).ok_or(ImportError::Overflow)}
fn be32(b:&[u8])->u32{u32::from_be_bytes(b.try_into().expect("four bytes"))}
fn crc32(bytes:&[u8])->u32 {
    let mut crc=!0u32;
    for &b in bytes {
        crc^=u32::from(b);
        for _ in 0..8 {crc=(crc>>1)^(0xedb88320 & 0u32.wrapping_sub(crc&1));}
    }
    !crc
}
/// Check complete chunk framing and CRC, reject APNG even after IDAT.
/// This is an envelope check; png crate validates/decodes image data.
fn inspect(bytes:&[u8],limits:PngLimits)->Result<(u32,u32,usize),ImportError>{
    if bytes.len()>limits.max_input_bytes{return Err(ImportError::Limit);}
    if bytes.len()<33 || &bytes[..8]!=b"\x89PNG\r\n\x1a\n" ||
        be32(&bytes[8..12])!=13 || &bytes[12..16]!=b"IHDR" {
        return Err(ImportError::InvalidPng);
    }
    let (w,h)=(be32(&bytes[16..20]),be32(&bytes[20..24]));
    if w==0||h==0{return Err(ImportError::InvalidPng);}
    if w>limits.max_dimension.min(16384)||h>limits.max_dimension.min(16384){
        return Err(ImportError::Limit);
    }
    let pixels=mul(w as usize,h as usize)?;
    if pixels>limits.max_pixels{return Err(ImportError::Limit);}
    let size=mul(pixels,4)?;
    let mut at=8usize;
    let mut has_idat=false;
    while at<bytes.len() {
        let header=at.checked_add(8).ok_or(ImportError::Overflow)?;
        if header>bytes.len(){return Err(ImportError::InvalidPng);}
        let len=be32(&bytes[at..at+4]) as usize;
        if len>0x7fff_ffff{return Err(ImportError::InvalidPng);}
        let end=header.checked_add(len).ok_or(ImportError::Overflow)?;
        let next=end.checked_add(4).ok_or(ImportError::Overflow)?;
        if next>bytes.len(){return Err(ImportError::InvalidPng);}
        let kind=&bytes[at+4..header];
        if crc32(&bytes[at+4..end])!=be32(&bytes[end..next]){
            return Err(ImportError::InvalidPng);
        }
        match kind {
            b"IHDR" if at!=8=>return Err(ImportError::InvalidPng),
            b"acTL"|b"fcTL"|b"fdAT"=>return Err(ImportError::Unsupported),
            b"IDAT"=>has_idat=true,
            b"IEND"=>{
                if len!=0||next!=bytes.len()||!has_idat{return Err(ImportError::InvalidPng);}
                return Ok((w,h,size));
            }
            _=>{}
        }
        at=next;
    }
    Err(ImportError::InvalidPng)
}
fn zeroed(len:usize)->Result<Vec<u8>,ImportError>{
    let mut b=Vec::new();
    b.try_reserve_exact(len).map_err(|_|ImportError::Allocation)?;
    b.resize(len,0);
    Ok(b)
}
/// Decode a static PNG to row-major RGBA8. No color management.
/// Decoder limit is best-effort, not a hard process memory cap.
/// Input storage is caller-owned and excluded from budget.
pub fn decode_png(bytes:&[u8],limits:PngLimits,budget:&Budget)->Result<ImportedImage,ImportError>{
    let (width,height,size)=inspect(bytes,limits)?;
    let _decoder=budget.reserve(limits.decoder_bytes).map_err(ImportError::Budget)?;
    let reservation=budget.reserve(size).map_err(ImportError::Budget)?;
    let mut decoder=Decoder::new_with_limits(Cursor::new(bytes),png::Limits{bytes:limits.decoder_bytes});
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(Transformations::EXPAND|Transformations::STRIP_16);
    let mut reader=decoder.read_info().map_err(ImportError::Decode)?;
    let decoded_len=reader.output_buffer_size().ok_or(ImportError::Overflow)?;
    if decoded_len>size{return Err(ImportError::Limit);}
    let _raw=budget.reserve(decoded_len).map_err(ImportError::Budget)?;
    let mut raw=zeroed(decoded_len)?;
    let info=reader.next_frame(&mut raw).map_err(ImportError::Decode)?;
    if info.width!=width||info.height!=height||info.bit_depth!=BitDepth::Eight{
        return Err(ImportError::Unsupported);
    }
    let channels=match info.color_type {
        ColorType::Grayscale=>1,ColorType::GrayscaleAlpha=>2,
        ColorType::Rgb=>3,ColorType::Rgba=>4,
        _=>return Err(ImportError::Unsupported),
    };
    let expected=mul(size/4,channels)?;
    if info.buffer_size()!=expected||expected>raw.len(){return Err(ImportError::InvalidPng);}
    reader.finish().map_err(ImportError::Decode)?;
    let mut rgba=zeroed(size)?;
    for (src,dst) in raw[..expected].chunks_exact(channels).zip(rgba.chunks_exact_mut(4)){
        match channels {
            1=>dst.copy_from_slice(&[src[0],src[0],src[0],255]),
            2=>dst.copy_from_slice(&[src[0],src[0],src[0],src[1]]),
            3=>dst.copy_from_slice(&[src[0],src[1],src[2],255]),
            4=>dst.copy_from_slice(src),
            _=>unreachable!(),
        }
    }
    Ok(ImportedImage{width,height,rgba,_reservation:reservation})
}
/// Copy decoded pixels into the existing Assets store. Assets owns its own
/// reservation; the temporary decoded image is dropped even on insertion failure.
pub fn import_png(assets:&mut Assets,id:TextureId,bytes:&[u8],limits:PngLimits,budget:&Budget)
    ->Result<(),ImportError>
{
    let image=decode_png(bytes,limits,budget)?;
    assets.add_texture(id,image.width(),image.height(),image.rgba()).map_err(ImportError::Asset)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn png(color:ColorType,depth:BitDepth,w:u32,h:u32,data:&[u8])->Vec<u8>{
        let mut bytes=Vec::new();
        {let mut enc=png::Encoder::new(&mut bytes,w,h);
        enc.set_color(color);enc.set_depth(depth);
        let mut writer=enc.write_header().unwrap();
        writer.write_image_data(data).unwrap();}
        bytes
    }
    fn limits()->PngLimits{PngLimits{decoder_bytes:1024*1024,..PngLimits::default()}}
    fn budget()->Budget{Budget::new(2*1024*1024)}
    #[test]
    fn rgba_and_rgb_preserve_pixels_and_release_budget(){
        let b=budget();
        let input=png(ColorType::Rgba,BitDepth::Eight,2,1,&[1,2,3,4,5,6,7,8]);
        let image=decode_png(&input,limits(),&b).unwrap();
        assert_eq!((image.width(),image.height()),(2,1));
        assert_eq!(image.rgba(),&[1,2,3,4,5,6,7,8]);
        assert_eq!(b.used(),8);
        drop(image);
        let input=png(ColorType::Rgb,BitDepth::Eight,1,1,&[9,8,7]);
        assert_eq!(decode_png(&input,limits(),&b).unwrap().rgba(),&[9,8,7,255]);
        assert_eq!(b.used(),0);
    }
    #[test]
    fn grayscale_alpha_and_sixteen_bit(){
        let b=budget();
        let input=png(ColorType::GrayscaleAlpha,BitDepth::Eight,1,1,&[17,99]);
        assert_eq!(decode_png(&input,limits(),&b).unwrap().rgba(),&[17,17,17,99]);
        let input=png(ColorType::Grayscale,BitDepth::Sixteen,1,1,&[0x7a,0x12]);
        assert_eq!(decode_png(&input,limits(),&b).unwrap().rgba(),&[0x7a,0x7a,0x7a,255]);
        assert_eq!(b.used(),0);
    }
    #[test]
    fn palette_expansion_with_transparency(){
        let b=budget();
        let mut bytes=Vec::new();
        {let mut enc=png::Encoder::new(&mut bytes,2,1);
        enc.set_color(ColorType::Indexed);enc.set_depth(BitDepth::Eight);
        enc.set_palette(vec![10,20,30,40,50,60]);enc.set_trns(vec![0,255]);
        enc.write_header().unwrap().write_image_data(&[0,1]).unwrap();}
        assert_eq!(decode_png(&bytes,limits(),&b).unwrap().rgba(),&[10,20,30,0,40,50,60,255]);
        assert_eq!(b.used(),0);
    }
    #[test]
    fn truncation_crc_trailing_and_apng_rejected(){
        let b=budget();
        let input=png(ColorType::Rgb,BitDepth::Eight,1,1,&[1,2,3]);
        for n in 0..input.len(){assert!(decode_png(&input[..n],limits(),&b).is_err());}
        let mut damaged=input.clone();damaged[29]^=1;
        assert!(decode_png(&damaged,limits(),&b).is_err());
        let mut trailing=input.clone();trailing.push(0);
        assert!(decode_png(&trailing,limits(),&b).is_err());
        let mut chunk=vec![0,0,0,8,b'a',b'c',b'T',b'L',0,0,0,1,0,0,0,0];
        chunk.extend_from_slice(&crc32(&chunk[4..]).to_be_bytes());
        let mut animated=input.clone();animated.splice(33..33,chunk);
        assert!(matches!(decode_png(&animated,limits(),&b),Err(ImportError::Unsupported)));
        assert_eq!(b.used(),0);
    }
    #[test]
    fn input_dimensions_pixels_and_budget_limits(){
        let b=budget();
        let input=png(ColorType::Rgb,BitDepth::Eight,2,2,&[1;12]);
        for l in [PngLimits{max_input_bytes:1,..limits()},
            PngLimits{max_dimension:1,..limits()},PngLimits{max_pixels:3,..limits()}]{
            assert!(matches!(decode_png(&input,l,&b),Err(ImportError::Limit)));
        }
        let small=Budget::new(limits().decoder_bytes);
        assert!(matches!(decode_png(&input,limits(),&small),Err(ImportError::Budget(_))));
        assert_eq!(small.used(),0);
        assert_eq!(b.used(),0);
    }
    #[test]
    fn assets_import_duplicate_and_capacity_release(){
        let b=budget();
        let input=png(ColorType::Rgb,BitDepth::Eight,1,1,&[11,22,33]);
        let mut assets=Assets::new(b.clone(),1);
        import_png(&mut assets,TextureId(1),&input,limits(),&b).unwrap();
        assert_eq!(assets.texture(TextureId(1)).unwrap().rgba(),&[11,22,33,255]);
        assert_eq!(b.used(),4);
        assert!(matches!(import_png(&mut assets,TextureId(1),&input,limits(),&b),
            Err(ImportError::Asset(AssetError::Duplicate))));
        assert!(matches!(import_png(&mut assets,TextureId(2),&input,limits(),&b),
            Err(ImportError::Asset(AssetError::Capacity))));
        assert_eq!(b.used(),4);
        drop(assets);assert_eq!(b.used(),0);
    }
}

//! Bounded Radiance RGBE (.hdr) decoder for standard -Y +X panoramas.
use oe_core::{budget::Budget,environment::Radiance};
fn line<'a>(bytes:&'a [u8],at:&mut usize)->Result<&'a str,String>{
    let tail=bytes.get(*at..).ok_or("HDR header truncated")?;
    let n=tail.iter().position(|b|*b==b'\n').ok_or("HDR header truncated")?;
    if n>4096{return Err("HDR header line too long".into());}
    *at+=n+1;std::str::from_utf8(&tail[..n]).map(str::trim_end).map_err(|e|e.to_string())
}
pub fn decode_rgbe(bytes:&[u8],budget:&Budget)->Result<Radiance,String>{
    let mut at=0;
    if !matches!(line(bytes,&mut at)?,"#?RADIANCE"|"#?RGBE"){return Err("Not a Radiance HDR file".into());}
    let mut format=false;
    loop{let l=line(bytes,&mut at)?;if l.is_empty(){break;}if l=="FORMAT=32-bit_rle_rgbe"{format=true;}}
    if !format{return Err("Unsupported HDR format".into());}
    let dims=line(bytes,&mut at)?.split_whitespace().collect::<Vec<_>>();
    if dims.len()!=4||dims[0]!="-Y"||dims[2]!="+X"{return Err("Unsupported HDR orientation".into());}
    let h=dims[1].parse::<u32>().map_err(|e|e.to_string())?;
    let w=dims[3].parse::<u32>().map_err(|e|e.to_string())?;
    if w==0||h==0{return Err("Invalid HDR size".into());}
    let n=(w as usize).checked_mul(h as usize).ok_or("HDR size overflow")?;
    let _scratch=budget.reserve(n.checked_mul(4).ok_or("HDR size overflow")?).map_err(|e|format!("{e:?}"))?;
    let mut raw=Vec::<[u8;4]>::new();raw.try_reserve_exact(n).map_err(|e|e.to_string())?;raw.resize(n,[0;4]);
    for y in 0..h as usize{
        let head=bytes.get(at..at.checked_add(4).ok_or("HDR offset overflow")?).ok_or("HDR truncated")?;
        if (8..=32767).contains(&w)&&head[0]==2&&head[1]==2&&head[2]&128==0{
            if u32::from(u16::from_be_bytes([head[2],head[3]]))!=w{return Err("HDR scanline width mismatch".into());}
            at+=4;
            for channel in 0..4{
                let mut x=0usize;
                while x<w as usize{
                    let code=*bytes.get(at).ok_or("HDR run truncated")?;at+=1;
                    if code==0{return Err("Invalid HDR run".into());}
                    let run=if code>128{usize::from(code-128)}else{usize::from(code)};
                    if x+run>w as usize{return Err("HDR run exceeds scanline".into());}
                    if code>128{let value=*bytes.get(at).ok_or("HDR run truncated")?;at+=1;for i in x..x+run{raw[y*w as usize+i][channel]=value;}}
                    else{let end=at.checked_add(run).ok_or("HDR offset overflow")?;let data=bytes.get(at..end).ok_or("HDR literals truncated")?;for (i,value) in data.iter().enumerate(){raw[y*w as usize+x+i][channel]=*value;}at=end;}
                    x+=run;
                }
            }
        }else{
            for x in 0..w as usize{
                let end=at.checked_add(4).ok_or("HDR offset overflow")?;
                let p:[u8;4]=bytes.get(at..end).ok_or("HDR truncated")?.try_into().unwrap();
                if p[..3]==[1,1,1]{return Err("Legacy RGBE repeat encoding unsupported".into());}
                raw[y*w as usize+x]=p;at=end;
            }
        }
    }
    Radiance::generate(w,h,budget,|x,y|{
        let p=raw[y as usize*w as usize+x as usize];
        let f=if p[3]==0{0.}else{2f32.powi(i32::from(p[3])-136)};
        [f32::from(p[0])*f,f32::from(p[1])*f,f32::from(p[2])*f,1.]
    }).map_err(|e|format!("{e:?}"))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn linear_hdr_preserves_values_above_one(){
        let b=Budget::new(1024);let mut src=b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 8\n".to_vec();
        src.extend([2,2,0,8,136,128,136,64,136,32,136,132]);
        let img=decode_rgbe(&src,&b).unwrap();assert_eq!(img.pixels()[0],[8.,4.,2.,1.]);drop(img);assert_eq!(b.used(),0);
        src.pop();assert!(decode_rgbe(&src,&b).is_err());assert_eq!(b.used(),0);
    }
}

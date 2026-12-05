//! Fixed-size diagnostic overlay. Four-by-six bitmap glyphs, no font assets.
use oe_core::input::FrameReport;

/// Uniform layout: vec4 header followed by eight vec4 glyph groups.
/// Two rows of sixteen glyphs. Each glyph has 24 row-major bits.
#[derive(Clone,Copy,Debug)]
pub struct HudText { words:[u32;36] }
impl HudText{
    pub const fn disabled()->Self{Self{words:[0;36]}}
    pub fn telemetry(report:Option<FrameReport>)->Self{
        let mut hud=Self::disabled();hud.words[0]=1;
        match report{
            Some(r)=>{
                let bounded=|n:f64|if n.is_finite(){n.clamp(0.,9999.9)}else{0.};
                hud.line(0,&format!("FPS {:.1}",bounded(r.fps)));
                hud.line(1,&format!("MS  {:.1}",bounded(r.mean_work_ms)));
            }
            None=>{hud.line(0,"FPS --.-");hud.line(1,"MS  --.-");}
        }
        hud
    }
    fn line(&mut self,row:usize,text:&str){
        for (i,b) in text.bytes().take(16).enumerate(){self.words[4+row*16+i]=glyph(b);}
    }
    pub(super) fn words(&self)->&[u32;36]{&self.words}
}
fn glyph(c:u8)->u32{
    // Leftmost column is bit zero of each four-bit row.
    let rows:[u8;6]=match c{
        b'0'=>[6,9,9,9,9,6], b'1'=>[2,3,2,2,2,7],
        b'2'=>[6,9,8,4,2,15], b'3'=>[7,8,6,8,8,7],
        b'4'=>[9,9,15,8,8,8], b'5'=>[15,1,7,8,9,6],
        b'6'=>[6,1,7,9,9,6], b'7'=>[15,8,4,2,2,2],
        b'8'=>[6,9,6,9,9,6], b'9'=>[6,9,9,14,8,6],
        b'F'=>[15,1,7,1,1,1], b'P'=>[7,9,9,7,1,1],
        b'S'=>[14,1,6,8,8,7], b'M'=>[9,15,15,9,9,9],
        b'.'=>[0,0,0,0,0,2], b'-'=>[0,0,15,0,0,0],
        _=>[0;6],
    };
    rows.into_iter().enumerate().fold(0,|bits,(i,row)|bits|(u32::from(row)<<(i*4)))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn telemetry_is_bounded_and_encoded(){
        let h=HudText::telemetry(Some(FrameReport{presented:30,fps:30.,mean_work_ms:12.5,max_work_ms:20.}));
        assert_eq!(h.words[0],1);
        assert_eq!(h.words[4],glyph(b'F'));
        assert_eq!(h.words[8],glyph(b'3'));
        assert_eq!(h.words[20],glyph(b'M'));
        assert_eq!(h.words[24],glyph(b'1'));
        assert_eq!(h.words[31],0);
        assert!(h.words[4..].iter().all(|&w|w<=0x00ff_ffff));
        assert_eq!(HudText::disabled().words,[0;36]);
        assert_ne!(HudText::telemetry(None).words[8],0);
    }
    #[test]
    fn nonfinite_and_extreme_values_stay_in_fixed_storage(){
        let h=HudText::telemetry(Some(FrameReport{presented:0,fps:f64::NAN,
            mean_work_ms:f64::MAX,max_work_ms:0.}));
        assert_eq!(h.words[8],glyph(b'0'));
        assert_eq!(h.words[24],glyph(b'9'));
        assert_eq!(h.words[29],glyph(b'9'));
    }
}

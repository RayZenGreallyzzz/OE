//! Content-based format routing. Recognition is not a promise of full support.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Format{Png,Glb,Unknown}
pub fn detect(bytes:&[u8])->Format{
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n"){Format::Png}
    else if bytes.starts_with(b"glTF"){Format::Glb}
    else{Format::Unknown}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn magic_not_extension(){
        assert_eq!(detect(b"\x89PNG\r\n\x1a\n"),Format::Png);
        assert_eq!(detect(b"glTF"),Format::Glb);
        for b in [b"model.glb".as_slice(),b"\x89PNG",b""]{assert_eq!(detect(b),Format::Unknown);}
    }
}

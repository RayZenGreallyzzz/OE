//! App-private library of validated original asset bytes, independent of RAM.
use std::{fs,io::{self,Write},path::{Path,PathBuf},sync::atomic::{AtomicU64,Ordering},time::{SystemTime,UNIX_EPOCH}};
static SEQ:AtomicU64=AtomicU64::new(0);
/// Save exactly the bytes successfully decoded by the worker. No provider
/// path is reused as a destination. A partial copy is never listed.
pub fn store(root:&Path,name:&str,extension:&str,bytes:&[u8])->io::Result<PathBuf>{
    if !oe_import::static_mesh::is_mesh_extension(extension)&&!oe_import::raster::is_image_extension(extension){return Err(io::Error::new(io::ErrorKind::InvalidInput,"unsupported library type"));}
    fs::create_dir_all(root)?;
    let clean:String=name.chars().map(|c|if c.is_ascii_alphanumeric()||matches!(c,'-'|'_'|'.'){c}else{'_'}).take(80).collect();
    let time=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let n=SEQ.fetch_add(1,Ordering::Relaxed);
    let dest=root.join(format!("{time}-{}-{n}-{clean}.{extension}",std::process::id()));
    let temp=dest.with_extension("part");
    if dest.exists(){return Err(io::Error::new(io::ErrorKind::AlreadyExists,"asset identifier collision"));}
    let mut file=fs::OpenOptions::new().create_new(true).write(true).open(&temp)?;
    let result=(||{file.write_all(bytes)?;file.sync_all()?;drop(file);fs::rename(&temp,&dest)})();
    if let Err(e)=result{let _=fs::remove_file(&temp);return Err(e);}
    Ok(dest)
}
pub fn scan(root:&Path)->io::Result<Vec<PathBuf>>{
    let dir=match fs::read_dir(root){Ok(d)=>d,Err(e) if e.kind()==io::ErrorKind::NotFound=>return Ok(Vec::new()),Err(e)=>return Err(e)};
    let mut paths=Vec::new();
    for entry in dir{
        let e=entry?;
        if e.file_type()?.is_file()&&e.path().extension().and_then(|s|s.to_str()).is_some_and(|s|oe_import::static_mesh::is_mesh_extension(s)||oe_import::raster::is_image_extension(s)){
            paths.try_reserve(1).map_err(|e|io::Error::new(io::ErrorKind::Other,e.to_string()))?;
            paths.push(e.path());
        }
    }
    paths.sort();Ok(paths)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn originals_survive_restart_and_collisions(){
        let root=std::env::temp_dir().join(format!("oe-library-test-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);
        let a=store(&root,"../../unsafe.png","png",b"first").unwrap();
        let b=store(&root,"../../unsafe.png","png",b"second").unwrap();
        assert_ne!(a,b);assert_eq!(a.parent(),Some(root.as_path()));assert_eq!(fs::read(&a).unwrap(),b"first");
        fs::write(root.join("unfinished.part"),b"partial").unwrap();
        assert_eq!(scan(&root).unwrap().len(),2);assert_eq!(fs::read(&b).unwrap(),b"second");
        assert!(store(&root,"x","exe",b"bad").is_err());fs::remove_dir_all(root).unwrap();
    }
}

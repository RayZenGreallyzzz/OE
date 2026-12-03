//! Versioned, bounded local project slots. No external paths or executable data.
use oe_core::{math::Vec3,playground::{DemoSnapshot,BALLS}};
use std::{fs,io::{self,Read,Write},path::{Path,PathBuf}};
const MAGIC:&[u8;8]=b"OEPROJ01";
const SIZE:usize=8+3+4+BALLS*24+5*28+4;
#[derive(Debug,Clone,Copy,PartialEq)]
pub struct Project{
    pub scene:DemoSnapshot,
    // Five fixed-time keys: position XYZ, scale XYZ, Z angle.
    pub keys:[[f32;7];5],
    pub linear:bool,pub looping:bool,
}
impl Project{
    pub fn valid(&self)->bool{
        self.scene.valid()&&self.keys.iter().all(|k|
            k[..3].iter().all(|x|(-3.0..=3.).contains(x))&&
            k[3..6].iter().all(|x|(0.1..=1.5).contains(x))&&
            (-std::f32::consts::TAU..=std::f32::consts::TAU).contains(&k[6]))
    }
    fn encode(&self)->io::Result<Vec<u8>>{
        if !self.valid(){return Err(invalid());}
        let mut b=Vec::with_capacity(SIZE);
        b.extend_from_slice(MAGIC);
        b.extend([self.scene.arena as u8,self.linear as u8,self.looping as u8]);
        b.extend(self.scene.friction.to_le_bytes());
        for v in self.scene.positions.iter().chain(self.scene.velocities.iter()){
            for x in [v.x,v.y,v.z]{b.extend(x.to_le_bytes());}
        }
        for k in self.keys{for x in k{b.extend(x.to_le_bytes());}}
        let sum=checksum(&b);b.extend(sum.to_le_bytes());
        Ok(b)
    }
    fn decode(b:&[u8])->io::Result<Self>{
        if b.len()!=SIZE||&b[..8]!=MAGIC||b[8..11].iter().any(|x|*x>1)||
            checksum(&b[..SIZE-4])!=u32::from_le_bytes(b[SIZE-4..].try_into().unwrap()){
            return Err(invalid());
        }
        let mut i=11;
        let mut read=||{let v=f32::from_le_bytes(b[i..i+4].try_into().unwrap());i+=4;v};
        let friction=read();
        let positions=std::array::from_fn(|_|Vec3::new(read(),read(),read()));
        let velocities=std::array::from_fn(|_|Vec3::new(read(),read(),read()));
        let keys=std::array::from_fn(|_|std::array::from_fn(|_|read()));
        let p=Self{scene:DemoSnapshot{positions,velocities,friction,arena:b[8]==1},keys,linear:b[9]==1,looping:b[10]==1};
        if !p.valid(){return Err(invalid());}Ok(p)
    }
}
fn invalid()->io::Error{io::Error::new(io::ErrorKind::InvalidData,"invalid or unsupported OE project")}
/// FNV-1a detects accidental corruption, not authentication.
fn checksum(b:&[u8])->u32{b.iter().fold(2166136261u32,|h,v|(h^u32::from(*v)).wrapping_mul(16777619))}
pub fn slot_path(root:&Path,slot:usize)->io::Result<PathBuf>{
    if !(1..=3).contains(&slot){return Err(invalid());}
    Ok(root.join(format!("project-{slot}.oep")))
}
pub fn save(root:&Path,slot:usize,p:&Project)->io::Result<()>{
    let bytes=p.encode()?;
    let path=slot_path(root,slot)?;
    fs::create_dir_all(root)?;
    let temp=path.with_extension(format!("{}.tmp",std::process::id()));
    // Single Studio writer; never overwrite another writer's temp file.
    let mut f=fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
    let result=(||{f.write_all(&bytes)?;f.sync_all()?;drop(f);fs::rename(&temp,&path)})();
    if result.is_err(){let _=fs::remove_file(&temp);}
    result
}
pub fn load(root:&Path,slot:usize)->io::Result<Project>{
    let mut bytes=Vec::with_capacity(SIZE+1);
    fs::File::open(slot_path(root,slot)?)?.take((SIZE+1) as u64).read_to_end(&mut bytes)?;
    Project::decode(&bytes)
}
#[cfg(test)]
mod tests{
    use super::*;
    fn demo()->Project{Project{scene:oe_core::playground::Playground::new().unwrap().snapshot(),
        keys:[[0.,1.,0.,0.5,0.5,0.5,0.];5],linear:true,looping:false}}
    #[test]fn codec_roundtrip_and_corruption(){
        let p=demo();let mut bytes=p.encode().unwrap();assert_eq!(bytes.len(),SIZE);
        assert_eq!(Project::decode(&bytes).unwrap(),p);
        for n in [0,8,30,SIZE-1]{bytes[n]^=1;assert!(Project::decode(&bytes).is_err());bytes[n]^=1;}
        assert!(Project::decode(&bytes[..SIZE-1]).is_err());
        bytes.push(0);assert!(Project::decode(&bytes).is_err());
        let mut bad=p;bad.keys[0][0]=f32::NAN;assert!(bad.encode().is_err());
    }
    #[test]fn real_scene_and_animation_file_roundtrip(){
        use oe_core::{budget::Budget,playground::Playground};
        use crate::timeline::Timeline;
        use std::time::Duration;
        let root=std::env::temp_dir().join(format!("oe-project-integration-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);
        let budget=Budget::new(64*1024);
        let mut scene=Playground::new().unwrap();
        scene.set_contacts(0.72,true).unwrap();
        scene.advance(Duration::from_millis(50),&budget).unwrap();
        let timeline=Timeline::new(&budget);
        let mut p=Project{scene:scene.snapshot(),keys:timeline.export_keys(),linear:false,looping:false};
        p.keys[2][0]=2.5;
        save(&root,3,&p).unwrap();
        let read=load(&root,3).unwrap();
        let rebuilt_scene=Playground::from_snapshot(read.scene).unwrap();
        let rebuilt_timeline=Timeline::from_project(&read,&budget).unwrap();
        assert_eq!(rebuilt_scene.snapshot(),p.scene);
        assert_eq!(rebuilt_timeline.export_keys(),p.keys);
        assert!(!rebuilt_timeline.linear()&&!rebuilt_timeline.looping());
        drop(timeline);drop(rebuilt_timeline);assert_eq!(budget.used(),0);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]fn slots_replace_and_invalid_save_preserves_file(){
        let root=std::env::temp_dir().join(format!("oe-project-test-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);
        let mut p=demo();save(&root,1,&p).unwrap();assert_eq!(load(&root,1).unwrap(),p);
        p.scene.friction=0.8;save(&root,1,&p).unwrap();assert_eq!(load(&root,1).unwrap(),p);
        let mut bad=p;bad.scene.friction=2.;assert!(save(&root,1,&bad).is_err());
        assert_eq!(load(&root,1).unwrap(),p);
        assert!(load(&root,2).is_err());assert!(save(&root,0,&p).is_err());
        fs::write(slot_path(&root,2).unwrap(),vec![0;SIZE+1]).unwrap();assert!(load(&root,2).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}

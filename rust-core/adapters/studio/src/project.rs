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
    write_slot(root,slot,&p.encode()?)
}
fn write_slot(root:&Path,slot:usize,bytes:&[u8])->io::Result<()>{
    let path=slot_path(root,slot)?;
    fs::create_dir_all(root)?;
    let temp=path.with_extension(format!("{}.tmp",std::process::id()));
    // Single Studio writer; never overwrite another writer's temp file.
    let mut f=fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
    let result=(||{f.write_all(bytes)?;f.sync_all()?;drop(f);fs::rename(&temp,&path)})();
    if result.is_err(){let _=fs::remove_file(&temp);}
    result
}
pub fn load(root:&Path,slot:usize)->io::Result<Project>{
    let mut bytes=Vec::with_capacity(SIZE+1);
    fs::File::open(slot_path(root,slot)?)?.take((SIZE+1) as u64).read_to_end(&mut bytes)?;
    Project::decode(&bytes)
}
// V2 wraps the V1 payload and editable scene records in one atomic file.
use crate::scene_editor::{Record,MaterialSpec,MAX_OBJECTS};
const MAGIC2:&[u8;8]=b"OEPROJ02";
const MAGIC3:&[u8;8]=b"OEPROJ03";
const MAGIC4:&[u8;8]=b"OEPROJ04";
const MAGIC5:&[u8;8]=b"OEPROJ05";
const MAGIC6:&[u8;8]=b"OEPROJ06";
const MAGIC7:&[u8;8]=b"OEPROJ07";
const MAX_FULL:usize=8+SIZE+1+4+MAX_OBJECTS*(8+2+240+28+1+4+2+240+2+2+240+2)+4;
pub fn save_full(root:&Path,slot:usize,p:&Project,editable:bool,records:&[Record])->io::Result<()>{
    write_slot(root,slot,&encode_full(p,editable,records,7)?)
}
fn encode_full(p:&Project,editable:bool,records:&[Record],version:u8)->io::Result<Vec<u8>>{
    if records.len()>MAX_OBJECTS{return Err(invalid());}
    let mut ids=std::collections::BTreeSet::new();
    let mut b=Vec::new();b.extend(match version{2=>MAGIC2,3=>MAGIC3,4=>MAGIC4,5=>MAGIC5,6=>MAGIC6,7=>MAGIC7,_=>return Err(invalid())});b.extend(p.encode()?);b.push(editable as u8);
    b.extend((records.len() as u32).to_le_bytes());
    for r in records{
        if !r.valid()||!ids.insert(r.id){return Err(invalid());}
        b.extend(r.id.to_le_bytes());b.extend((r.source.len() as u16).to_le_bytes());b.extend(r.source.as_bytes());
        for x in r.position.into_iter().chain([r.yaw]).chain(r.scale){b.extend(x.to_le_bytes());}
        if version>=3{
            b.push(r.material.tint.is_some() as u8);
            if let Some(tint)=r.material.tint{b.extend(tint);}
            let texture=r.material.texture.as_deref().unwrap_or("");
            b.extend((texture.len() as u16).to_le_bytes());b.extend(texture.as_bytes());
            if version>=4{b.extend([r.material.surface.metallic,r.material.surface.roughness]);}
            else if r.material.surface!=Default::default(){return Err(invalid());}
            if version>=5{
                let name=r.material.normal_map.as_deref().unwrap_or("");b.extend((name.len() as u16).to_le_bytes());b.extend(name.as_bytes());
            }else if r.material.normal_map.is_some(){return Err(invalid());}
            use oe_core::assets::AlphaMode;
            if version>=6{b.push(match r.material.alpha{AlphaMode::Opaque=>0,AlphaMode::Mask=>1,AlphaMode::Blend=>2});}
            else if r.material.alpha!=AlphaMode::Mask{return Err(invalid());}
            if version>=7{b.push(r.material.emission);}else if r.material.emission!=0{return Err(invalid());}
        }else if r.material!=MaterialSpec::default(){return Err(invalid());}
    }
    let sum=checksum(&b);b.extend(sum.to_le_bytes());Ok(b)
}
fn take<'a>(b:&mut &'a [u8],n:usize)->io::Result<&'a [u8]>{
    if b.len()<n{return Err(invalid());}
    let (head,tail)=b.split_at(n);*b=tail;Ok(head)
}
pub fn load_full(root:&Path,slot:usize)->io::Result<(Project,bool,Vec<Record>)>{
    let mut bytes=Vec::new();
    fs::File::open(slot_path(root,slot)?)?.take((MAX_FULL+1) as u64).read_to_end(&mut bytes)?;
    if bytes.starts_with(MAGIC){return Ok((Project::decode(&bytes)?,false,Vec::new()));}
    let v7=bytes.starts_with(MAGIC7);
    let v6=v7||bytes.starts_with(MAGIC6);
    let v5=v6||bytes.starts_with(MAGIC5);
    let v4=v5||bytes.starts_with(MAGIC4);
    let v3=v4||bytes.starts_with(MAGIC3);
    if bytes.len()>MAX_FULL||bytes.len()<8+SIZE+1+4+4||!(v3||bytes.starts_with(MAGIC2)){return Err(invalid());}
    let end=bytes.len()-4;
    if checksum(&bytes[..end])!=u32::from_le_bytes(bytes[end..].try_into().unwrap()){return Err(invalid());}
    let mut b=&bytes[8..end];
    let p=Project::decode(take(&mut b,SIZE)?)?;
    let mode=take(&mut b,1)?[0];if mode>1{return Err(invalid());}
    let count=u32::from_le_bytes(take(&mut b,4)?.try_into().unwrap()) as usize;
    if count>MAX_OBJECTS{return Err(invalid());}
    let mut records=Vec::new();records.try_reserve_exact(count).map_err(|_|invalid())?;
    let mut ids=std::collections::BTreeSet::new();
    for _ in 0..count{
        let id=u64::from_le_bytes(take(&mut b,8)?.try_into().unwrap());
        let len=u16::from_le_bytes(take(&mut b,2)?.try_into().unwrap()) as usize;
        if len>240{return Err(invalid());}
        let source=std::str::from_utf8(take(&mut b,len)?).map_err(|_|invalid())?.to_owned();
        let mut values=[0f32;7];for x in &mut values{*x=f32::from_le_bytes(take(&mut b,4)?.try_into().unwrap());}
        let material=if v3{
            let tint=match take(&mut b,1)?[0]{
                0=>None,1=>Some(take(&mut b,4)?.try_into().unwrap()),_=>return Err(invalid()),
            };
            let len=u16::from_le_bytes(take(&mut b,2)?.try_into().unwrap()) as usize;
            if len>240{return Err(invalid());}
            let texture=if len==0{None}else{Some(std::str::from_utf8(take(&mut b,len)?).map_err(|_|invalid())?.to_owned())};
            let surface=if v4{let p=take(&mut b,2)?;oe_gpu::graphics::PbrSurface{metallic:p[0],roughness:p[1]}}else{Default::default()};
            let normal_map=if v5{let n=u16::from_le_bytes(take(&mut b,2)?.try_into().unwrap()) as usize;if n>240{return Err(invalid());}if n==0{None}else{Some(std::str::from_utf8(take(&mut b,n)?).map_err(|_|invalid())?.to_owned())}}else{None};
            use oe_core::assets::AlphaMode;
            let alpha=if v6{match take(&mut b,1)?[0]{0=>AlphaMode::Opaque,1=>AlphaMode::Mask,2=>AlphaMode::Blend,_=>return Err(invalid())}}else{AlphaMode::Mask};
            let emission=if v7{take(&mut b,1)?[0]}else{0};
            MaterialSpec{tint,texture,surface,normal_map,alpha,emission}
        }else{MaterialSpec::default()};
        let r=Record{id,source,position:[values[0],values[1],values[2]],yaw:values[3],scale:[values[4],values[5],values[6]],material};
        if !r.valid()||!ids.insert(id){return Err(invalid());}records.push(r);
    }
    if !b.is_empty(){return Err(invalid());}Ok((p,mode==1,records))
}
#[cfg(test)]
mod tests{
    use super::*;
    fn demo()->Project{Project{scene:oe_core::playground::Playground::new().unwrap().snapshot(),
        keys:[[0.,1.,0.,0.5,0.5,0.5,0.];5],linear:true,looping:false}}
    #[test]fn v2_scene_roundtrip_and_legacy_compatibility(){
        let root=std::env::temp_dir().join(format!("oe-project-v2-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);
        let p=demo();save(&root,1,&p).unwrap();assert_eq!(load_full(&root,1).unwrap(),(p,false,Vec::new()));
        let r=Record{id:99,source:"asset.glb".into(),position:[1.,2.,3.],yaw:0.5,scale:[1.,2.,3.],material:MaterialSpec::default()};
        write_slot(&root,1,&encode_full(&p,true,&[r.clone()],2).unwrap()).unwrap();
        assert_eq!(load_full(&root,1).unwrap(),(p,true,vec![r.clone()]));
        save_full(&root,1,&p,true,&[r.clone()]).unwrap();
        assert_eq!(load_full(&root,1).unwrap(),(p,true,vec![r.clone()]));
        assert!(save_full(&root,1,&p,true,&[r.clone(),r.clone()]).is_err());
        assert_eq!(load_full(&root,1).unwrap(),(p,true,vec![r]));
        let path=slot_path(&root,1).unwrap();let mut bytes=fs::read(&path).unwrap();bytes[20]^=1;
        fs::write(&path,bytes).unwrap();assert!(load_full(&root,1).is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]fn v2_png_source_and_transform_roundtrip(){
        let root=std::env::temp_dir().join(format!("oe-project-sprite-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);
        let p=demo();let r=Record{id:1,source:"asset.png".into(),position:[1.,2.,3.],yaw:1.2,scale:[2.,3.,1.],material:MaterialSpec::default()};
        save_full(&root,1,&p,true,&[r.clone()]).unwrap();
        assert_eq!(load_full(&root,1).unwrap(),(p,true,vec![r.clone()]));
        let mut invalid_record=r;invalid_record.source="../asset.png".into();
        assert!(save_full(&root,1,&p,true,&[invalid_record]).is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]fn v3_material_roundtrip_and_invalid_reference(){
        let root=std::env::temp_dir().join(format!("oe-project-material-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);
        let p=demo();
        let r=Record{id:42,source:"cube".into(),position:[0.,1.,0.],yaw:0.,scale:[1.;3],
            material:MaterialSpec{tint:Some([10,20,30,128]),texture:Some("stone.png".into()),..MaterialSpec::default()}};
        save_full(&root,1,&p,true,&[r.clone()]).unwrap();
        assert_eq!(&fs::read(slot_path(&root,1).unwrap()).unwrap()[..8],MAGIC7);
        assert_eq!(load_full(&root,1).unwrap(),(p,true,vec![r.clone()]));
        write_slot(&root,1,&encode_full(&p,true,&[r.clone()],3).unwrap()).unwrap();
        assert_eq!(load_full(&root,1).unwrap(),(p,true,vec![r.clone()]));
        let mut r=r;r.material.surface=oe_gpu::graphics::PbrSurface{metallic:200,roughness:42};
        save_full(&root,1,&p,true,&[r.clone()]).unwrap();
        assert_eq!(load_full(&root,1).unwrap(),(p,true,vec![r.clone()]));
        write_slot(&root,1,&encode_full(&p,true,&[r.clone()],4).unwrap()).unwrap();
        assert_eq!(load_full(&root,1).unwrap(),(p,true,vec![r.clone()]));
        r.material.normal_map=Some("normal.png".into());
        save_full(&root,1,&p,true,&[r.clone()]).unwrap();
        assert_eq!(load_full(&root,1).unwrap(),(p,true,vec![r.clone()]));
        write_slot(&root,1,&encode_full(&p,true,&[r.clone()],5).unwrap()).unwrap();
        assert_eq!(load_full(&root,1).unwrap(),(p,true,vec![r.clone()]));
        r.material.alpha=oe_core::assets::AlphaMode::Blend;
        save_full(&root,1,&p,true,&[r.clone()]).unwrap();
        assert_eq!(load_full(&root,1).unwrap(),(p,true,vec![r.clone()]));
        write_slot(&root,1,&encode_full(&p,true,&[r.clone()],6).unwrap()).unwrap();
        assert_eq!(load_full(&root,1).unwrap(),(p,true,vec![r.clone()]));
        r.material.emission=200;
        save_full(&root,1,&p,true,&[r.clone()]).unwrap();
        assert_eq!(load_full(&root,1).unwrap(),(p,true,vec![r.clone()]));
        let mut bad=r.clone();bad.material.normal_map=Some("../normal.png".into());
        assert!(save_full(&root,1,&p,true,&[bad]).is_err());
        assert_eq!(load_full(&root,1).unwrap(),(p,true,vec![r]));
        fs::remove_dir_all(root).unwrap();
    }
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

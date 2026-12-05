//! One bounded worker at a time. Imported geometry/pixels remain resident.
use std::{collections::VecDeque,fs,io::{Read},path::{Path,PathBuf},sync::mpsc,thread,time::Duration};
use oe_core::budget::Budget;
use oe_import::{ImportedImage,PngLimits,decode_png,glb::{ImportedMesh,GlbLimits,decode_glb_asset},registry::{self,Format}};
use eframe::egui::{self,Color32,TextureHandle,TextureOptions};
use crate::locale::Language;
// Test profile: no arbitrary file-count or 4 MiB input cap.
// All decoder input and resident data share a cooperative memory budget.
const MEMORY:usize=256*1024*1024;
enum Asset{Image(ImportedImage),Mesh(ImportedMesh)}
struct Entry{name:String,result:Result<Asset,String>,saved:Option<PathBuf>}
struct Loaded{asset:Asset,saved:Option<PathBuf>}
fn read_asset(path:&Path,budget:&Budget)->Result<Asset,String>{read_asset_store(path,budget,None).map(|v|v.asset)}
pub(crate) fn load_mesh(path:&Path,budget:&Budget)->Result<ImportedMesh,String>{
    match read_asset(path,budget)?{Asset::Mesh(m)=>Ok(m),_=>Err("Expected GLB mesh".into())}
}
pub(crate) fn load_image(path:&Path,budget:&Budget)->Result<ImportedImage,String>{
    match read_asset(path,budget)?{Asset::Image(i)=>Ok(i),_=>Err("Expected raster image".into())}
}
fn read_asset_store(path:&Path,budget:&Budget,library:Option<&Path>)->Result<Loaded,String>{
    let meta=fs::symlink_metadata(path).map_err(|e|e.to_string())?;
    if !meta.is_file(){return Err("Not a regular file".into());}
    let size=usize::try_from(meta.len()).map_err(|_|"File exceeds address space")?;
    let _input=budget.reserve(size).map_err(|e|format!("Insufficient import memory: {e:?}"))?;
    let mut b=Vec::new();b.try_reserve_exact(size).map_err(|e|e.to_string())?;
    b.resize(size,0);
    let mut file=fs::File::open(path).map_err(|e|e.to_string())?;
    file.read_exact(&mut b).map_err(|e|e.to_string())?;
    let mut extra=[0;1];
    if file.read(&mut extra).map_err(|e|e.to_string())?!=0{return Err("File changed during read".into());}
    let format=registry::detect(&b);
    let hint=path.extension().and_then(|s|s.to_str());
    let raster=if format==Format::Unknown{oe_import::raster::detect(&b,hint)}else{None};
    let static_mesh=if format==Format::Unknown&&raster.is_none(){oe_import::static_mesh::detect(&b,hint)}else{None};
    let asset=match format{
        Format::Png=>decode_png(&b,PngLimits{max_input_bytes:size,max_dimension:16384,max_pixels:budget.available()/8,decoder_bytes:16*1024*1024},budget)
            .map(Asset::Image).map_err(|e|format!("{e:?}")),
        Format::Glb=>decode_glb_asset(&b,GlbLimits{max_input_bytes:size,max_json_bytes:16*1024*1024,max_vertices:budget.available()/std::mem::size_of::<oe_core::assets::Vertex>(),max_indices:budget.available()/4,json_allowance:32*1024*1024},budget)
            .map(Asset::Mesh).map_err(|e|format!("{e:?}")),
        Format::Unknown=>match raster{
            Some(f)=>oe_import::raster::decode(&b,f,PngLimits{max_input_bytes:size,max_dimension:16384,max_pixels:budget.available()/8,decoder_bytes:32*1024*1024},budget).map(Asset::Image).map_err(|e|format!("{e:?}")),
            None=>match static_mesh{
                Some(f)=>oe_import::static_mesh::decode(&b,f,GlbLimits{max_input_bytes:size,max_vertices:budget.available()/std::mem::size_of::<oe_core::assets::Vertex>(),max_indices:budget.available()/4,..GlbLimits::default()},budget).map(Asset::Mesh).map_err(|e|format!("{e:?}")),
                None=>Err("Unsupported asset format".into()),
            },
        },
    }?;
    let saved=if let Some(root)=library{
        let extension=match format{Format::Png=>"png",Format::Glb=>"glb",Format::Unknown=>raster.and_then(oe_import::raster::extension).or_else(||static_mesh.map(oe_import::static_mesh::extension)).ok_or("Unsupported asset type")?};
        let name=path.file_name().unwrap_or_default().to_string_lossy();
        Some(crate::library::store(root,&name,extension,&b).map_err(|e|format!("Library save failed: {e}"))?)
    }else{None};
    Ok(Loaded{asset,saved})
}
pub struct Imports{
    budget:Budget,queue:VecDeque<(PathBuf,bool,bool)>,worker:Option<(String,bool,bool,mpsc::Receiver<Result<Loaded,String>>)>,place_ready:bool,
    entries:Vec<Entry>,selected:Option<usize>,texture:Option<TextureHandle>,model:Option<crate::model_preview::ModelPreview>,
    input:String,notice:String,owned_batch:Option<PathBuf>,inbox:Option<PathBuf>,
    library:Option<PathBuf>,library_files:Vec<PathBuf>,library_dirty:bool,page:usize,
}
impl Imports{
    pub fn new(inbox:Option<PathBuf>)->Self{let library=inbox.as_ref().and_then(|p|p.parent()).map(|p|p.join("library"));Self{budget:Budget::new(MEMORY),queue:VecDeque::new(),worker:None,place_ready:false,entries:Vec::new(),selected:None,texture:None,model:None,input:String::new(),notice:String::new(),owned_batch:None,inbox,library,library_files:Vec::new(),library_dirty:true,page:0}}
    pub fn enqueue(&mut self,paths:impl IntoIterator<Item=PathBuf>){
        for p in paths{
            if self.queue.try_reserve(1).is_err(){self.notice="Queue allocation failed".into();break;}
            self.queue.push_back((p,true,false));
        }
    }
    fn idle(&self)->bool{self.worker.is_none()&&self.queue.is_empty()}
    pub fn poll(&mut self,ctx:&egui::Context,visible:bool){
        if let Some((name,persist,place,rx))=&self.worker{
            let done=match rx.try_recv(){Ok(r)=>Some(r),Err(mpsc::TryRecvError::Empty)=>None,
                Err(mpsc::TryRecvError::Disconnected)=>Some(Err("Import worker stopped".into()))};
            if let Some(result)=done{
                self.library_dirty=true;
                let (result,saved)=match result{Ok(v)=>(Ok(v.asset),v.saved),Err(e)=>(Err(e),None)};
                let auto_place=*place&&result.is_ok();
                let auto_select=auto_place||(visible&&result.is_ok()&&(!*persist||self.selected.is_none()));
                if *place&&!auto_place{self.notice=result.as_ref().err().cloned().unwrap_or_default();}
                self.entries.push(Entry{name:name.clone(),result,saved});self.worker=None;
                if auto_select{self.select(self.entries.len()-1,ctx);}
                if auto_place{self.place_ready=true;}
            }
        }
        if self.idle(){
            if let Some(batch)=self.owned_batch.take(){
                if let Err(e)=fs::remove_dir_all(batch){self.notice=e.to_string();}
            }
            if visible{
                if let Some(batch)=self.inbox.as_ref().map(|p|p.join("ready-batch")).filter(|p|p.is_dir()){
                    if let Ok(dir)=fs::read_dir(&batch){
                        let mut paths=Vec::new();
                        for e in dir.flatten(){
                            if e.file_name()=="report.txt"{continue;}
                            if e.file_type().map_or(false,|t|t.is_file()){paths.push(e.path());}
                        }
                        paths.sort();
                        if let Ok(f)=fs::File::open(batch.join("report.txt")){
                            let mut report=String::new();let _=f.take(4096).read_to_string(&mut report);self.notice=report;
                        }
                        self.enqueue(paths);self.owned_batch=Some(batch);
                    }
                }
            }
        }
        if self.worker.is_none(){
            if let Some((path,persist,place))=self.queue.pop_front(){
                let name=path.file_name().unwrap_or_default().to_string_lossy().chars().take(200).collect::<String>();
                let budget=self.budget.clone();let (tx,rx)=mpsc::sync_channel(1);
                let library=if persist{self.library.clone()}else{None};
                match thread::Builder::new().name("oe-asset-import".into()).spawn(move||{
                    let result=read_asset_store(&path,&budget,library.as_deref()).map(|mut loaded|{
                        if !persist{loaded.saved=Some(path);}
                        loaded
                    });let _=tx.send(result);
                }){
                    Ok(_)=>self.worker=Some((name,persist,place,rx)),
                    Err(e)=>self.entries.push(Entry{name,result:Err(e.to_string()),saved:None}),
                }
            }
        }
        if visible&&self.idle()&&self.library_dirty{
            self.library_dirty=false;
            if let Some(root)=&self.library{
                match crate::library::scan(root){Ok(files)=>self.library_files=files,Err(e)=>self.notice=e.to_string()}
            }
        }
        if !self.idle()||self.owned_batch.is_some(){ctx.request_repaint_after(Duration::from_millis(100));}
        else if visible&&cfg!(target_os="android"){ctx.request_repaint_after(Duration::from_millis(500));}
    }
    pub(crate) fn budget(&self)->Budget{self.budget.clone()}
    pub(crate) fn library_root(&self)->Option<&Path>{self.library.as_deref()}
    pub(crate) fn selected_mesh(&self)->Option<(&str,&ImportedMesh)>{
        let e=self.entries.get(self.selected?)?;
        let name=e.saved.as_ref()?.file_name()?.to_str()?;
        match &e.result{Ok(Asset::Mesh(mesh))=>Some((name,mesh)),_=>None}
    }
    pub(crate) fn selected_image(&self)->Option<(&str,&ImportedImage)>{
        let e=self.entries.get(self.selected?)?;
        let name=e.saved.as_ref()?.file_name()?.to_str()?;
        match &e.result{Ok(Asset::Image(image))=>Some((name,image)),_=>None}
    }
    pub(crate) fn selected_name(&self)->Option<&str>{
        self.entries.get(self.selected?).map(|e|e.name.as_str())
    }
    fn select(&mut self,index:usize,ctx:&egui::Context){
        self.selected=Some(index);self.texture=None;self.model=None;
        if let Ok(Asset::Mesh(mesh))=&self.entries[index].result{self.model=Some(crate::model_preview::ModelPreview::new(mesh));}
        if let Ok(Asset::Image(image))=&self.entries[index].result{
            // Upload only a bounded thumbnail; full decoded pixels stay resident.
            let (w,h)=(image.width() as usize,image.height() as usize);
            let longest=w.max(h);
            let tw=(w*512/longest.max(512)).max(1);
            let th=(h*512/longest.max(512)).max(1);
            let mut rgba=Vec::with_capacity(tw*th*4);
            for y in 0..th{for x in 0..tw{
                let i=((y*h/th)*w+x*w/tw)*4;
                rgba.extend_from_slice(&image.rgba()[i..i+4]);
            }}
            self.texture=Some(ctx.load_texture("imported-image",egui::ColorImage::from_rgba_unmultiplied([tw,th],&rgba),TextureOptions::LINEAR));
        }
    }
    pub fn take_placement(&mut self)->bool{std::mem::take(&mut self.place_ready)}
    pub fn show(&mut self,ui:&mut egui::Ui,lang:Language)->bool{
        let mut add=false;
        ui.heading(lang.text("Batch import"));
        ui.label(lang.text("Raster images and static GLB / OBJ / STL geometry"));
        #[cfg(target_os="android")]
        if ui.add_enabled(self.idle()&&self.owned_batch.is_none(),egui::Button::new(lang.text("Select multiple files"))).clicked(){
            if let Err(e)=crate::android_picker::open(){self.notice=e;}
        }
        #[cfg(not(target_os="android"))]{
            ui.label(lang.text("Drop files here or enter one file path per line."));
            ui.add(egui::TextEdit::multiline(&mut self.input).desired_rows(3));
            if ui.button(lang.text("Add files to queue")).clicked(){
                let paths=self.input.lines().map(str::trim).filter(|s|!s.is_empty()).map(PathBuf::from).collect::<Vec<_>>();
                self.input.clear();self.enqueue(paths);
            }
        }
        ui.horizontal_wrapped(|ui|{
            if ui.button(lang.text("Cancel waiting files")).clicked(){let n=self.queue.len();self.queue.clear();self.notice=format!("{}: {n}",lang.text("Cancelled waiting files"));}
            if ui.add_enabled(self.idle(),egui::Button::new(lang.text("Clear imported assets"))).clicked(){
                self.entries.clear();self.texture=None;self.model=None;self.selected=None;self.notice.clear();
            }
        });
        let ok=self.entries.iter().filter(|e|e.result.is_ok()).count();
        ui.label(format!("{} {} | {} {} | {} {}",lang.text("Imported"),ok,lang.text("Failed"),self.entries.len()-ok,lang.text("Queued"),self.queue.len()));
        if let Some((name,_,_,_))=&self.worker{ui.label(format!("{}: {name}",lang.text("Importing")));ui.spinner();}
        ui.label(format!("{} {:.2}/{:.0} MiB",lang.text("Logical RAM"),self.budget.used() as f64/1048576.,self.budget.limit() as f64/1048576.));
        if !self.notice.is_empty(){ui.label(&self.notice);}
        let mut selected=None;
        for (i,e) in self.entries.iter().enumerate(){
            let details=match &e.result{Ok(Asset::Image(img))=>format!("{} {}×{}",lang.text("Image"),img.width(),img.height()),
                Ok(Asset::Mesh(m))=>format!("{} · {} {}{}",e.saved.as_ref().and_then(|p|p.extension()).and_then(|s|s.to_str()).unwrap_or("mesh").to_ascii_uppercase(),m.indices().len()/3,lang.text("Triangles"),if m.material_warning().is_some(){" ⚠"}else{""}),Err(e)=>e.clone()};
            if ui.selectable_label(self.selected==Some(i),format!("{} {} · {}",if e.result.is_ok(){"✓"}else{"×"},e.name,details)).clicked(){selected=Some(i);}
        }
        if let Some(i)=selected{self.select(i,ui.ctx());}
        if ui.add_enabled(self.selected_mesh().is_some()||self.selected_image().is_some(),egui::Button::new(lang.text("Add resource to scene"))).clicked(){add=true;}
        if let Some(t)=&self.texture{
            let s=t.size_vec2();let factor=(ui.available_width().min(320.)/s.x).min(260./s.y).min(1.);
            ui.add(egui::Image::new((t.id(),s*factor)));
        }
        if let (Some(model),Some(index))=(&mut self.model,self.selected){
            if let Ok(Asset::Mesh(mesh))=&self.entries[index].result{model.show(ui,lang,mesh,&self.budget);}
        }
        ui.separator();
        ui.heading(lang.text("Saved asset library"));
        ui.label(lang.text("Original files persist between launches. Open only needed assets."));
        if self.library.is_none(){ui.colored_label(Color32::GRAY,lang.text("Library unavailable"));}
        let count=self.library_files.len();
        ui.horizontal_wrapped(|ui|{
            ui.label(format!("{}: {count}",lang.text("Saved")));
            if ui.button(lang.text("Refresh library")).clicked(){self.library_dirty=true;ui.ctx().request_repaint();}
            if ui.add_enabled(self.page>0,egui::Button::new("<")).clicked(){self.page-=1;}
            if ui.add_enabled((self.page+1).saturating_mul(64)<count,egui::Button::new(">")).clicked(){self.page+=1;}
        });
        self.page=self.page.min(count.saturating_sub(1)/64);
        let mut open=None;
        for p in self.library_files.iter().skip(self.page*64).take(64){
            ui.horizontal_wrapped(|ui|{
                if ui.button(p.file_name().unwrap_or_default().to_string_lossy().into_owned()).clicked(){open=Some((p.clone(),false));}
                if ui.add_enabled(self.idle(),egui::Button::new(lang.text("Add to scene"))).clicked(){open=Some((p.clone(),true));}
            });
        }
        if let Some((p,place))=open{
            if self.queue.try_reserve(1).is_ok(){self.queue.push_back((p,false,place));ui.ctx().request_repaint();}
            else{self.notice="Queue allocation failed".into();}
        }
        ui.colored_label(Color32::GRAY,lang.text("Select an imported image or model, then add it to the scene."));
        add
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    const PNG:&[u8]=&[137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,1,0,0,0,1,8,6,0,0,0,31,21,196,137,0,0,0,13,73,68,65,84,120,156,99,120,61,81,227,63,0,6,179,2,164,103,21,220,18,0,0,0,0,73,69,78,68,174,66,96,130];
    fn glb_fixture()->Vec<u8>{
        let mut json=br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":66}],"bufferViews":[{"buffer":0,"byteLength":60,"byteStride":20},{"buffer":0,"byteOffset":60,"byteLength":6}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[-0.5,-0.5,0],"max":[0.5,0.5,0]},{"bufferView":0,"byteOffset":12,"componentType":5126,"count":3,"type":"VEC2"},{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}],"meshes":[{"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},"indices":2}]}]}"#.to_vec();
        while json.len()%4!=0{json.push(b' ');}
        let mut bin=Vec::new();
        for v in [[-0.5f32,-0.5,0.,0.,1.],[0.5,-0.5,0.,1.,1.],[0.,0.5,0.,0.5,0.]]{for x in v{bin.extend(x.to_le_bytes());}}
        for i in [0u16,1,2]{bin.extend(i.to_le_bytes());}
        while bin.len()%4!=0{bin.push(0);}
        let mut out=b"glTF".to_vec();out.extend(2u32.to_le_bytes());out.extend(((28+json.len()+bin.len()) as u32).to_le_bytes());
        out.extend((json.len() as u32).to_le_bytes());out.extend(b"JSON");out.extend(json);
        out.extend((bin.len() as u32).to_le_bytes());out.extend(b"BIN\0");out.extend(bin);out
    }
    #[test]fn library_direct_placement_and_bmp_scene_restore(){
        let root=std::env::temp_dir().join(format!("oe-bmp-scene-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);fs::create_dir_all(&root).unwrap();
        let path=root.join("test.bmp");
        // 1x1 uncompressed 24-bit BMP, red pixel plus row padding.
        let mut bmp=vec![0u8;58];bmp[..2].copy_from_slice(b"BM");
        bmp[2..6].copy_from_slice(&58u32.to_le_bytes());bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());bmp[18..22].copy_from_slice(&1u32.to_le_bytes());
        bmp[22..26].copy_from_slice(&1u32.to_le_bytes());bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
        bmp[28..30].copy_from_slice(&24u16.to_le_bytes());bmp[56]=255;
        fs::write(&path,&bmp).unwrap();
        let mut q=Imports::new(Some(root.join("inbox")));let ctx=egui::Context::default();
        let saved=read_asset_store(&path,&q.budget,q.library_root()).unwrap().saved.unwrap();
        q.queue.push_back((saved,false,true));
        for _ in 0..500{q.poll(&ctx,true);if q.idle(){break;}thread::sleep(Duration::from_millis(10));}
        assert!(q.idle());assert!(q.take_placement());assert!(!q.take_placement());
        let (name,image)=q.selected_image().unwrap();assert_eq!(image.rgba(),&[255,0,0,255]);
        let mut scene=crate::scene_editor::SceneEditor::new(q.budget());
        scene.add_image(name,image).unwrap();scene.focus_selected();
        let records=scene.records();
        let restored=crate::scene_editor::SceneEditor::restore(&records,q.library_root(),q.budget()).unwrap();
        assert_eq!(restored.records(),records);
        drop(restored);drop(scene);drop(q);fs::remove_dir_all(root).unwrap();
    }
    #[test]fn real_batch_continues_after_invalid_file(){
        let root=std::env::temp_dir().join(format!("oe-import-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);fs::create_dir_all(&root).unwrap();
        let a=root.join("a.bin");let b=root.join("b.png");let c=root.join("c.png");let d=root.join("d.glb");
        fs::write(&a,PNG).unwrap();fs::write(&b,b"bad").unwrap();fs::write(&c,PNG).unwrap();fs::write(&d,glb_fixture()).unwrap();
        let mut q=Imports::new(None);q.enqueue([a,b,d,c]);let ctx=egui::Context::default();
        for _ in 0..500{q.poll(&ctx,false);if q.idle(){break;}thread::sleep(Duration::from_millis(10));}
        assert!(q.idle());assert_eq!(q.entries.len(),4);assert!(q.entries[0].result.is_ok());assert!(q.entries[1].result.is_err());
        assert!(matches!(&q.entries[2].result,Ok(Asset::Mesh(m)) if m.indices()==[0,1,2]));
        if let Ok(Asset::Mesh(mesh))=&q.entries[2].result{assert!(crate::model_preview::ModelPreview::new(mesh).check_preview(mesh));}assert!(q.entries[3].result.is_ok());
        assert_eq!(q.budget.used(),8+3*std::mem::size_of::<oe_core::assets::Vertex>()+12);q.entries.clear();assert_eq!(q.budget.used(),0);fs::remove_dir_all(root).unwrap();
    }
    #[test]fn embedded_glb_texture_survives_scene_roundtrip(){
        let root=std::env::temp_dir().join(format!("oe-embedded-scene-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);fs::create_dir_all(&root).unwrap();
        let original=glb_fixture();
        let json_len=u32::from_le_bytes(original[12..16].try_into().unwrap()) as usize;
        let bin_at=20+json_len+8;
        let mut bin=original[bin_at..bin_at+66].to_vec();
        while bin.len()%4!=0{bin.push(0);}
        let start=bin.len();bin.extend_from_slice(PNG);let declared=bin.len();
        let mut json=std::str::from_utf8(&original[20..20+json_len]).unwrap().trim_end().to_owned();
        json=json.replace("\"byteLength\":66",&format!("\"byteLength\":{declared}"));
        json=json.replace("\"byteOffset\":60,\"byteLength\":6}]",&format!("\"byteOffset\":60,\"byteLength\":6}},{{\"buffer\":0,\"byteOffset\":{start},\"byteLength\":{}}}]",PNG.len()));
        json=json.replace("\"indices\":2}","\"indices\":2,\"material\":0}");
        json.pop();
        json.push_str(",\"images\":[{\"bufferView\":2,\"mimeType\":\"image/png\"}],\"textures\":[{\"source\":0}],\"materials\":[{\"pbrMetallicRoughness\":{\"baseColorTexture\":{\"index\":0},\"metallicFactor\":0.2,\"roughnessFactor\":0.8}}]}");
        let mut json=json.into_bytes();while json.len()%4!=0{json.push(b' ');}while bin.len()%4!=0{bin.push(0);}
        let mut bytes=b"glTF".to_vec();bytes.extend(2u32.to_le_bytes());bytes.extend(((28+json.len()+bin.len()) as u32).to_le_bytes());
        bytes.extend((json.len() as u32).to_le_bytes());bytes.extend(b"JSON");bytes.extend(json);
        bytes.extend((bin.len() as u32).to_le_bytes());bytes.extend(b"BIN\0");bytes.extend(bin);
        let input=root.join("textured.glb");let lib=root.join("library");fs::write(&input,bytes).unwrap();
        let budget=Budget::new(MEMORY);
        let loaded=read_asset_store(&input,&budget,Some(&lib)).unwrap();
        let source=loaded.saved.as_ref().unwrap().file_name().unwrap().to_str().unwrap();
        let Asset::Mesh(mesh)=&loaded.asset else{panic!("mesh fixture")};
        let mat=mesh.material().expect("embedded material");
        let color=mat.image.as_ref().unwrap().rgba();
        let mut scene=crate::scene_editor::SceneEditor::new(budget.clone());
        scene.add(source,Some(mesh)).unwrap();
        let records=scene.records();assert_eq!(records[0].material.surface.metallic,51);assert_eq!(records[0].material.surface.roughness,204);
        let frame=scene.test_frame();assert!(frame.rgba().chunks_exact(4).any(|p|p[..3]==color[..3]&&p[3]==255));drop(frame);
        drop(scene);drop(loaded);fs::remove_file(input).unwrap();
        let mut restored=crate::scene_editor::SceneEditor::restore(&records,Some(&lib),budget.clone()).unwrap();
        assert_eq!(restored.records(),records);
        let frame=restored.test_frame();assert!(frame.rgba().chunks_exact(4).any(|p|p!=[15,20,31,255]));drop(frame);
        drop(restored);assert_eq!(budget.used(),0);fs::remove_dir_all(root).unwrap();
    }
    #[test]fn obj_stl_library_scene_roundtrip(){
        let root=std::env::temp_dir().join(format!("oe-static-mesh-scene-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);fs::create_dir_all(&root).unwrap();
        let budget=Budget::new(MEMORY);let lib=root.join("library");
        let mut scene=crate::scene_editor::SceneEditor::new(budget.clone());
        for (name,bytes) in [("triangle.obj",b"v -0.5 -0.5 0\nv 0.5 -0.5 0\nv 0 0.5 0\nf 1 2 3\n".as_slice()),
            ("triangle.stl",b"solid triangle\nfacet normal 0 0 1\nouter loop\nvertex -0.5 -0.5 0\nvertex 0.5 -0.5 0\nvertex 0 0.5 0\nendloop\nendfacet\nendsolid triangle\n".as_slice())]{
            let path=root.join(name);fs::write(&path,bytes).unwrap();
            let loaded=read_asset_store(&path,&budget,Some(&lib)).unwrap();
            let source=loaded.saved.as_ref().unwrap().file_name().unwrap().to_str().unwrap();
            let Asset::Mesh(mesh)=&loaded.asset else{panic!("static mesh fixture")};
            assert_eq!(mesh.indices().len(),3);
            scene.add(source,Some(mesh)).unwrap();fs::remove_file(path).unwrap();
        }
        let records=scene.records();drop(scene);
        let restored=crate::scene_editor::SceneEditor::restore(&records,Some(&lib),budget.clone()).unwrap();
        assert_eq!(restored.records(),records);drop(restored);assert_eq!(budget.used(),0);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]fn imported_mesh_scene_roundtrip_and_shared_geometry(){
        let root=std::env::temp_dir().join(format!("oe-scene-asset-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);fs::create_dir_all(&root).unwrap();
        let input=root.join("test.glb");let lib=root.join("library");
        fs::write(&input,glb_fixture()).unwrap();
        let budget=Budget::new(MEMORY);
        let loaded=read_asset_store(&input,&budget,Some(&lib)).unwrap();
        let source=loaded.saved.as_ref().unwrap().file_name().unwrap().to_str().unwrap();
        let Asset::Mesh(mesh)=&loaded.asset else{panic!("GLB fixture")};
        let mut scene=crate::scene_editor::SceneEditor::new(budget.clone());
        scene.add(source,Some(mesh)).unwrap();let used=budget.used();
        scene.add(source,Some(mesh)).unwrap();assert_eq!(budget.used(),used);
        let records=scene.records();drop(scene);drop(loaded);
        fs::remove_file(input).unwrap();
        let rebuilt=crate::scene_editor::SceneEditor::restore(&records,Some(&lib),budget.clone()).unwrap();
        assert_eq!(rebuilt.records(),records);
        drop(rebuilt);assert_eq!(budget.used(),0);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]fn png_sprite_scene_render_duplicate_and_project_restore(){
        let root=std::env::temp_dir().join(format!("oe-sprite-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);fs::create_dir_all(&root).unwrap();
        let input=root.join("test.png");let lib=root.join("library");
        fs::write(&input,PNG).unwrap();let budget=Budget::new(MEMORY);
        let loaded=read_asset_store(&input,&budget,Some(&lib)).unwrap();
        let source=loaded.saved.as_ref().unwrap().file_name().unwrap().to_str().unwrap();
        let Asset::Image(image)=&loaded.asset else{panic!("PNG fixture")};
        let mut scene=crate::scene_editor::SceneEditor::new(budget.clone());
        scene.add_image(source,image).unwrap();
        let frame=scene.test_frame();
        assert!(frame.rgba().chunks_exact(4).any(|p|p==image.rgba()));
        drop(frame);
        let used=budget.used();scene.add_image(source,image).unwrap();assert_eq!(budget.used(),used);
        let records=scene.records();drop(scene);drop(loaded);
        fs::remove_file(input).unwrap();
        let restored=crate::scene_editor::SceneEditor::restore(&records,Some(&lib),budget.clone()).unwrap();
        assert_eq!(restored.records(),records);drop(restored);assert_eq!(budget.used(),0);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]fn validated_original_persists_and_reopens(){
        let root=std::env::temp_dir().join(format!("oe-import-library-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);fs::create_dir_all(&root).unwrap();
        let input=root.join("image.bin");let lib=root.join("library");
        fs::write(&input,PNG).unwrap();let b=Budget::new(MEMORY);
        drop(read_asset_store(&input,&b,Some(&lib)).unwrap());
        fs::remove_file(&input).unwrap();
        let files=crate::library::scan(&lib).unwrap();assert_eq!(files.len(),1);
        assert_eq!(fs::read(&files[0]).unwrap(),PNG);
        drop(read_asset(&files[0],&b).unwrap());
        assert_eq!(crate::library::scan(&lib).unwrap().len(),1);
        assert_eq!(b.used(),0);fs::remove_dir_all(root).unwrap();
    }
    #[test]fn queue_accepts_more_than_previous_limit(){
        let mut q=Imports::new(None);q.enqueue((0..1024).map(|i|PathBuf::from(format!("{i}.png"))));assert_eq!(q.queue.len(),1024);
    }
    #[test]fn large_input_uses_available_budget_not_four_mib(){
        let root=std::env::temp_dir().join(format!("oe-large-import-{}",std::process::id()));
        // A valid GLB with a large, whitespace-padded JSON chunk, not just
        // an unsupported file passing the old input-size gate.
        let mut bytes=glb_fixture();
        let json_len=u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let pad=5*1024*1024;
        bytes.splice(20+json_len..20+json_len,std::iter::repeat(b' ').take(pad));
        let len=bytes.len() as u32;
        bytes[8..12].copy_from_slice(&len.to_le_bytes());
        bytes[12..16].copy_from_slice(&((json_len+pad) as u32).to_le_bytes());
        fs::write(&root,&bytes).unwrap();
        let b=Budget::new(MEMORY);
        let result=read_asset(&root,&b).unwrap();
        assert!(matches!(&result,Asset::Mesh(m) if m.indices()==[0,1,2]));
        drop(result);assert_eq!(b.used(),0);
        let b=Budget::new(1024);
        assert!(read_asset(&root,&b).err().unwrap().contains("Insufficient import memory"));assert_eq!(b.used(),0);
        fs::remove_file(root).unwrap();
    }
}

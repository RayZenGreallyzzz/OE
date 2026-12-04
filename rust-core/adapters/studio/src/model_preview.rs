//! Full decoded geometry, solid depth-tested preview; no sparse wire sampling.
use oe_import::glb::ImportedMesh;
use oe_core::{assets::{Assets,AlphaMode,TextureId},budget::Budget,camera::Camera,math::{Mat4,Quat,Vec3},software::Frame};
use eframe::egui::{self,Vec2,TextureHandle,TextureOptions};
use crate::rig_player::Playback;
const MAX_TRIANGLES:usize=usize::MAX;
pub struct ModelPreview{normalization:Mat4,total:usize,yaw:f32,pitch:f32,zoom:f32,dirty:bool,texture:Option<TextureHandle>,notice:String,playback:Playback,pinching:bool,grid:bool,grid_floor:f32,display_camera:Option<Camera>,textures:std::cell::RefCell<Option<Assets>>}
impl ModelPreview{
    pub fn new(mesh:&ImportedMesh)->Self{
        let mut lo=[f64::INFINITY;3];let mut hi=[f64::NEG_INFINITY;3];
        for v in mesh.vertices(){for (i,p) in [v.position.x,v.position.y,v.position.z].into_iter().enumerate(){lo[i]=lo[i].min(f64::from(p));hi[i]=hi[i].max(f64::from(p));}}
        let extent=(0..3).map(|i|hi[i]-lo[i]).fold(0.0_f64,f64::max).max(1e-20);
        let center:[f64;3]=std::array::from_fn(|i|(lo[i]+hi[i])*0.5);
        let s=(1./extent) as f32;
        let normalization=Mat4{cols:[[s,0.,0.,0.],[0.,s,0.,0.],[0.,0.,s,0.],
            [(-center[0]/extent) as f32,(-center[1]/extent) as f32,(-center[2]/extent) as f32,1.]]};
        Self{normalization,total:mesh.indices().len()/3,yaw:0.45,pitch:-0.25,zoom:1.,dirty:true,texture:None,notice:String::new(),playback:Playback::default(),pinching:false,grid:true,grid_floor:((lo[1]-center[1])/extent) as f32,display_camera:None,textures:std::cell::RefCell::new(None)}
    }
    fn camera(&self,pixels:(u32,u32))->Camera{
        let q=Quat::from_axis_angle(Vec3::new(0.,1.,0.),self.yaw).unwrap()
            .compose(Quat::from_axis_angle(Vec3::new(1.,0.,0.),self.pitch).unwrap());
        Camera::perspective(q.rotate(Vec3::new(0.,0.,2.8/self.zoom)),q,0.9,pixels.0 as f32/pixels.1 as f32,0.001,100.).unwrap()
    }
    fn frame(&self,mesh:&ImportedMesh,budget:&Budget,pixels:(u32,u32))->Result<Frame,String>{
        let camera=self.camera(pixels);let q=camera.rotation;
        let posed=mesh.rig().map(|r|r.sample((!r.clips().is_empty()).then_some(self.playback.clip),self.playback.time,budget)).transpose().map_err(|e|format!("Animation: {e:?}"))?;
        let vertices=posed.as_ref().map_or(mesh.vertices(),|p|p.vertices.as_slice());
        let mut frame=Frame::new(pixels.0,pixels.1,budget).map_err(|e|format!("{e:?}"))?;
        frame.set_linear_filter(true);
        frame.clear([15,20,31,255]);
        let mut cache=self.textures.borrow_mut();
        if cache.is_none(){
            let mut textures=Assets::new(budget.clone(),mesh.material_groups().map_or(1,|g|g.materials.len()));
            if let Some(groups)=mesh.material_groups(){
                for (i,m) in groups.materials.iter().enumerate(){
                    if let Some(image)=&m.image{textures.add_texture_filtered(TextureId(i as u64+1),image.width(),image.height(),image.rgba()).map_err(|e|format!("{e:?}"))?;}
                }
            }else if let Some(image)=mesh.material().and_then(|m|m.image.as_ref()){
                textures.add_texture_filtered(TextureId(1),image.width(),image.height(),image.rgba()).map_err(|e|format!("{e:?}"))?;
            }
            *cache=Some(textures);
        }
        let textures=cache.as_ref().expect("cached textures");
        if let Some(groups)=mesh.material_groups(){
            for part in &groups.parts{
                let m=&groups.materials[part.material];
                frame.draw_mesh_preview_material(vertices,&mesh.indices()[part.indices.clone()],
                    camera.view_projection()*self.normalization,q.rotate(Vec3::new(0.4,0.7,1.)),
                    m.color,textures.texture(TextureId(part.material as u64+1)),m.alpha,MAX_TRIANGLES)
                    .map_err(|e|format!("Solid preview: {e:?}"))?;
            }
            return Ok(frame);
        }
        let material=mesh.material();
        let color=material.map_or([220,200,165,255],|m|m.color);
        let alpha=material.map_or(AlphaMode::Opaque,|m|m.alpha);
        frame.draw_mesh_preview_material(vertices,mesh.indices(),camera.view_projection()*self.normalization,
            q.rotate(Vec3::new(0.4,0.7,1.)),color,textures.texture(TextureId(1)),alpha,MAX_TRIANGLES)
            .map_err(|e|format!("Solid preview: {e:?}"))?;
        Ok(frame)
    }
    #[cfg(test)]
    pub fn check_preview(&self,mesh:&ImportedMesh)->bool{
        self.total==mesh.indices().len()/3&&self.frame(mesh,&Budget::new(4*1024*1024),(384,216)).is_ok_and(|f|
            f.rgba().chunks_exact(4).any(|p|p!=[15,20,31,255]))
    }
    pub fn show(&mut self,ui:&mut egui::Ui,lang:crate::locale::Language,mesh:&ImportedMesh,budget:&Budget){
        ui.label(format!("{}: {}",lang.text("Solid preview triangles"),self.total));
        ui.label(lang.text("Geometry with embedded materials"));
        if let Some(r)=mesh.rig(){
            ui.label(format!("{}: {} | {}: {}",lang.text("Joints"),r.joint_count(),lang.text("Animation clips"),r.clips().len()));
            self.dirty|=self.playback.controls(ui,lang,r,std::time::Duration::from_millis(66));
        }
        if let Some(w)=mesh.rig_warning(){ui.colored_label(egui::Color32::YELLOW,lang.text(w));}
        if let Some(g)=mesh.material_groups(){ui.label(format!("{}: {}",lang.text("Material slots"),g.materials.len()));}
        if let Some(warning)=mesh.material_warning(){ui.colored_label(egui::Color32::YELLOW,lang.text(warning));}
        ui.horizontal_wrapped(|ui|{
            ui.checkbox(&mut self.grid,lang.text("Grid"));
            self.dirty|=ui.add(egui::Slider::new(&mut self.yaw,-std::f32::consts::PI..=std::f32::consts::PI).text(lang.text("Yaw"))).changed();
            self.dirty|=ui.add(egui::Slider::new(&mut self.pitch,-1.57..=1.57).text(lang.text("Pitch"))).changed();
            self.dirty|=ui.add(egui::Slider::new(&mut self.zoom,0.3..=8.).logarithmic(true).text(lang.text("Zoom"))).changed();
        });
        let width=ui.available_width().max(1.);
        let height=(ui.ctx().screen_rect().height()*0.60).max(100.);
        let size=Vec2::new(width,height);
        let pixels=crate::viewport::native_pixels(size,ui.ctx().pixels_per_point());
        if self.texture.as_ref().map(|t|t.size())!=Some([pixels.0 as usize,pixels.1 as usize]){self.dirty=true;}
        ui.label(format!("{} × {}",pixels.0,pixels.1));
        let max=ui.input(|i|i.max_texture_side);
        if pixels.0 as usize>max||pixels.1 as usize>max{
            ui.colored_label(egui::Color32::LIGHT_RED,format!("Viewport {}×{} exceeds display texture limit {max}",pixels.0,pixels.1));return;
        }
        if self.dirty{
            self.dirty=false;
            match self.frame(mesh,budget,pixels){
                Ok(frame)=>{
                    let image=egui::ColorImage::from_rgba_unmultiplied([pixels.0 as usize,pixels.1 as usize],frame.rgba());
                    if let Some(t)=&mut self.texture{t.set(image,TextureOptions::LINEAR);}
                    else{self.texture=Some(ui.ctx().load_texture("oe-solid-model",image,TextureOptions::LINEAR));}
                    self.display_camera=Some(self.camera(pixels));self.notice.clear();
                },
                Err(e)=>{self.texture=None;self.notice=e;}
            }
        }
        if let Some(t)=&self.texture{
            let response=ui.add(egui::Image::new((t.id(),size)).fit_to_exact_size(size).sense(egui::Sense::drag()));
            if self.grid{
                let camera=self.display_camera.unwrap_or_else(||self.camera(pixels));
                let painter=ui.painter().with_clip_rect(response.rect.intersect(ui.clip_rect()));
                if crate::viewport::grid(&painter,camera,response.rect,Vec3::ZERO,self.grid_floor){
                    painter.text(response.rect.left_top()+Vec2::new(8.,8.),egui::Align2::LEFT_TOP,lang.text("View construction grid"),egui::FontId::proportional(12.),egui::Color32::LIGHT_GRAY);
                }
            }
            if let Some(touch)=ui.input(|i|i.multi_touch()){
                if self.pinching||response.rect.contains(touch.start_pos){
                    self.pinching=true;
                    if touch.zoom_delta.is_finite()&&touch.zoom_delta>0.{self.zoom=(self.zoom*touch.zoom_delta).clamp(0.3,8.);self.dirty=true;ui.ctx().request_repaint();}
                    return;
                }
            }
            if self.pinching{if !ui.input(|i|i.pointer.any_down()){self.pinching=false;}return;}
            if response.hovered(){
                let scroll=ui.input_mut(|i|{let y=i.smooth_scroll_delta.y;i.smooth_scroll_delta=egui::Vec2::ZERO;y});
                if scroll!=0.{self.zoom=(self.zoom*(scroll*0.005).exp()).clamp(0.3,8.);self.dirty=true;ui.ctx().request_repaint();}
            }
            if response.dragged(){
                let d=ui.input(|i|i.pointer.delta());
                (self.yaw,self.pitch)=crate::viewport::orbit_angles(self.yaw,self.pitch,d);self.dirty=true;ui.ctx().request_repaint();
            }
        }
        if !self.notice.is_empty(){ui.colored_label(egui::Color32::LIGHT_RED,&self.notice);}
    }
}

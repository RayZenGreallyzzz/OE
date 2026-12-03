//! Lightweight orthographic wireframe preview of actual imported geometry.
//! Sampling affects only preview; the decoded mesh is retained unchanged.
use oe_import::glb::ImportedMesh;
use eframe::egui::{self,Color32,Vec2,Stroke};
const PREVIEW_TRIANGLES:usize=3000;
pub struct ModelPreview{triangles:Vec<[[f32;3];3]>,total:usize,yaw:f32,pitch:f32,zoom:f32}
impl ModelPreview{
    pub fn new(mesh:&ImportedMesh)->Self{
        let total=mesh.indices().len()/3;
        let step=total.div_ceil(PREVIEW_TRIANGLES).max(1);
        let mut triangles=Vec::with_capacity(total.div_ceil(step));
        let mut lo=[f64::INFINITY;3];let mut hi=[f64::NEG_INFINITY;3];
        for tri in mesh.indices().chunks_exact(3).step_by(step){
            let points:[ [f32;3];3 ]=std::array::from_fn(|i|{
                let v=mesh.vertices()[tri[i] as usize].position;
                [v.x,v.y,v.z]
            });
            for p in points{for i in 0..3{lo[i]=lo[i].min(f64::from(p[i]));hi[i]=hi[i].max(f64::from(p[i]));}}
            triangles.push(points);
        }
        let extent=(0..3).map(|i|hi[i]-lo[i]).fold(0.0_f64,f64::max).max(1e-30);
        let center:[f64;3]=std::array::from_fn(|i|(lo[i]+hi[i])*0.5);
        for tri in &mut triangles{for p in tri{for i in 0..3{p[i]=((f64::from(p[i])-center[i])/extent) as f32;}}}
        Self{triangles,total,yaw:0.45,pitch:0.25,zoom:1.}
    }
    #[cfg(test)]
    pub fn check_preview(&self)->bool{
        !self.triangles.is_empty()&&self.triangles.len()<=PREVIEW_TRIANGLES&&
        self.triangles.iter().flatten().all(|&p|self.project(p).iter().all(|x|x.is_finite()))
    }
    fn project(&self,p:[f32;3])->[f32;2]{
        let (sy,cy)=self.yaw.sin_cos();let (sp,cp)=self.pitch.sin_cos();
        let x=cy*p[0]+sy*p[2];let z=-sy*p[0]+cy*p[2];
        [x,cp*p[1]-sp*z]
    }
    pub fn show(&mut self,ui:&mut egui::Ui,lang:crate::locale::Language){
        ui.label(format!("{}: {} / {}",lang.text("Wireframe preview triangles"),self.triangles.len(),self.total));
        ui.horizontal_wrapped(|ui|{
            ui.add(egui::Slider::new(&mut self.yaw,-std::f32::consts::PI..=std::f32::consts::PI).text(lang.text("Yaw")));
            ui.add(egui::Slider::new(&mut self.pitch,-1.57..=1.57).text(lang.text("Pitch")));
            ui.add(egui::Slider::new(&mut self.zoom,0.3..=2.).text(lang.text("Zoom")));
        });
        let width=ui.available_width().clamp(1.,600.);
        let (r,response)=ui.allocate_exact_size(Vec2::new(width,240.),egui::Sense::drag());
        if response.dragged(){let d=ui.input(|i|i.pointer.delta());self.yaw=(self.yaw+d.x*0.01+std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)-std::f32::consts::PI;self.pitch=(self.pitch+d.y*0.01).clamp(-1.57,1.57);}
        let painter=ui.painter().with_clip_rect(r);
        painter.rect_filled(r,2.,Color32::from_rgb(15,20,31));
        let scale=r.width().min(r.height())*0.75*self.zoom;
        let stroke=Stroke::new(0.7,Color32::from_rgb(240,150,65));
        for tri in &self.triangles{
            let points=tri.map(|p|{let [x,y]=self.project(p);r.center()+Vec2::new(x*scale,-y*scale)});
            for (a,b) in [(0,1),(1,2),(2,0)]{painter.line_segment([points[a],points[b]],stroke);}
        }
    }
}

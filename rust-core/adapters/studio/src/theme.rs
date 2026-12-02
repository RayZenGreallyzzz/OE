//! INFERNO visual tokens; custom angular controls, not stock egui buttons.
use eframe::egui::{self,Color32,Pos2,Rect,Response,Sense,Shape,Stroke,Ui,Vec2,Align2,FontId};
pub const BG:Color32=Color32::from_rgb(9,11,16);
pub const PANEL:Color32=Color32::from_rgb(20,25,35);
pub const EDGE:Color32=Color32::from_rgb(48,57,71);
pub const TEXT:Color32=Color32::from_rgb(232,237,245);
pub const MUTED:Color32=Color32::from_rgb(145,157,175);
pub const FIRE:Color32=Color32::from_rgb(255,69,0);
pub const CYAN:Color32=Color32::from_rgb(0,217,255);
pub const VIOLET:Color32=Color32::from_rgb(168,85,247);
pub const AMBER:Color32=Color32::from_rgb(255,184,0);
pub const GREEN:Color32=Color32::from_rgb(0,255,136);
pub const RED:Color32=Color32::from_rgb(255,48,79);
pub fn install(ctx:&egui::Context){
    let mut v=egui::Visuals::dark();
    v.panel_fill=BG;v.window_fill=PANEL;v.extreme_bg_color=BG;
    v.override_text_color=Some(TEXT);
    v.selection.bg_fill=Color32::from_rgb(100,35,13);
    v.selection.stroke=Stroke::new(1.,FIRE);
    v.widgets.inactive.bg_fill=PANEL;
    v.widgets.inactive.bg_stroke=Stroke::new(1.,EDGE);
    v.widgets.hovered.bg_fill=Color32::from_rgb(39,44,56);
    v.widgets.hovered.bg_stroke=Stroke::new(1.,FIRE);
    v.widgets.active.bg_fill=Color32::from_rgb(78,29,12);
    v.widgets.active.bg_stroke=Stroke::new(1.,FIRE);
    ctx.set_visuals(v);
    let mut style=(*ctx.style()).clone();
    style.spacing.item_spacing=Vec2::new(5.,5.);
    style.spacing.button_padding=Vec2::new(8.,5.);
    ctx.set_style(style);
}
pub fn frame()->egui::Frame{
    egui::Frame::none().fill(PANEL).stroke(Stroke::new(1.,EDGE)).inner_margin(egui::Margin::same(9.))
}
fn cut(r:Rect,c:f32)->Vec<Pos2>{
    vec![Pos2::new(r.min.x+c,r.min.y),Pos2::new(r.max.x,r.min.y),
        Pos2::new(r.max.x,r.max.y-c),Pos2::new(r.max.x-c,r.max.y),
        Pos2::new(r.min.x,r.max.y),Pos2::new(r.min.x,r.min.y+c)]
}
pub fn tab(ui:&mut Ui,title:&str,sub:&str,width:f32,active:bool,accent:Color32,glow:bool)->Response{
    let (r,response)=ui.allocate_exact_size(Vec2::new(width,43.),Sense::click());
    let p=ui.painter();
    if active&&glow{
        for (w,a) in [(7.,24),(4.,60)]{
            p.add(Shape::closed_line(cut(r.expand(1.),8.),Stroke::new(w,
                Color32::from_rgba_unmultiplied(accent.r(),accent.g(),accent.b(),a))));
        }
    }
    let edge=if active||response.hovered(){accent}else{EDGE};
    let fill=if active{Color32::from_rgb(39,25,23)}else{PANEL};
    p.add(Shape::convex_polygon(cut(r,8.),fill,Stroke::new(if active{2.}else{1.},edge)));
    p.text(r.center_top()+Vec2::new(0.,13.),Align2::CENTER_CENTER,title,FontId::proportional(14.),TEXT);
    p.text(r.center_top()+Vec2::new(0.,29.),Align2::CENTER_CENTER,sub,FontId::proportional(10.),if active{accent}else{MUTED});
    response
}
pub fn title(ui:&mut Ui,label:&str,accent:Color32){
    let (r,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),27.),Sense::hover());
    let p=ui.painter();
    p.add(Shape::convex_polygon(cut(r,6.),BG,Stroke::new(1.,EDGE)));
    p.line_segment([r.left_top(),r.left_bottom()],Stroke::new(3.,accent));
    p.text(r.left_center()+Vec2::new(10.,0.),Align2::LEFT_CENTER,label,FontId::proportional(14.),TEXT);
}

pub fn viewport_border(ui:&Ui,r:Rect,accent:Color32,glow:bool){
    let p=ui.painter();
    // Angular brackets from the reference, no blur passes or offscreen effects.
    let n=18_f32.min(r.width()/4.).min(r.height()/4.);
    for (x,y,sx,sy) in [(r.left(),r.top(),1.,1.),(r.right(),r.top(),-1.,1.),
        (r.left(),r.bottom(),1.,-1.),(r.right(),r.bottom(),-1.,-1.)]{
        let points=vec![Pos2::new(x,y+sy*n),Pos2::new(x,y+sy*5.),
            Pos2::new(x+sx*5.,y),Pos2::new(x+sx*n,y)];
        if glow{
            p.add(Shape::line(points.clone(),Stroke::new(7.,Color32::from_rgba_unmultiplied(accent.r(),accent.g(),accent.b(),28))));
            p.add(Shape::line(points.clone(),Stroke::new(4.,Color32::from_rgba_unmultiplied(accent.r(),accent.g(),accent.b(),75))));
        }
        p.add(Shape::line(points,Stroke::new(2.,accent)));
    }
    p.add(Shape::closed_line(cut(r,5.),Stroke::new(1.,accent)));
}

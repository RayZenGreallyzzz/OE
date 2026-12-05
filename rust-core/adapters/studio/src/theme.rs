//! INFERNO visual tokens; custom angular controls, not stock egui buttons.
use eframe::egui::{self,Color32,Pos2,Rect,Response,Sense,Shape,Stroke,Ui,Vec2,Align2,FontId};
use crate::icons::{self,Icon};
pub const BG:Color32=Color32::from_rgb(9,11,16);
pub const PANEL:Color32=Color32::from_rgb(12,15,22);
pub const EDGE:Color32=Color32::from_rgb(58,62,75);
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
/// Static four-corner metal shading. Two triangles; no offscreen pass.
fn gradient(p:&egui::Painter,r:Rect,top:Color32,bottom:Color32){
    if !r.is_positive(){return;}
    let mut m=egui::Mesh::default();
    m.colored_vertex(r.left_top(),top);m.colored_vertex(r.right_top(),top);
    m.colored_vertex(r.right_bottom(),bottom);m.colored_vertex(r.left_bottom(),bottom);
    m.add_triangle(0,1,2);m.add_triangle(0,2,3);
    p.add(Shape::mesh(m));
}
fn cut(r:Rect,c:f32)->Vec<Pos2>{
    vec![Pos2::new(r.min.x+c,r.min.y),Pos2::new(r.max.x,r.min.y),
        Pos2::new(r.max.x,r.max.y-c),Pos2::new(r.max.x-c,r.max.y),
        Pos2::new(r.min.x,r.max.y),Pos2::new(r.min.x,r.min.y+c)]
}
pub fn tab(ui:&mut Ui,title:&str,sub:&str,icon:Icon,width:f32,active:bool,accent:Color32,glow:bool)->Response{
    let (r,response)=ui.allocate_exact_size(Vec2::new(width,47.),Sense::click());
    let p=ui.painter();
    if active&&glow{
        for (w,a) in [(7.,24),(4.,60)]{
            p.add(Shape::closed_line(cut(r.expand(1.),8.),Stroke::new(w,
                Color32::from_rgba_unmultiplied(accent.r(),accent.g(),accent.b(),a))));
        }
    }
    let edge=if active||response.hovered(){accent}else if accent!=MUTED{Color32::from_rgb(accent.r()/2,accent.g()/2,accent.b()/2)}else{EDGE};
    let fill=if active{Color32::from_rgb(accent.r()/6,accent.g()/6,accent.b()/6)}else{PANEL};
    p.add(Shape::convex_polygon(cut(r,8.),fill,Stroke::new(if active{2.}else{1.},edge)));
    let inner=r.shrink(4.);
    let top=if active{Color32::from_rgb((accent.r()/4).max(22),(accent.g()/4).max(20),(accent.b()/4).max(24))}else{Color32::from_rgb(29,33,43)};
    gradient(p,inner.shrink2(Vec2::new(5.,0.)),top,BG);
    p.add(Shape::closed_line(cut(inner,6.),Stroke::new(1.,Color32::from_rgb(40,43,54))));
    p.line_segment([r.left_top()+Vec2::new(9.,1.),r.right_top()-Vec2::new(5.,-1.)],Stroke::new(1.,if active{accent}else{EDGE}));
    let text_painter=p.with_clip_rect(r.shrink(3.));
    if width<125.{
        icons::paint(p,Rect::from_center_size(r.center_top()+Vec2::new(0.,14.),Vec2::splat(20.)),icon,accent);
        text_painter.text(r.center_bottom()-Vec2::new(0.,10.),Align2::CENTER_CENTER,title,FontId::proportional(10.5),TEXT);
    }else{
        icons::paint(p,Rect::from_center_size(r.left_center()+Vec2::new(20.,0.),Vec2::splat(23.)),icon,accent);
        let label=r.left_top()+Vec2::new(37.,7.);
        text_painter.text(label,Align2::LEFT_TOP,title,FontId::proportional(12.),TEXT);
        text_painter.text(label+Vec2::new(0.,17.),Align2::LEFT_TOP,sub,FontId::proportional(10.),if active{accent}else{MUTED});
    }
    if active{p.line_segment([r.left_bottom()+Vec2::new(8.,-3.),r.right_bottom()-Vec2::new(12.,3.)],Stroke::new(2.,accent));}
    response.on_hover_text(format!("{title} / {sub}"))
}
pub fn title(ui:&mut Ui,label:&str,accent:Color32){
    let (r,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),27.),Sense::hover());
    let p=ui.painter();
    p.add(Shape::convex_polygon(cut(r,6.),BG,Stroke::new(1.,EDGE)));
    gradient(p,r.shrink2(Vec2::new(7.,2.)),Color32::from_rgb(35,38,48),BG);
    p.line_segment([r.left_top()+Vec2::new(6.,0.),r.left_top()+Vec2::new(r.width().min(80.),0.)],Stroke::new(2.,accent));
    p.line_segment([r.left_top()+Vec2::new(0.,6.),r.left_bottom()],Stroke::new(2.,accent));
    p.line_segment([r.right_bottom()-Vec2::new(24.,0.),r.right_bottom()-Vec2::new(6.,0.)],Stroke::new(1.,accent));
    p.with_clip_rect(r.shrink(3.)).text(r.left_center()+Vec2::new(10.,0.),Align2::LEFT_CENTER,label,FontId::proportional(13.),TEXT);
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

pub fn row(ui:&mut Ui,label:&str,icon:Icon,active:bool,accent:Color32)->Response{
    let (r,response)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.),29.),Sense::click());
    let p=ui.painter();
    if active||response.hovered(){
        p.add(Shape::convex_polygon(cut(r,5.),Color32::from_rgb(40,25,19),Stroke::new(1.,accent)));
    }
    icons::paint(p,Rect::from_center_size(r.left_center()+Vec2::new(13.,0.),Vec2::splat(17.)),icon,accent);
    p.with_clip_rect(r).text(r.left_center()+Vec2::new(27.,0.),Align2::LEFT_CENTER,label,FontId::proportional(12.),TEXT);
    response
}
pub fn action(ui:&mut Ui,label:&str,icon:Icon,accent:Color32,active:bool,size:Vec2)->Response{
    let (r,response)=ui.allocate_exact_size(size,Sense::click());
    let p=ui.painter();
    let fill=if active||response.hovered(){Color32::from_rgb(accent.r()/7,accent.g()/7,accent.b()/7)}else{PANEL};
    p.add(Shape::convex_polygon(cut(r,6.),fill,Stroke::new(if active{2.}else{1.},if active||response.hovered(){accent}else{EDGE})));
    icons::paint(p,Rect::from_center_size(r.center(),Vec2::splat(19.)),icon,accent);
    response.on_hover_text(label)
}
pub fn ornament(ui:&mut Ui,accent:Color32){
    let (r,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),8.),Sense::hover());
    if r.width()<16.{return;}
    let p=ui.painter();
    let x=r.right()-r.width().min(90.);
    p.line_segment([r.left_center(),Pos2::new(x,r.center().y)],Stroke::new(1.,EDGE));
    p.add(Shape::line(vec![Pos2::new(x,r.center().y),Pos2::new(x+6.,r.top()),r.right_top()],Stroke::new(2.,accent)));
    for n in 0..3{
        let right=r.right()-n as f32*7.;
        if right-5.>=x+6.{p.line_segment([Pos2::new(right-5.,r.bottom()),Pos2::new(right,r.top())],Stroke::new(2.,accent));}
    }
}
pub fn asset_card(ui:&mut Ui,label:&str,detail:&str,icon:Icon,texture:Option<egui::TextureId>,accent:Color32,selected:bool,compact:bool)->Response{
    let height=if compact{64.}else{88.};
    let (r,response)=ui.allocate_exact_size(Vec2::new(105.,height),Sense::click());
    let p=ui.painter();
    p.add(Shape::convex_polygon(cut(r,6.),BG,Stroke::new(if selected{2.}else{1.},if selected||response.hovered(){accent}else{EDGE})));
    let preview=Rect::from_min_max(r.min+Vec2::new(5.,5.),Pos2::new(r.right()-5.,r.top()+if compact{39.}else{53.}));
    p.rect_filled(preview,2.,PANEL);
    if let Some(id)=texture{
        let image=Rect::from_center_size(preview.center(),Vec2::new(preview.height()*1.5,preview.height()));
        p.image(id,image,Rect::from_min_max(Pos2::ZERO,Pos2::new(1.,1.)),Color32::WHITE);
    }else{icons::paint(p,Rect::from_center_size(preview.center(),Vec2::splat(if compact{28.}else{38.})),icon,accent);}
    p.with_clip_rect(r.shrink(3.)).text(r.center_top()+Vec2::new(0.,if compact{46.}else{61.}),Align2::CENTER_CENTER,label,FontId::proportional(11.),TEXT);
    p.with_clip_rect(r.shrink(3.)).text(r.center_top()+Vec2::new(0.,if compact{57.}else{76.}),Align2::CENTER_CENTER,detail,FontId::proportional(9.),MUTED);
    response.on_hover_text(format!("{label}\n{detail}"))
}

pub fn metal_trim(ui:&mut Ui,accent:Color32){
    let h=ui.available_height().min(56.).max(0.);
    let w=ui.available_width();
    if h<18.||w<70.{return;}
    let (r,_)=ui.allocate_exact_size(Vec2::new(w,h),Sense::hover());
    let p=ui.painter().with_clip_rect(r);
    for i in 0..4{
        let x=r.right()-12.-i as f32*18.;
        let pts=vec![Pos2::new(x-h,r.bottom()),Pos2::new(x,r.top()),Pos2::new(x+9.,r.top()),Pos2::new(x-h+9.,r.bottom())];
        p.add(Shape::convex_polygon(pts,Color32::from_rgb(28,30,38),Stroke::new(1.,EDGE)));
    }
    p.add(Shape::line(vec![r.left_bottom(),Pos2::new(r.right()-h-12.,r.bottom()),
        Pos2::new(r.right()-12.,r.top()),r.right_top()],Stroke::new(2.,accent)));
}
pub fn sparkline(ui:&mut Ui,metrics:&crate::metrics::PreviewMetrics,accent:Color32,width:f32,height:f32){
    let (r,_)=ui.allocate_exact_size(Vec2::new(width.max(1.),height.max(1.)),Sense::hover());
    let p=ui.painter().with_clip_rect(r);
    p.rect_filled(r,2.,BG);
    p.rect_stroke(r,2.,Stroke::new(1.,EDGE));
    let stats=metrics.summary();
    if stats.count==0{return;}
    let peak=stats.max_ms.max(1.);
    let chart=r.shrink(3.);
    if chart.width()<=0.||chart.height()<=0.{return;}
    let mut previous=None;
    for (i,v) in metrics.ordered().enumerate(){
        let point=Pos2::new(chart.left()+chart.width()*i as f32/(crate::metrics::CAPACITY-1) as f32,
            chart.bottom()-chart.height()*(v/peak).clamp(0.,1.));
        if let Some(last)=previous{p.line_segment([last,point],Stroke::new(1.5,accent));}
        else{p.circle_filled(point,1.5,accent);}
        previous=Some(point);
    }
}

pub fn dock_tab(ui:&mut Ui,label:&str,icon:Icon,active:bool,accent:Color32)->Response{
    let font=FontId::proportional(11.);
    let galley=ui.painter().layout_no_wrap(label.to_owned(),font.clone(),TEXT);
    let width=(galley.size().x+38.).max(66.);
    let (r,response)=ui.allocate_exact_size(Vec2::new(width,28.),Sense::click());
    let p=ui.painter();
    p.add(Shape::convex_polygon(cut(r,6.),BG,Stroke::new(1.,if active{accent}else{EDGE})));
    gradient(p,r.shrink2(Vec2::new(7.,3.)),if active{Color32::from_rgb(83,30,9)}else{Color32::from_rgb(29,33,43)},BG);
    icons::paint(p,Rect::from_center_size(r.left_center()+Vec2::new(13.,0.),Vec2::splat(14.)),icon,if active{accent}else{MUTED});
    p.with_clip_rect(r).text(r.left_center()+Vec2::new(25.,0.),Align2::LEFT_CENTER,label,font,TEXT);
    if active{p.line_segment([r.left_bottom()+Vec2::new(6.,-2.),r.right_bottom()-Vec2::new(8.,2.)],Stroke::new(2.,accent));}
    response.on_hover_text(label)
}
pub fn value_chip(ui:&mut Ui,label:&str,value:&str,accent:Color32){
    let w=ui.available_width().max(1.);
    let (r,response)=ui.allocate_exact_size(Vec2::new(w,23.),Sense::hover());
    let p=ui.painter().with_clip_rect(r);
    p.rect_filled(r,2.,Color32::from_rgb(9,12,18));
    p.rect_stroke(r,2.,Stroke::new(1.,EDGE));
    p.line_segment([r.left_top()+Vec2::new(1.,3.),r.left_bottom()-Vec2::new(-1.,3.)],Stroke::new(2.,accent));
    p.text(r.left_center()+Vec2::new(6.,0.),Align2::LEFT_CENTER,label,FontId::proportional(11.),MUTED);
    p.text(r.right_center()-Vec2::new(6.,0.),Align2::RIGHT_CENTER,value,FontId::monospace(11.),TEXT);
    response.on_hover_text(format!("{label}: {value}"));
}
pub fn axes(ui:&mut Ui,label:&str,v:oe_core::math::Vec3){
    ui.label(egui::RichText::new(label).size(11.).color(MUTED));
    let entries=[("X",v.x,RED),("Y",v.y,GREEN),("Z",v.z,CYAN)];
    if ui.available_width()<195.{
        for (axis,n,c) in entries{value_chip(ui,axis,&format!("{n:.2}"),c);}
    }else{
        ui.columns(3,|columns|{
            for (i,(axis,n,c)) in entries.into_iter().enumerate(){
                value_chip(&mut columns[i],axis,&format!("{n:.2}"),c);
            }
        });
    }
}

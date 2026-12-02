//! Small resolution-independent INFERNO pictograms. No font icon dependency.
use eframe::egui::{Color32,Painter,Pos2,Stroke,Shape,Vec2,Rect};
use crate::state::Workspace;
#[derive(Clone,Copy)]
pub enum Icon{Game,Brain,Globe,Box,Code,Nodes,Film,Layers,Audio,Chart,Folder,Terminal,Clock,Network,Play,Pause,Stop}
pub fn workspace(w:Workspace)->Icon{match w{
    Workspace::Game=>Icon::Game,Workspace::Ai=>Icon::Brain,Workspace::Hybrid=>Icon::Globe,
    Workspace::Assets=>Icon::Box,Workspace::Code=>Icon::Code,Workspace::Nodes=>Icon::Nodes,
    Workspace::Animation=>Icon::Film,Workspace::Materials=>Icon::Layers,Workspace::Audio=>Icon::Audio,
    Workspace::Profiler=>Icon::Chart}}
pub fn paint(p:&Painter,r:Rect,icon:Icon,color:Color32){
    let d=r.width().min(r.height())/24.;
    let o=r.center()-Vec2::splat(12.*d);
    let q=|x:f32,y:f32|o+Vec2::new(x*d,y*d);
    let stroke=Stroke::new((1.8*d).max(1.),color);
    let line=|a:(f32,f32),b:(f32,f32)|{p.line_segment([q(a.0,a.1),q(b.0,b.1)],stroke);};
    let path=|pts:&[(f32,f32)]|{p.add(Shape::line(pts.iter().map(|&(x,y)|q(x,y)).collect(),stroke));};
    let circle=|x:f32,y:f32,rad:f32|{p.circle_stroke(q(x,y),rad*d,stroke);};
    match icon{
        Icon::Game=>{
            path(&[(3.,9.),(7.,5.),(17.,5.),(21.,9.),(23.,17.),(20.,20.),(15.,16.),(9.,16.),(4.,20.),(1.,17.),(3.,9.)]);
            line((4.,11.),(10.,11.));line((7.,8.),(7.,14.));circle(17.,10.,1.);circle(20.,13.,1.);
        }
        Icon::Brain=>{
            path(&[(12.,3.),(7.,2.),(3.,6.),(4.,9.),(1.,13.),(4.,18.),(8.,22.),(12.,20.),(16.,22.),(20.,18.),(23.,13.),(20.,9.),(21.,6.),(17.,2.),(12.,3.),(12.,20.)]);
            path(&[(4.,9.),(8.,8.),(8.,12.)]);path(&[(20.,9.),(16.,8.),(16.,12.)]);
            line((5.,16.),(9.,16.));line((15.,16.),(19.,16.));
        }
        Icon::Globe=>{circle(12.,12.,10.);line((2.,12.),(22.,12.));path(&[(12.,2.),(7.,7.),(6.,12.),(7.,17.),(12.,22.),(17.,17.),(18.,12.),(17.,7.),(12.,2.)]);}
        Icon::Box=>{path(&[(12.,2.),(22.,7.),(22.,17.),(12.,22.),(2.,17.),(2.,7.),(12.,2.)]);path(&[(2.,7.),(12.,12.),(22.,7.)]);line((12.,12.),(12.,22.));}
        Icon::Code=>{path(&[(7.,5.),(1.,12.),(7.,19.)]);path(&[(17.,5.),(23.,12.),(17.,19.)]);line((14.,3.),(10.,21.));}
        Icon::Nodes|Icon::Network=>{line((6.,5.),(18.,12.));line((6.,19.),(18.,12.));circle(4.,4.,3.);circle(4.,20.,3.);circle(20.,12.,3.);}
        Icon::Film=>{path(&[(2.,8.),(22.,8.),(22.,22.),(2.,22.),(2.,8.),(1.,4.),(21.,1.),(22.,5.),(2.,8.)]);line((6.,3.),(9.,7.));line((14.,2.),(17.,6.));path(&[(10.,11.),(16.,15.),(10.,19.),(10.,11.)]);}
        Icon::Layers=>{for y in [0.,5.,10.]{path(&[(2.,7.+y),(12.,2.+y),(22.,7.+y),(12.,12.+y),(2.,7.+y)]);}}
        Icon::Audio=>{path(&[(9.,17.),(9.,5.),(21.,2.),(21.,15.)]);circle(5.,18.,4.);circle(17.,16.,4.);}
        Icon::Chart=>{for (x,y) in [(4.,14.),(10.,9.),(16.,4.),(22.,1.)]{line((x,22.),(x,y));}}
        Icon::Folder=>{path(&[(2.,5.),(9.,5.),(12.,8.),(22.,8.),(22.,20.),(2.,20.),(2.,5.)]);}
        Icon::Terminal=>{path(&[(2.,4.),(22.,4.),(22.,20.),(2.,20.),(2.,4.)]);path(&[(5.,8.),(10.,12.),(5.,16.)]);line((13.,16.),(19.,16.));}
        Icon::Clock=>{circle(12.,12.,10.);path(&[(12.,5.),(12.,12.),(17.,15.)]);}
        Icon::Play=>{p.add(Shape::convex_polygon(vec![q(6.,3.),q(21.,12.),q(6.,21.)],color,Stroke::NONE));}
        Icon::Pause=>{for x in [6.,14.]{p.rect_filled(Rect::from_min_max(q(x,3.),q(x+4.,21.)),0.,color);}}
        Icon::Stop=>{p.rect_filled(Rect::from_min_max(q(4.,4.),q(20.,20.)),0.,color);}
    }
}

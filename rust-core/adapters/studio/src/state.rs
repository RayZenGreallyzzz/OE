//! UI-only state. The runtime never depends on this package.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Workspace{Game,Ai,Hybrid,Assets,Code,Nodes,Animation,Materials,Audio,Profiler}
pub const WORKSPACES:[(Workspace,&str,&str);10]=[
    (Workspace::Game,"GAME","Game Studio"),(Workspace::Ai,"AI","AI Studio"),
    (Workspace::Hybrid,"HYBRID","Hybrid Studio"),(Workspace::Assets,"ASSETS","Resources"),
    (Workspace::Code,"CODE","Code"),(Workspace::Nodes,"NODES","Visual"),
    (Workspace::Animation,"ANIMATION","Animation"),(Workspace::Materials,"MATERIALS","Material"),
    (Workspace::Audio,"AUDIO","Audio"),(Workspace::Profiler,"PROFILER","Profiler")];
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Playback{Stopped,Playing,Paused}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Dock{Assets,Console,Tasks,Timeline,AiLogs,Network}
pub struct StudioState{
    pub workspace:Workspace,pub playback:Playback,pub dock:Dock,
    pub hierarchy:bool,pub inspector:bool,pub bottom:bool,pub assistant:bool,pub glow:bool,
}
impl Default for StudioState{
    fn default()->Self{Self{workspace:Workspace::Game,playback:Playback::Stopped,dock:Dock::Assets,
        hierarchy:true,inspector:true,bottom:true,assistant:true,glow:true}}
}
impl StudioState{
    pub fn play(&mut self){self.playback=Playback::Playing;}
    pub fn pause(&mut self){if self.playback==Playback::Playing{self.playback=Playback::Paused;}}
    pub fn stop(&mut self){self.playback=Playback::Stopped;}
    pub fn reset_layout(&mut self){self.hierarchy=true;self.inspector=true;self.bottom=true;self.assistant=true;}
}
/// Logical points, not physical pixels. Short landscape screens also use
/// the touch-page layout to avoid consuming the viewport with docks.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Layout{Compact,Tablet,Wide}
pub fn layout_for(width:f32,height:f32)->Layout{
    if width>=1100.&&height>=700.{Layout::Wide}
    else if width>=800.&&height>=560.&&width>=height{Layout::Tablet}
    else{Layout::Compact}
}
pub fn compact_layout(width:f32,height:f32)->bool{layout_for(width,height)==Layout::Compact}

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Profile{Eco,Balanced,High,Ultra}
impl Profile{
    pub fn dimensions(self)->(u32,u32){match self{Self::Eco=>(256,144),Self::Balanced=>(384,216),Self::High=>(640,360),Self::Ultra=>(960,540)}}
    pub fn period(self)->std::time::Duration{
        std::time::Duration::from_millis(match self{Self::Eco=>80,Self::Balanced=>50,Self::High=>80,Self::Ultra=>100})
    }
    pub fn for_host()->Self{Self::Balanced}
}
/// The diagnostic simulation is paused when its viewport is hidden or
/// the app loses focus. This is not a general gameplay scheduler.
pub fn preview_active(workspace:Workspace,visible:bool,focused:bool)->bool{
    visible&&focused&&matches!(workspace,Workspace::Game|Workspace::Hybrid)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn phone_and_short_landscape_are_compact(){
        for (w,h) in [(390.,844.),(844.,390.),(1200.,450.),(800.,1280.)]{
            assert!(compact_layout(w,h));
        }
        assert!(!compact_layout(1536.,864.));
        assert!(!compact_layout(1280.,800.));
    }
    #[test]fn tablet_layout_and_eco_limits(){
        assert_eq!(layout_for(960.,600.),Layout::Tablet);
        assert_eq!(layout_for(1280.,800.),Layout::Wide);
        assert_eq!(layout_for(800.,1280.),Layout::Compact);
        assert_eq!(layout_for(1200.,450.),Layout::Compact);
        let (w,h)=Profile::Eco.dimensions();
        assert_eq!((w,h),(256,144));
        assert_eq!(Profile::Eco.period().as_millis(),80);
        assert!(Profile::Eco.period()>Profile::Balanced.period());
        assert_eq!(Profile::High.dimensions(),(640,360));assert_eq!(Profile::Ultra.dimensions(),(960,540));
        for p in [Profile::Eco,Profile::Balanced,Profile::High,Profile::Ultra]{let (w,h)=p.dimensions();assert_eq!(w*9,h*16);}
        assert!(preview_active(Workspace::Game,true,true));
        assert!(!preview_active(Workspace::Game,false,true));
        assert!(!preview_active(Workspace::Game,true,false));
        assert!(!preview_active(Workspace::Ai,true,true));
    }
    #[test]fn playback_transitions(){
        let mut s=StudioState::default();s.pause();assert_eq!(s.playback,Playback::Stopped);
        s.play();s.pause();assert_eq!(s.playback,Playback::Paused);
        s.play();s.stop();assert_eq!(s.playback,Playback::Stopped);
    }
    #[test]fn layout_reset_keeps_workspace_and_playback(){
        let mut s=StudioState::default();s.workspace=Workspace::Ai;s.play();
        s.hierarchy=false;s.inspector=false;s.bottom=false;s.assistant=false;
        s.reset_layout();assert!(s.hierarchy&&s.inspector&&s.bottom&&s.assistant);
        assert_eq!(s.workspace,Workspace::Ai);assert_eq!(s.playback,Playback::Playing);
    }
}

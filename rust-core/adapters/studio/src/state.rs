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
pub fn compact_layout(width:f32,height:f32)->bool{width<1100.||height<560.}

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

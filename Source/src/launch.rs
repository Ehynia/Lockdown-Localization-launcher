#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Phase {Idle,Starting,Waiting,Running,Unconfirmed,Failed}
impl Phase {
 pub fn locked(self)->bool{matches!(self,Self::Starting|Self::Waiting|Self::Running)}
 pub fn pending(self)->bool{matches!(self,Self::Starting|Self::Waiting)}
 pub fn button_key(self)->usize{match self{Self::Starting=>40,Self::Waiting=>43,Self::Running=>41,_=>10}}
 pub fn status_key(self)->Option<usize>{match self{Self::Idle=>None,Self::Starting=>Some(40),Self::Waiting=>Some(44),Self::Running=>Some(42),Self::Unconfirmed=>Some(45),Self::Failed=>Some(46)}}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Handoff{Accepted,Manual,Failed}
pub struct Tracker{pub phase:Phase,deadline:u64,misses:u8,pub request:u64}
impl Tracker{
 pub fn new()->Self{Self{phase:Phase::Idle,deadline:0,misses:0,request:0}}
 pub fn start(&mut self,now:u64,external:bool)->u64{self.request=self.request.wrapping_add(1);self.phase=if external{Phase::Waiting}else{Phase::Starting};self.deadline=now+if external{180_000}else{120_000};self.misses=0;self.request}
 pub fn handoff(&mut self,request:u64,result:Handoff)->bool{
  let before=self.phase;
  if request==self.request&&self.phase.pending(){match result{Handoff::Accepted=>{},Handoff::Manual=>self.phase=Phase::Waiting,Handoff::Failed=>self.phase=Phase::Failed}}
  before!=self.phase
 }
 pub fn observe(&mut self,now:u64,found:Option<bool>)->bool{
  let before=self.phase;
  if found==Some(true){self.phase=Phase::Running;self.misses=0;}
  else if found==Some(false)&&self.phase==Phase::Running{self.misses+=1;if self.misses>=2{self.phase=Phase::Idle;self.misses=0;}}
  else if self.phase.pending()&&now>=self.deadline{self.phase=Phase::Unconfirmed;}
  before!=self.phase
 }
}
/// Real game executables; never mistake an updater or launcher for the game.
pub fn is_game_exe(name:&str)->bool{let n=name.to_ascii_lowercase();matches!(n.as_str(),"bpsr.exe"|"bpsr_steam.exe"|"bpsr_epic.exe"|"bpsr-win64-shipping.exe"|"bpsr_steam-win64-shipping.exe"|"bpsr_epic-win64-shipping.exe")}
#[cfg(test)]mod tests{use super::*;
 #[test]fn handoff_is_not_launch_confirmation(){let mut t=Tracker::new();let id=t.start(0,false);assert_eq!(t.phase,Phase::Starting);assert!(!t.handoff(id,Handoff::Accepted));assert!(!t.observe(1000,Some(false)));assert!(t.observe(2000,Some(true)));assert_eq!(t.phase,Phase::Running);assert!(!t.observe(3000,Some(false)));assert!(t.observe(4000,Some(false)));assert_eq!(t.phase,Phase::Idle);}
 #[test]fn external_wait_timeout_and_retry(){let mut t=Tracker::new();let id=t.start(0,true);t.handoff(id,Handoff::Manual);assert_eq!(t.phase,Phase::Waiting);assert!(t.observe(180000,None));assert_eq!(t.phase,Phase::Unconfirmed);let new_id=t.start(190000,false);assert!(!t.handoff(id,Handoff::Failed));assert!(t.handoff(new_id,Handoff::Failed));assert_eq!(t.phase,Phase::Failed);assert!(t.observe(200000,Some(true)));}
 #[test]fn process_names(){for x in ["BPSR.exe","BPSR_STEAM.EXE","BPSR_EPIC.exe"]{assert!(is_game_exe(x))}for x in ["BPSRLauncher.exe","steam.exe","StarLauncher.exe"]{assert!(!is_game_exe(x))}}
}

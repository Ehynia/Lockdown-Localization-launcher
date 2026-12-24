#[path="picker.rs"]
mod picker;
use std::result::Result::Ok;
use crate::dpi::{self,px,logical};
use crate::art::{self,wallpapers};
use crate::launch::{self,Tracker,Phase,Handoff};
use crate::{news,storage,repo,pso2};
use crate::news::{Feed,Filter,Source};
use windows_sys::Win32::UI::HiDpi::*;
use crate::core::{self,Game};
use std::{cell::RefCell,ffi::OsString,mem::{size_of,zeroed},os::windows::ffi::{OsStrExt,OsStringExt},path::{Path,PathBuf},ptr::{null,null_mut},sync::{Arc,atomic::{AtomicBool,Ordering},mpsc::{self,Receiver,Sender}},thread};
use windows_sys::Win32::{
    Foundation::*, Graphics::{Gdi::*,GdiPlus::*,Dwm::DwmSetWindowAttribute}, Storage::FileSystem::*, System::{Com::*,Diagnostics::ToolHelp::*,LibraryLoader::*,Registry::*}, UI::{Shell::*, Controls::*, Input::KeyboardAndMouse::{EnableWindow,IsWindowEnabled,SetCapture,GetCapture,ReleaseCapture}, WindowsAndMessaging::*},
};
const LIST:usize=101;const SEARCH:usize=102;const BROWSE:usize=103;const INSTALL:usize=104;const REMOVE:usize=105;const PLAY:usize=106;const STOP:usize=107;const TIMER:usize=1;
fn w(t:&str)->Vec<u16>{t.encode_utf16().chain([0]).collect()}
fn fromwide(v:&[u16])->OsString{OsString::from_wide(&v[..v.iter().position(|&x|x==0).unwrap_or(v.len())])}
unsafe fn txt(h:HWND,s:&str){SetWindowTextW(h,w(s).as_ptr());}
unsafe fn msg(h:HWND,s:&str,flags:MESSAGEBOX_STYLE)->i32{MessageBoxW(h,w(s).as_ptr(),w("Lockdown Localization").as_ptr(),flags)}
unsafe fn reg_open(root:HKEY,key:&str,view:u32)->Option<HKEY>{let mut h=null_mut();if RegOpenKeyExW(root,w(key).as_ptr(),0,KEY_READ|view,&mut h)==0{Some(h)}else{None}}
unsafe fn reg_value(key:HKEY,name:&str)->Option<OsString>{let mut bytes=0u32;let mut ty=0u32;if RegQueryValueExW(key,w(name).as_ptr(),null_mut(),&mut ty,null_mut(),&mut bytes)!=0||bytes>65536||!matches!(ty,REG_SZ|REG_EXPAND_SZ){return None}let mut b=vec![0u16;(bytes as usize+1)/2+1];if RegQueryValueExW(key,w(name).as_ptr(),null_mut(),&mut ty,b.as_mut_ptr() as *mut u8,&mut bytes)!=0{return None}
let mut value=fromwide(&b); if ty==REG_EXPAND_SZ {let text=value.to_string_lossy().into_owned();for (k,v) in std::env::vars(){if text.contains(&format!("%{k}%")){value=OsString::from(value.to_string_lossy().replace(&format!("%{k}%"),&v))}}}Some(value)}
fn registry_roots()->Vec<PathBuf>{
    let mut out=vec![];unsafe{
        for (root,key) in [(HKEY_CURRENT_USER,"Software\\Valve\\Steam"),(HKEY_LOCAL_MACHINE,"SOFTWARE\\Valve\\Steam")]{
            for view in [KEY_WOW64_32KEY,KEY_WOW64_64KEY]{if let Some(h)=reg_open(root,key,view){for n in ["SteamPath","InstallPath"]{if let Some(p)=reg_value(h,n){out.extend(core::steam_roots(Path::new(&p)))}}RegCloseKey(h);}}
        }
        for root in [HKEY_CURRENT_USER,HKEY_LOCAL_MACHINE]{for view in [KEY_WOW64_32KEY,KEY_WOW64_64KEY]{
            let key="SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
            if let Some(h)=reg_open(root,key,view){for i in 0..10000u32{let mut b=[0u16;512];let mut len=b.len() as u32;let r=RegEnumKeyExW(h,i,b.as_mut_ptr(),&mut len,null_mut(),null_mut(),null_mut(),null_mut());if r==ERROR_NO_MORE_ITEMS{break}if r!=0{continue}let sub=fromwide(&b);let mut subh=null_mut();
                let mut k:Vec<u16>=sub.encode_wide().chain([0]).collect();if RegOpenKeyExW(h,k.as_mut_ptr(),0,KEY_READ|view,&mut subh)!=0{continue}
                let name=reg_value(subh,"DisplayName").unwrap_or_default().to_string_lossy().to_ascii_lowercase();
                if name.contains("blue protocol")||name.contains("star resonance")||name.contains("starlauncher")||name.starts_with("bpsr"){
                    if let Some(p)=reg_value(subh,"InstallLocation"){out.push(PathBuf::from(p))}
                    if let Some(p)=reg_value(subh,"DisplayIcon"){let x=p.to_string_lossy();let filename=if let Some(v)=x.strip_prefix('"'){v.split('"').next().unwrap_or(v)}else{x.split(',').next().unwrap_or(&x)};if let Some(p)=Path::new(filename).parent(){out.push(p.to_owned())}}
                }RegCloseKey(subh);
            }RegCloseKey(h);}
        }}
    }out
}
unsafe fn choose_font(owner:HWND,title:&str)->Option<PathBuf>{
 use windows_sys::Win32::UI::Controls::Dialogs::*;
 let mut file=[0u16;32768];let mut dialog:OPENFILENAMEW=zeroed();
 let filter:Vec<u16>="Cyrillic font (*.ttf;*.otf)\0*.ttf;*.otf\0\0".encode_utf16().collect();
 let title=w(title);let initial=std::env::var("WINDIR").ok().map(|p|w(&format!("{p}\\Fonts")));
 dialog.lStructSize=size_of::<OPENFILENAMEW>() as u32;dialog.hwndOwner=owner;dialog.lpstrFilter=filter.as_ptr();
 dialog.lpstrFile=file.as_mut_ptr();dialog.nMaxFile=file.len() as u32;dialog.lpstrTitle=title.as_ptr();dialog.lpstrInitialDir=initial.as_ref().map_or(null(),|x|x.as_ptr());
 dialog.Flags=OFN_FILEMUSTEXIST|OFN_PATHMUSTEXIST|OFN_NOCHANGEDIR|OFN_EXPLORER;
 if GetOpenFileNameW(&mut dialog)!=0{Some(PathBuf::from(fromwide(&file)))}else{None}
}
fn fixed_drives()->Vec<PathBuf>{unsafe{let mask=GetLogicalDrives();(0..26).filter_map(|i|{if mask&(1<<i)==0{return None};let p=format!("{}:\\",char::from(b'A'+i));let drive=GetDriveTypeW(w(&p).as_ptr());if drive==3||drive==2{Some(PathBuf::from(p))}else{None}}).collect()}}
fn game_running(ps:bool)->Result<bool,String>{unsafe{
    let snap=CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS,0);if snap==INVALID_HANDLE_VALUE{return Err("Не удалось проверить запущенные процессы.".into())}
    let mut e:PROCESSENTRY32W=zeroed();e.dwSize=size_of::<PROCESSENTRY32W>() as u32;
    if Process32FirstW(snap,&mut e)==0{CloseHandle(snap);return Err("Не удалось прочитать список процессов.".into())}
    let mut found=false;loop{let name=fromwide(&e.szExeFile).to_string_lossy().to_ascii_lowercase();if (ps&&name=="pso2.exe")||(!ps&&launch::is_game_exe(&name)){found=true;break}if Process32NextW(snap,&mut e)==0{break}}
    CloseHandle(snap);Ok(found)
}}
fn launch_game(owner:HWND,g:&Game)->Handoff{unsafe{
 let com=CoInitializeEx(null(),COINIT_APARTMENTTHREADED as u32)>=0;
 let result=(||{
  if g.kind=="Steam"||g.is_pso2(){let uri=w(if g.is_pso2(){"steam://run/1056640"}else{"steam://run/3681810"});let ret=ShellExecuteW(owner,w("open").as_ptr(),uri.as_ptr(),null(),null(),SW_SHOWNORMAL);return if ret as isize>32{Handoff::Accepted}else{Handoff::Failed}}
  if g.kind=="Epic Games"{return Handoff::Manual}
  for ancestor in g.data.ancestors().take(7){for exe in ["Blue Protocol Star Resonance.exe","StarLauncher.exe","BPSRLauncher.exe","BPSR Launcher.exe"]{let f=ancestor.join(exe);if f.is_file(){let ret=ShellExecuteW(owner,w("open").as_ptr(),w(&core::display_path(&f)).as_ptr(),null(),w(&core::display_path(ancestor)).as_ptr(),SW_SHOWNORMAL);if ret as isize>32{return Handoff::Accepted}}}}
  Handoff::Manual
 })();if com{CoUninitialize();}result
}}
enum Event{Progress(String),Found(Vec<Game>),Done(bool,String),LaunchResult(u64,Handoff),NewsLoaded(Feed,bool),RepoLoaded(Option<repo::Manifest>,Option<repo::Manifest>),RepoCacheDone,PatchStage(usize)}
const SHOW_SETTINGS_CONTROLS:u32=WM_APP+31;
const ACTION_Y:i32=602;const ACTION_H:i32=78;const INSTALL_X:i32=740;const INSTALL_W:i32=230;const PLAY_X:i32=982;const PLAY_W:i32=244;
const UI_LANG:usize=108; const GAME_LANG:usize=109; const GAME_NAV:usize=111; const SETTINGS:usize=112;const MINIMIZE:usize=113;const QUIT:usize=114;const PREV:usize=115;const NEXT:usize=116;

use crate::lang::{self,LANGS};
struct State{other_art:Vec<Vec<u8>>,other_scaled:Option<Vec<Vec<u8>>>,game_fade:Option<(std::time::Instant,Surface,i32)>,dock_cache:RefCell<Option<Surface>>,rain_cache:RefCell<Option<Surface>>,last_rain:u64,ps:bool,ps_confirmed:bool,pending_switch:Option<bool>,bpsr_lang:usize,ps_manifest:repo::Manifest,window:HWND,list:HWND,ui_lang:HWND,game_lang:HWND,search:HWND,browse:HWND,install:HWND,remove:HWND,play:HWND,stop:HWND,settings_open:bool,settings_progress:u8,settings_last_frame:std::time::Instant,panel_cache:RefCell<Option<Surface>>,frame_cache:RefCell<Option<Surface>>,settings_children_visible:bool,settings_width:i32,chrome_hover:[u8;5],chrome_pressed:Option<usize>,hover:HWND,slide:usize,old_slide:usize,transition:Option<std::time::Instant>,transition_from:Option<Vec<u8>>,art:Vec<Vec<u8>>,scaled_art:Option<Vec<Vec<u8>>>,font:HFONT,action_font:HFONT,small:HFONT,chrome_font:HFONT,titlefont:HFONT,hero:HFONT,brush:HBRUSH,games:Vec<Game>,rx:Receiver<Event>,tx:Sender<Event>,cancel:Arc<AtomicBool>,busy:bool,searching:bool,ui:usize,patch_lang:usize,status:usize,status_extra:String,patch_status_cached:usize,launch:Tracker,launch_clock:std::time::Instant,next_launch_poll:u64,news_data:Feed,news_cache:RefCell<Option<Surface>>,news_filter:Filter,news_busy:bool,news_fresh:bool,news_hover:Option<usize>,next_news_poll:u64,manifest:Option<repo::Manifest>,repo_busy:bool,repo_cache_busy:bool,next_repo_poll:u64}
thread_local!{static STATE:RefCell<Option<State>>=const{RefCell::new(None)};}
struct Surface{dc:HDC,bmp:HBITMAP,previous:HGDIOBJ,bits:*mut u8,width:i32,height:i32}
impl Surface{
 unsafe fn new(reference:HDC,width:i32,height:i32)->Option<Self>{
  let mut bi:BITMAPINFO=zeroed();bi.bmiHeader.biSize=size_of::<BITMAPINFOHEADER>() as u32;bi.bmiHeader.biWidth=width;bi.bmiHeader.biHeight=-height;bi.bmiHeader.biPlanes=1;bi.bmiHeader.biBitCount=32;bi.bmiHeader.biCompression=BI_RGB;
  let dc=CreateCompatibleDC(reference);if dc.is_null(){return None}
  let mut bits=null_mut();let bmp=CreateDIBSection(reference,&bi,DIB_RGB_COLORS,&mut bits,null_mut(),0);
  if bmp.is_null()||bits.is_null(){if !bmp.is_null(){DeleteObject(bmp as HGDIOBJ);}DeleteDC(dc);return None}
  let previous=SelectObject(dc,bmp as HGDIOBJ);
  Some(Self{dc,bmp,previous,bits:bits as *mut u8,width,height})
 }
 unsafe fn bytes(&mut self)->&mut [u8]{std::slice::from_raw_parts_mut(self.bits,(self.width*self.height*4) as usize)}
}
impl Drop for Surface{fn drop(&mut self){unsafe{SelectObject(self.dc,self.previous);DeleteObject(self.bmp as HGDIOBJ);DeleteDC(self.dc);}}}
unsafe fn scale_wallpapers(hwnd:HWND,art:&[Vec<u8>])->Option<Vec<Vec<u8>>>{
 let dc=GetDC(hwnd);if dc.is_null(){return None}
 let surface=Surface::new(dc,px(1280),px(720));ReleaseDC(hwnd,dc);let mut surface=surface?;
 let mut bi:BITMAPINFO=zeroed();bi.bmiHeader.biSize=size_of::<BITMAPINFOHEADER>() as u32;bi.bmiHeader.biWidth=art::WIDTH;bi.bmiHeader.biHeight=-art::HEIGHT;bi.bmiHeader.biPlanes=1;bi.bmiHeader.biBitCount=32;bi.bmiHeader.biCompression=BI_RGB;
 SetStretchBltMode(surface.dc,HALFTONE as i32);SetBrushOrgEx(surface.dc,0,0,null_mut());
 let mut images=Vec::with_capacity(art.len());
 for image in art{
  if StretchDIBits(surface.dc,0,0,surface.width,surface.height,0,0,art::WIDTH,art::HEIGHT,image.as_ptr() as *const _,&bi,DIB_RGB_COLORS,SRCCOPY)==0{return None}
  GdiFlush();let mut pixels=surface.bytes().to_vec();art::stamp_icon(&mut pixels,surface.width,surface.height);images.push(pixels);
 }
 Some(images)
}
fn cfg()->Option<PathBuf>{storage::settings_path()}
fn read_settings()->(usize,usize,usize){let s=storage::read_settings();let mut it=s.split_whitespace();let a=it.next().and_then(|v| LANGS.iter().position(|l|l.code==v)).unwrap_or(0);let b=it.next().map(lang::patch_from_saved).unwrap_or(0);(a,b,it.next().and_then(|v|v.parse::<usize>().ok()).filter(|v|*v<3).unwrap_or(0))}
fn save_settings(a:usize,b:usize,slide:usize){if let Some(p)=cfg(){if let Some(parent)=p.parent(){let _=std::fs::create_dir_all(parent);}let _=storage::atomic_write(&p,format!("{} {} {slide}",LANGS[a].code,LANGS[b].code).as_bytes());}}
fn color(r:u8,g:u8,b:u8)->u32{r as u32|(g as u32)<<8|(b as u32)<<16}
const WHITE:u32=0xf5f2ee; const MUTED:u32=0xb9a99b;
unsafe fn rect_fill(dc:HDC,r:RECT,c:u32){let br=CreateSolidBrush(c);FillRect(dc,&r,br);DeleteObject(br as HGDIOBJ);}
unsafe fn rounded(dc:HDC,r:RECT,c:u32,rad:i32){rounded_alpha(dc,r,c,rad,255)}
unsafe fn rounded_alpha(dc:HDC,r:RECT,c:u32,rad:i32,alpha:u8){
 let mut gfx:*mut GpGraphics=null_mut();
 if GdipCreateFromHDC(dc,&mut gfx)!=0{if alpha==255{rect_fill(dc,r,c);}return;}
 GdipSetSmoothingMode(gfx,SmoothingModeAntiAlias8x8);
 GdipSetPixelOffsetMode(gfx,PixelOffsetModeHalf);
 let mut path:*mut GpPath=null_mut();
 let argb=((alpha as u32)<<24)|((c&255)<<16)|(c&0xff00)|((c>>16)&255);
 let mut brush:*mut GpSolidFill=null_mut();
 let width=(r.right-r.left) as f32;let height=(r.bottom-r.top) as f32;
 let diameter=(rad as f32).min(width).min(height).max(1.0);let x=r.left as f32;let y=r.top as f32;
 if GdipCreatePath(FillModeAlternate,&mut path)==0{
  GdipAddPathArc(path,x,y,diameter,diameter,180.0,90.0);
  GdipAddPathArc(path,x+width-diameter,y,diameter,diameter,270.0,90.0);
  GdipAddPathArc(path,x+width-diameter,y+height-diameter,diameter,diameter,0.0,90.0);
  GdipAddPathArc(path,x,y+height-diameter,diameter,diameter,90.0,90.0);
  GdipClosePathFigure(path);
  if GdipCreateSolidFill(argb,&mut brush)==0{
   GdipFillPath(gfx,brush as *mut GpBrush,path);
   GdipDeleteBrush(brush as *mut GpBrush);
  }
  GdipDeletePath(path);
 }
 GdipDeleteGraphics(gfx);
}
unsafe fn text_width(window:HWND,font:HFONT,label:&str)->i32{
 let dc=GetDC(window);if dc.is_null(){return 100}
 let old=SelectObject(dc,font as HGDIOBJ);let text=w(label);let mut size:SIZE=zeroed();
 let ok=GetTextExtentPoint32W(dc,text.as_ptr(),(text.len()-1) as i32,&mut size);
 SelectObject(dc,old);ReleaseDC(window,dc);if ok!=0{size.cx}else{100}
}
unsafe fn text_at(dc:HDC,font:HFONT,s:&str,x:i32,y:i32,width:i32,height:i32,c:u32,flags:u32){let old=SelectObject(dc,font as HGDIOBJ);SetBkMode(dc,TRANSPARENT as i32);SetTextColor(dc,c);let mut r=RECT{left:x,top:y,right:x+width,bottom:y+height};let mut t=w(s);DrawTextW(dc,t.as_mut_ptr(),(t.len()-1) as i32,&mut r,flags);SelectObject(dc,old);}
fn scale_rect(r:RECT)->RECT{RECT{left:px(r.left),top:px(r.top),right:px(r.right),bottom:px(r.bottom)}}
unsafe fn rounded_logical(dc:HDC,r:RECT,c:u32,rad:i32){rounded(dc,scale_rect(r),c,px(rad))}
unsafe fn text_logical(dc:HDC,font:HFONT,s:&str,x:i32,y:i32,width:i32,height:i32,c:u32,flags:u32){text_at(dc,font,s,px(x),px(y),px(x+width)-px(x),px(y+height)-px(y),c,flags)}
unsafe fn make_font(size:i32,weight:i32)->HFONT{CreateFontW(-px(size),0,0,0,weight,0,0,0,DEFAULT_CHARSET as u32,0,0,CLEARTYPE_QUALITY as u32,0,w("Segoe UI").as_ptr())}
unsafe fn monitor_work(hwnd:HWND)->RECT{let mut info:MONITORINFO=zeroed();info.cbSize=size_of::<MONITORINFO>() as u32;let monitor=MonitorFromWindow(hwnd,MONITOR_DEFAULTTONEAREST);if GetMonitorInfoW(monitor,&mut info)!=0{return info.rcWork}let mut r:RECT=zeroed();SystemParametersInfoW(SPI_GETWORKAREA,0,&mut r as *mut _ as *mut _,0);r}
unsafe fn btn_label(h:HWND,label:&str){txt(h,label);InvalidateRect(h,null(),0);}
unsafe fn combo_selected(h:HWND)->Option<usize>{let i=SendMessageW(h,CB_GETCURSEL,0,0);if i<0{None}else{Some(i as usize)}}
unsafe fn combo_add(h:HWND,v:&str){SendMessageW(h,CB_ADDSTRING,0,w(v).as_ptr() as isize);}
impl State{
 unsafe fn select_game(&mut self,ps:bool){
  if self.launch.phase.pending()||self.ps==ps{return}
  if self.busy{if self.searching{self.pending_switch=Some(ps);self.cancel.store(true,Ordering::Relaxed);}return}
  // Consent applies only to the experimental game selection, once per launcher session.
  // Cancel leaves the currently selected game and its files untouched.
  if ps&&!self.ps_confirmed{
   if self.localized_msg(62,MB_OKCANCEL|MB_ICONINFORMATION|MB_DEFBUTTON2)!=IDOK{return}
   self.ps_confirmed=true;
  }
  let old_nav=self.nav_y();
  let snapshot=self.frame_cache.try_borrow().ok().and_then(|f|{let old=f.as_ref()?;let new=Surface::new(old.dc,old.width,old.height)?;if BitBlt(new.dc,0,0,old.width,old.height,old.dc,0,0,SRCCOPY)==0{None}else{Some(new)}});
  let previous=if snapshot.is_none(){Some(self.blended_wallpaper())}else{None};

  if !self.ps{self.bpsr_lang=self.patch_lang;}self.ps=ps;self.patch_lang=if ps{0}else{self.bpsr_lang};
  std::mem::swap(&mut self.art,&mut self.other_art);std::mem::swap(&mut self.scaled_art,&mut self.other_scaled);
  self.slide=0;self.old_slide=0;self.transition_from=previous;self.transition=self.transition_from.as_ref().map(|_|std::time::Instant::now());
  self.game_fade=snapshot.map(|f|(std::time::Instant::now(),f,old_nav));

  self.games.clear();self.launch=Tracker::new();self.status=18;self.status_extra.clear();self.news_cache.get_mut().take();self.panel_cache.get_mut().take();self.frame_cache.get_mut().take();
  self.settings_open=false;self.label_languages();self.start_scan(0,None);self.prefetch_selected();
 }
 unsafe fn selected(&self)->Option<&Game>{combo_selected(self.list).and_then(|i|self.games.get(i))}
 fn t(&self,k:usize)->&'static str{lang::tr(self.ui,k)}
 unsafe fn localized_msg(&self,key:usize,flags:MESSAGEBOX_STYLE)->i32{msg(self.window,self.t(key),flags)}
 unsafe fn redraw(&self){InvalidateRect(self.window,null(),0);}
 unsafe fn label_games(&self){let index=combo_selected(self.list);SendMessageW(self.list,CB_RESETCONTENT,0,0);for g in &self.games{let label=g.label().replace("Отдельный лаунчер","Standalone");combo_add(self.list,&label);}if !self.games.is_empty(){SendMessageW(self.list,CB_SETCURSEL,index.unwrap_or(0).min(self.games.len()-1),0);}else{combo_add(self.list,self.t(19));SendMessageW(self.list,CB_SETCURSEL,0,0);}}
 unsafe fn label_languages(&self){
  SendMessageW(self.game_lang,CB_RESETCONTENT,0,0);
  if self.ps{combo_add(self.game_lang,LANGS[0].name);}else{for i in lang::patch_indices(){combo_add(self.game_lang,LANGS[i].name);}}
  SendMessageW(self.game_lang,CB_SETCURSEL,lang::patch_row(self.patch_lang),0);
  for (h,k) in [(self.search,5),(self.browse,6),(self.stop,7),(self.install,8),(self.remove,9),(self.play,10)]{btn_label(h,self.t(k));}
  self.label_games();self.redraw();
 }
 unsafe fn sync(&mut self){
  self.panel_cache.get_mut().take();self.news_cache.get_mut().take();
  self.patch_status_cached=self.patch_status();if let Some(g)=self.selected(){storage::remember_client(g,match self.patch_status_cached{21=>"installed",24=>"changed",23=>"other_translation",56=>"update_available",_=>"not_installed"});}let has_game=self.selected().is_some();let locked=self.launch.phase.locked();let can_remove=self.selected().is_some_and(|g|if g.is_pso2(){pso2::backup_exists(g)}else{g.backup().exists()});
  if !self.settings_open&&self.settings_children_visible{
   self.settings_children_visible=false;
   for h in self.settings_controls(){ShowWindow(h,SW_HIDE);}
  }
  // The main screen is always focused on two actions: set the language, then play.
  let phase=self.launch.phase;
  let play_label=if phase.button_key()==10{format!("▶  {}",self.t(10))}else{self.t(phase.button_key()).to_owned()};btn_label(self.play,&play_label);
  let settings_label=self.chrome_label(0);
  self.settings_width=(logical(text_width(self.window,self.chrome_font,&settings_label))+24).clamp(72,270);
  InvalidateRect(self.window,null(),0);
  btn_label(self.install,self.t(if !has_game{39}else if self.patch_status_cached==21{25}else if self.patch_status_cached==56{57}else{8}));
  EnableWindow(self.search,(!self.busy) as i32);EnableWindow(self.browse,(!self.busy) as i32);
  let available=self.package_available();let can_install=available&&self.patch_status_cached!=21;
  EnableWindow(self.install,(!self.busy&&available&&(!has_game||can_install&&!locked)) as i32);
  EnableWindow(self.remove,(!self.busy&&can_remove&&!locked) as i32);
  EnableWindow(self.play,(!self.busy&&has_game&&!locked) as i32);
  EnableWindow(self.stop,(self.busy&&self.searching) as i32);
  EnableWindow(self.list,(!self.busy&&has_game&&!locked) as i32);EnableWindow(self.game_lang,(!self.busy&&!self.ps) as i32);
  for h in [self.search,self.browse,self.stop,self.install,self.remove,self.play]{InvalidateRect(h,null(),0);}
  self.redraw();
 }
 unsafe fn apply_dpi(&mut self,new_dpi:u32,suggested:RECT){
  // Use real monitor pixels; fit the entire launcher in the available work area.
  let center=POINT{x:suggested.left+(suggested.right-suggested.left)/2,y:suggested.top+(suggested.bottom-suggested.top)/2};
  let monitor=MonitorFromPoint(center,MONITOR_DEFAULTTONEAREST);
  let mut info:MONITORINFO=zeroed();info.cbSize=size_of::<MONITORINFO>() as u32;
  let work=if GetMonitorInfoW(monitor,&mut info)!=0{info.rcWork}else{monitor_work(self.window)};
  for h in [self.ui_lang,self.game_lang,self.list]{SendMessageW(h,CB_SHOWDROPDOWN,0,0);}
  dpi::set(dpi::fit_dpi(new_dpi,work.right-work.left,work.bottom-work.top));
  self.scaled_art=scale_wallpapers(self.window,&self.art);self.other_scaled=scale_wallpapers(self.window,&self.other_art);if self.scaled_art.is_none()||self.other_scaled.is_none(){self.scaled_art=None;self.other_scaled=None;}self.transition=None;self.transition_from=None;self.game_fade=None;self.frame_cache.get_mut().take();self.panel_cache.get_mut().take();self.dock_cache.get_mut().take();self.rain_cache.get_mut().take();
  let old=[self.font,self.action_font,self.small,self.chrome_font,self.titlefont,self.hero];
  self.font=make_font(18,600);self.action_font=make_font(22,600);self.small=make_font(15,400);self.chrome_font=make_font(15,600);self.titlefont=make_font(33,600);self.hero=make_font(55,700);
  let x=suggested.left.clamp(work.left,(work.right-px(1280)).max(work.left));
  let y=suggested.top.clamp(work.top,(work.bottom-px(720)).max(work.top));
  SetWindowPos(self.window,null_mut(),x,y,px(1280),px(720),SWP_NOZORDER|SWP_NOACTIVATE);
  for (h,x,y,w,hgt,font) in [(self.ui_lang,786,188,430,38,self.small),(self.game_lang,142,620,300,38,self.small),(self.list,786,274,430,38,self.small),(self.search,786,316,215,41,self.font),(self.browse,1009,316,207,41,self.font),(self.stop,786,362,430,30,self.font),(self.remove,786,489,430,44,self.font),(self.install,INSTALL_X,ACTION_Y,INSTALL_W,ACTION_H,self.action_font),(self.play,PLAY_X,ACTION_Y,PLAY_W,ACTION_H,self.action_font)]{
    SendMessageW(h,WM_SETFONT,font as usize,0);MoveWindow(h,px(x),px(y),px(x+w)-px(x),px(y+hgt)-px(y),1);
  }
  for f in old{DeleteObject(f as HGDIOBJ);}
  self.sync();
 }
 fn settings_controls(&self)->[HWND;6]{[self.ui_lang,self.list,self.search,self.browse,self.stop,self.remove]}
 unsafe fn toggle_settings(&mut self){
  self.settings_open=!self.settings_open;self.settings_last_frame=std::time::Instant::now();
  if !self.settings_open&&self.settings_children_visible{self.settings_children_visible=false;for h in self.settings_controls(){ShowWindow(h,SW_HIDE);}}
  let label=self.chrome_label(0);self.settings_width=(logical(text_width(self.window,self.chrome_font,&label))+24).clamp(72,270);
  self.redraw();
 }
 unsafe fn set_slide(&mut self,index:usize){if index>=self.art.len()||index==self.slide{return}let previous=if self.transition.is_some(){Some(self.blended_wallpaper())}else{None};self.old_slide=self.slide;self.slide=index;self.transition_from=previous;self.transition=Some(std::time::Instant::now());save_settings(self.ui,if self.ps{self.bpsr_lang}else{self.patch_lang},self.slide);self.redraw();}
 fn chrome_rect(&self,index:usize)->RECT{match index{
  0=>RECT{left:1155-self.settings_width,top:21,right:1155,bottom:53},
  1=>RECT{left:1165,top:21,right:1203,bottom:53},
  2=>RECT{left:1210,top:21,right:1248,bottom:53},
  3=>RECT{left:144,top:504,right:178,bottom:544},
  _=>RECT{left:278,top:504,right:312,bottom:544},
 }}
 fn chrome_label(&self,index:usize)->String{match index{
  0=>format!("{}  {}",if self.settings_open{"‹"}else{"⚙"},self.t(if self.settings_open{38}else{37})),
  1=>"—".into(),2=>"×".into(),3=>"‹".into(),_=>"›".into()
 }}
 fn chrome_hit(&self,x:i32,y:i32)->Option<usize>{(0..if self.settings_open{3}else{5}).find(|&i|{let r=self.chrome_rect(i);x>=r.left&&x<r.right&&y>=r.top&&y<r.bottom})}
 unsafe fn chrome_action(&mut self,index:usize){match index{0=>self.toggle_settings(),1=>{ShowWindow(self.window,SW_MINIMIZE);},2=>{PostMessageW(self.window,WM_CLOSE,0,0);},3=>self.set_slide((self.slide+self.art.len()-1)%self.art.len()),4=>self.set_slide((self.slide+1)%self.art.len()),_=>{}}}
 unsafe fn gallery_tick(&mut self){
  if IsIconic(self.window)!=0 || IsWindowVisible(self.window)==0{return}
  let mut changed=false;
  let ms=self.now_ms();let cadence=if GetForegroundWindow()==self.window{16}else{80};
  if ms.saturating_sub(self.last_rain)>=cadence{self.last_rain=ms;changed=true;}
  if let Some((t,_,_))=&self.game_fade{if t.elapsed().as_millis()>=crate::visual::TRANSITION_MS as u128{self.game_fade=None;}changed=true;}
  let before=self.settings_progress;let now=std::time::Instant::now();let elapsed=now.duration_since(self.settings_last_frame).as_millis() as u64;self.settings_last_frame=now;self.settings_progress=crate::animation::panel_step(before,self.settings_open,elapsed);changed|=before!=self.settings_progress;
  if let Some(t)=self.transition{if t.elapsed().as_millis()>=crate::visual::TRANSITION_MS as u128{self.transition=None;self.transition_from=None;}changed=true;}
  let mut point:POINT=zeroed();let current=if GetCursorPos(&mut point)!=0{WindowFromPoint(point)}else{null_mut()};
  let (hot,news_hot)=if current==self.window{ScreenToClient(self.window,&mut point);let x=logical(point.x);let y=logical(point.y);(self.chrome_hit(x,y),self.news_hit(x,y))}else{(None,None)};
  if news_hot!=self.news_hover{self.news_hover=news_hot;self.news_cache.get_mut().take();changed=true;}
  // Animate a single composited frame. No separate child surface is repainted over the art.
  for i in 0..5{let before=self.chrome_hover[i];self.chrome_hover[i]=crate::animation::hover_step(before,hot==Some(i));changed|=before!=self.chrome_hover[i];}
  if current!=self.hover{
   let old=self.hover;self.hover=current;
   for h in [old,current]{if !h.is_null()&&GetParent(h)==self.window{InvalidateRect(h,null(),0);}}
  }
  if changed{self.redraw();}
 }
 fn remote_package(&self)->Option<&repo::Package>{if self.ps{self.ps_manifest.package("ru")}else{self.manifest.as_ref().and_then(|m|m.package(LANGS[self.patch_lang].code))}}
 fn package_available(&self)->bool{self.remote_package().is_some()}
 unsafe fn patch_status(&self)->usize{
  if !self.package_available(){return 12}
  let Some(g)=self.selected()else{return 19};
  let Some(package)=self.remote_package()else{return 12};let hashes=package.hashes();
  if g.is_pso2(){pso2::status(g,package)}else{g.status_for_hashes(&hashes)}
 }
 unsafe fn prefetch_selected(&mut self){
  if self.repo_cache_busy{return}let Some(p)=self.remote_package().cloned()else{return};let Some(root)=storage::root()else{return};
  self.repo_cache_busy=true;let tx=self.tx.clone();thread::spawn(move||{if let Err(e)=repo::obtain(&root,&p,|_,_|{}){storage::log_error(&e);}let _=tx.send(Event::RepoCacheDone);});
 }
 unsafe fn poll_repo(&mut self){
  if self.repo_busy||self.now_ms()<self.next_repo_poll{return}
  self.repo_busy=true;let tx=self.tx.clone();
  thread::spawn(move||{let result=repo::refresh_manifest().ok();let ps=repo::refresh_pso2_manifest().ok();let _=tx.send(Event::RepoLoaded(result,ps));});
 }
 unsafe fn start_scan(&mut self,mode:u8,root:Option<PathBuf>){
  if self.busy{return}self.busy=true;self.searching=true;self.status=18;self.status_extra.clear();self.cancel.store(false,Ordering::Relaxed);self.sync();
  let ps=self.ps;let tx=self.tx.clone();let cancel=self.cancel.clone();thread::spawn(move||{
   let (roots,depth)=match mode{1=>(fixed_drives(),None),2=>(vec![root.unwrap()],None),_=>( {let mut r=storage::previous_client_for(ps).into_iter().collect::<Vec<_>>();r.extend(core::common_roots());r.extend(registry_roots());r},Some(9))};
   let list=core::scan(roots,depth,&cancel,|p|{let _=tx.send(Event::Progress(core::display_path(p)));}).into_iter().filter(|g|g.is_pso2()==ps).collect();let _=tx.send(Event::Found(list));
  });
 }
 unsafe fn finish_scan(&mut self,list:Vec<Game>){let was_cancelled=self.cancel.load(Ordering::Relaxed);let prior=self.selected().map(|g|g.data.clone()).or_else(||storage::previous_client_for(self.ps));self.games.extend(list);core::sort_games(&mut self.games);self.label_games();if !self.games.is_empty(){let index=prior.and_then(|p|self.games.iter().position(|g|g.data==p)).unwrap_or(0);SendMessageW(self.list,CB_SETCURSEL,index,0);}
  self.busy=false;self.searching=false;if let Some(ps)=self.pending_switch.take(){self.select_game(ps);if self.ps==ps{return}}self.status=if was_cancelled{34}else if self.games.is_empty(){19}else{20};self.status_extra.clear();self.sync();
 }
 unsafe fn act(&mut self,remove:bool){
  if self.busy||self.launch.phase.locked(){return}
  if !remove&&self.selected().is_none(){self.settings_open=true;self.sync();return}
  if !remove&&!self.package_available(){return}
  let Some(g)=self.selected().cloned()else{return};
  match game_running(self.ps){Ok(false)=>{},Ok(true)=>{self.localized_msg(27,MB_ICONWARNING);return},Err(_)=>{self.localized_msg(26,MB_ICONWARNING);return}}
  let destination=if g.is_pso2(){g.data.join("data")}else{g.patch()};
  let extra=if g.is_pso2()&&!remove{format!("\n\n{}",self.t(59))}else{String::new()};
  let prompt=format!("{}\n\n{}{}",self.t(if remove{29}else{28}),core::display_path(&destination),extra);
  if msg(self.window,&prompt,MB_YESNO|MB_ICONQUESTION)!=IDYES{return}
  let font=if g.is_pso2()&&!remove{match choose_font(self.window,self.t(58)){Some(f)=>Some(f),None=>return}}else{None};
  let remote=if remove&&!g.is_pso2(){None}else{self.remote_package().cloned()};
  self.busy=true;self.searching=false;self.status=if remote.is_some(){55}else{36};self.status_extra.clear();self.sync();
  let tx=self.tx.clone();thread::spawn(move||{
   let r=(||->Result<String,String>{
    if g.is_pso2(){let p=remote.as_ref().ok_or("PSO2 localization unavailable")?;let root=storage::root().ok_or("Launcher data directory unavailable")?;let _=tx.send(Event::PatchStage(36));return pso2::apply(&g,p,&root,font,remove)}
    if remove{return core::uninstall(&g).map_err(|e|e.to_string())}
    if let Some(p)=remote{
     let root=storage::root().ok_or("Launcher data directory unavailable")?;
     let files=repo::obtain(&root,&p,|_,_|{let _=tx.send(Event::PatchStage(55));})?;
     // The user may have started the game while the downloading thread was active.
     match game_running(false){Ok(false)=>{},_=>return Err("Закройте игру перед установкой.".into())}
     let _=tx.send(Event::PatchStage(36));return core::install_package(&g,files,&p.hashes()).map_err(|e|e.to_string())
    }
    Err("Translation package is unavailable. Connect to the internet and retry.".into())
   })();
   let (ok,s)=match r{Ok(s)=>(true,s),Err(e)=>(false,e)};let _=tx.send(Event::Done(ok,s));
  });
 }
 unsafe fn choose(&mut self){let mut name=[0u16;260];let title=w(self.t(35));let mut bi:BROWSEINFOW=zeroed();bi.hwndOwner=self.window;bi.pszDisplayName=name.as_mut_ptr();bi.lpszTitle=title.as_ptr();bi.ulFlags=BIF_RETURNONLYFSDIRS|BIF_NEWDIALOGSTYLE;let id=SHBrowseForFolderW(&bi);if id.is_null(){return}let mut buf=[0u16;260];let ok=SHGetPathFromIDListW(id,buf.as_mut_ptr());CoTaskMemFree(id as *const _);if ok!=0{self.start_scan(2,Some(PathBuf::from(fromwide(&buf))))}}
 fn now_ms(&self)->u64{self.launch_clock.elapsed().as_millis() as u64}
 unsafe fn play(&mut self){
  if self.busy||self.launch.phase.locked(){return}
  let Some(g)=self.selected().cloned()else{return};
  if game_running(self.ps)==Ok(true){let now=self.now_ms();self.launch.observe(now,Some(true));self.sync();return}
  let now=self.now_ms();let request=self.launch.start(now,g.kind!="Steam"&&!g.is_pso2());
  self.next_launch_poll=now;self.sync();
  let tx=self.tx.clone();let owner=self.window as usize;
  thread::spawn(move||{let result=launch_game(owner as HWND,&g);let _=tx.send(Event::LaunchResult(request,result));});
 }
 unsafe fn poll_launch(&mut self){
  let now=self.now_ms();if self.launch.phase.pending(){InvalidateRect(self.play,null(),0);}
  if now<self.next_launch_poll{return}self.next_launch_poll=now+800;
  let found=game_running(self.ps).ok();if self.launch.observe(now,found){self.sync();}
 }
 unsafe fn poll(&mut self){let events:Vec<_>=self.rx.try_iter().collect();for e in events{match e{Event::RepoLoaded(m,ps)=>{self.repo_busy=false;self.next_repo_poll=self.now_ms()+if m.is_some(){1_800_000}else{300_000};if let Some(m)=m{self.manifest=Some(m);}if let Some(p)=ps{self.ps_manifest=p;}self.sync();self.prefetch_selected();},Event::RepoCacheDone=>{self.repo_cache_busy=false;self.redraw();},Event::PatchStage(key)=>{self.status=key;self.panel_cache.get_mut().take();self.redraw();},Event::NewsLoaded(feed,fresh)=>{self.news_data=feed;self.news_cache.get_mut().take();self.news_fresh=fresh;self.news_busy=false;self.next_news_poll=self.now_ms()+if fresh{1_800_000}else{300_000};self.redraw();},Event::LaunchResult(request,result)=>{if self.launch.handoff(request,result){self.sync();}},Event::Progress(p)=>{self.status_extra=p;self.panel_cache.get_mut().take();self.redraw();},Event::Found(v)=>self.finish_scan(v),Event::Done(ok,s)=>{self.busy=false;self.status=if ok{25}else{26};self.status_extra.clear();self.sync();let translated: String=if ok{self.t(25).into()}else if self.ui==0{s.clone()}else{self.t(26).into()};if !ok{storage::log_error(&s);}msg(self.window,&translated,if ok{MB_ICONINFORMATION}else{MB_ICONWARNING});}}}}
 fn display_art(&self)->&[Vec<u8>]{self.scaled_art.as_deref().unwrap_or(&self.art)}
 fn blended_wallpaper(&self)->Vec<u8>{let a=self.fade_alpha();let art=self.display_art();let from=self.transition_from.as_deref().unwrap_or(&art[self.old_slide]);crate::animation::blend_frame(from,&art[self.slide],a)}
 fn fade_alpha(&self)->u16{self.transition.map(|t|crate::visual::easing_ms(t.elapsed().as_millis() as u64) as u16).unwrap_or(255)}
 fn news_rect(&self,index:usize)->RECT{match index{
  0=>RECT{left:1194,top:119,right:1229,bottom:151},
  1=>RECT{left:852,top:165,right:963,bottom:197},
  2=>RECT{left:968,top:165,right:1080,bottom:197},
  3=>RECT{left:1085,top:165,right:1229,bottom:197},
  4..=6=>{let y=207+(index as i32-4)*76;RECT{left:852,top:y,right:1229,bottom:y+70}},
  _=>RECT{left:1000,top:466,right:1229,bottom:501}
 }}
 fn news_hit(&self,x:i32,y:i32)->Option<usize>{if self.settings_open||self.settings_progress>0{return None} if self.ps{let r=self.news_rect(7);return (x>=r.left&&x<r.right&&y>=r.top&&y<r.bottom).then_some(7)}
  (0..8).find(|&i|{let r=self.news_rect(i);x>=r.left&&x<r.right&&y>=r.top&&y<r.bottom})
 }
 unsafe fn refresh_news(&mut self){
  if self.news_busy{return}self.news_busy=true;self.news_cache.get_mut().take();self.redraw();
  let old=self.news_data.clone();let tx=self.tx.clone();
  thread::spawn(move||{let (feed,fresh)=news::refresh(old);storage::save_news(&feed);let _=tx.send(Event::NewsLoaded(feed,fresh));});
 }
 unsafe fn poll_news(&mut self){if !self.news_busy&&self.now_ms()>=self.next_news_poll{self.refresh_news();}}
 unsafe fn news_action(&mut self,i:usize){
  if self.ps{if i==7{ShellExecuteW(self.window,w("open").as_ptr(),w("https://pso2.com/players/").as_ptr(),null(),null(),SW_SHOWNORMAL);}return}
  match i{0=>self.refresh_news(),1=>{self.news_filter=Filter::All;self.news_cache.get_mut().take();self.redraw();},2=>{self.news_filter=Filter::Site;self.news_cache.get_mut().take();self.redraw();},3=>{self.news_filter=Filter::Steam;self.news_cache.get_mut().take();self.redraw();},
   4..=6=>{let items=self.news_data.shown(self.news_filter);if let Some(item)=items.get(i-4){ShellExecuteW(self.window,w("open").as_ptr(),w(&item.url).as_ptr(),null(),null(),SW_SHOWNORMAL);}},
   7=>{ShellExecuteW(self.window,w("open").as_ptr(),w(if self.news_filter==Filter::Steam{news::STEAM}else{news::SITE}).as_ptr(),null(),null(),SW_SHOWNORMAL);},
   _=>{}
  }
 }
 unsafe fn paint_news_content(&self,dc:HDC,ox:i32,oy:i32){
  let accent=color(112,223,230);let muted=color(153,170,191);
  let round=|dc:HDC,r:RECT,c:u32,rad:i32|{let a=scale_rect(r);rounded(dc,RECT{left:a.left-ox,top:a.top-oy,right:a.right-ox,bottom:a.bottom-oy},c,px(rad));};
  let text=|dc:HDC,font:HFONT,label:&str,x:i32,y:i32,width:i32,height:i32,c:u32,flags:u32|{text_at(dc,font,label,px(x)-ox,px(y)-oy,px(x+width)-px(x),px(y+height)-px(y),c,flags);};
  text(dc,self.titlefont,self.t(47),852,117,322,39,WHITE,DT_LEFT|DT_SINGLELINE|DT_VCENTER|DT_END_ELLIPSIS|DT_NOPREFIX);
  for (i,label,active) in [(0,"↻",false),(1,self.t(48),self.news_filter==Filter::All),(2,self.t(49),self.news_filter==Filter::Site),(3,"Steam",self.news_filter==Filter::Steam)]{
   let r=self.news_rect(i);let hot=self.news_hover==Some(i);let c=if active{color(36,75,84)}else if hot{color(47,65,84)}else{color(30,45,63)};
   round(dc,r,c,12);
   text(dc,if i==0{self.font}else{self.small},label,r.left+4,r.top,r.right-r.left-8,r.bottom-r.top,if active{accent}else{WHITE},DT_CENTER|DT_SINGLELINE|DT_VCENTER|DT_END_ELLIPSIS|DT_NOPREFIX);
  }
  let items=self.news_data.shown(self.news_filter);
  if items.is_empty(){text(dc,self.font,self.t(52),854,241,370,76,muted,DT_CENTER|DT_WORDBREAK);}
  for (i,item) in items.iter().enumerate(){
   let r=self.news_rect(i+4);let hot=self.news_hover==Some(i+4);
   round(dc,r,if hot{color(42,59,78)}else{color(27,41,58)},12);
   let source=if item.source==Source::Site{self.t(49)}else{"Steam"};
   let meta=format!("{}  ·  {}",source,item.date);
   text(dc,self.small,&meta,r.left+11,r.top+6,r.right-r.left-24,20,accent,DT_LEFT|DT_SINGLELINE|DT_END_ELLIPSIS|DT_NOPREFIX);
   text(dc,self.small,&item.title,r.left+11,r.top+28,r.right-r.left-30,39,WHITE,DT_LEFT|DT_WORDBREAK|DT_END_ELLIPSIS|DT_NOPREFIX);
   text(dc,self.small,"›",r.right-22,r.top+28,16,24,muted,DT_CENTER|DT_VCENTER|DT_SINGLELINE);
  }
  let status=if self.news_busy{self.t(50)}else if !self.news_fresh{self.t(51)}else{""};
  text(dc,self.small,status,852,441,376,25,muted,DT_LEFT|DT_SINGLELINE|DT_END_ELLIPSIS);
  let r=self.news_rect(7);let label=if self.news_filter==Filter::Steam{"Steam ↗".to_owned()}else{format!("{} ↗",self.t(54))};
  text(dc,self.small,&label,r.left+4,r.top,r.right-r.left-8,r.bottom-r.top,if self.news_hover==Some(7){accent}else{muted},DT_RIGHT|DT_VCENTER|DT_SINGLELINE|DT_END_ELLIPSIS|DT_NOPREFIX);
 }
 unsafe fn paint_news(&self,dc:HDC){
  if self.ps{rounded_logical(dc,RECT{left:830,top:102,right:1250,bottom:510},color(18,30,46),22);text_logical(dc,self.titlefont,self.t(47),852,117,322,39,WHITE,DT_LEFT|DT_SINGLELINE|DT_END_ELLIPSIS);text_logical(dc,self.font,"PSO2: New Genesis",852,192,370,32,WHITE,DT_LEFT|DT_SINGLELINE);text_logical(dc,self.small,"Global · Steam",852,239,370,30,color(112,223,230),DT_LEFT);text_logical(dc,self.small,self.t(60),852,280,370,90,WHITE,DT_LEFT|DT_WORDBREAK);text_logical(dc,self.small,&format!("{} ↗",self.t(54)),1000,466,230,35,MUTED,DT_RIGHT|DT_SINGLELINE);return}
  let x=px(805);let y=px(76);let width=px(1280)-x;let height=px(542)-y;
  let mut cache=self.news_cache.borrow_mut();
  if cache.as_ref().is_none_or(|s|s.width!=width||s.height!=height){
   if let Some(mut surf)=Surface::new(dc,width,height){
    rect_fill(surf.dc,RECT{left:0,top:0,right:width,bottom:height},color(18,30,46));self.paint_news_content(surf.dc,x,y);GdiFlush();
    let bounds=[(px(830)-x) as f32,(px(102)-y) as f32,(px(1250)-x) as f32,(px(510)-y) as f32];
    let radius=px(11) as f32;let blur=px(24) as f32;let offset=px(5) as f32;let data=surf.bytes();
    for row in 0..height{for col in 0..width{let(body,total)=crate::animation::panel_coverage(col as f32+0.5,row as f32+0.5,bounds,radius,blur,offset);let i=((row*width+col)*4) as usize;if body!=255{for c in 0..3{data[i+c]=((data[i+c] as u16*body as u16+127)/255) as u8;}}data[i+3]=total;}}
    *cache=Some(surf);
   }
  }
  if let Some(layer)=cache.as_ref(){let blend=BLENDFUNCTION{BlendOp:AC_SRC_OVER as u8,BlendFlags:0,SourceConstantAlpha:255,AlphaFormat:AC_SRC_ALPHA as u8};if GdiAlphaBlend(dc,x,y,width,height,layer.dc,0,0,width,height,blend)!=0{return}}
  rounded_logical(dc,RECT{left:830,top:102,right:1250,bottom:510},color(18,30,46),22);self.paint_news_content(dc,0,0);
 }
 unsafe fn paint_chrome(&self,dc:HDC){
  for i in 0..if self.settings_open{3}else{5}{
   let r=self.chrome_rect(i);
   let a=self.chrome_hover[i] as u32;
   let base=(40u32,56u32,74u32);
   let goal=if i==2{(173u32,59u32,70u32)}else{(62u32,87u32,112u32)};
   let blend=|l:u32,h:u32|((l*(255-a)+h*a+127)/255) as u8;
   let fill=if self.chrome_pressed==Some(i){color(49,92,115)}else{color(blend(base.0,goal.0),blend(base.1,goal.1),blend(base.2,goal.2))};
   rounded_logical(dc,r,fill,12);
   let label=self.chrome_label(i);
   text_logical(dc,if i>=3{self.titlefont}else{self.chrome_font},&label,r.left+5,r.top,r.right-r.left-10,r.bottom-r.top,WHITE,DT_CENTER|DT_VCENTER|DT_SINGLELINE|DT_NOPREFIX|DT_END_ELLIPSIS);
  }
 }
 unsafe fn paint_settings_content(&self,dc:HDC,ox:i32,oy:i32){
  let r=|x:i32,y:i32,w:i32,h:i32|RECT{left:px(x)-ox,top:px(y)-oy,right:px(x+w)-ox,bottom:px(y+h)-oy};
  let panel=color(18,30,46);let gold=color(255,215,104);
  let label=|font:HFONT,text:&str,x:i32,y:i32,w:i32,h:i32,fg:u32,flags:u32|{let a=r(x,y,w,h);text_at(dc,font,text,a.left,a.top,a.right-a.left,a.bottom-a.top,fg,flags);};
  let normal=DT_LEFT|DT_SINGLELINE|DT_END_ELLIPSIS|DT_NOPREFIX;
  label(self.titlefont,self.t(37),783,102,435,46,WHITE,normal);
  label(self.small,self.t(1),786,161,430,23,WHITE,normal);
  label(self.small,self.t(3),786,247,430,25,WHITE,normal);
  label(self.small,self.t(self.status),786,406,430,27,if self.status==26{gold}else{MUTED},normal);
  if self.busy&&self.searching{label(self.small,&self.status_extra,786,433,430,45,MUTED,DT_LEFT|DT_WORDBREAK|DT_NOPREFIX);}
  // Paint exactly the same controls into the buffer until their live windows can be shown.
  picker::paint_closed(self.ui_lang,dc,r(786,188,430,38),false);
  picker::paint_closed(self.list,dc,r(786,274,430,38),false);
  for (h,key,x,y,w,hgt) in [(self.search,5,786,316,215,41),(self.browse,6,1009,316,207,41),(self.stop,7,786,362,430,30),(self.remove,9,786,489,430,44)]{
   let enabled=IsWindowEnabled(h)!=0;let a=r(x,y,w,hgt);
   rect_fill(dc,a,panel);
   rounded(dc,a,if enabled{color(40,56,74)}else{color(28,38,53)},px(14));
   label(self.font,self.t(key),x+7,y,w-14,hgt,if enabled{WHITE}else{color(115,130,148)},DT_CENTER|DT_SINGLELINE|DT_VCENTER|DT_END_ELLIPSIS|DT_NOPREFIX);
  }
 }
 unsafe fn paint_settings(&self,dc:HDC){
  if self.settings_progress==0&&self.busy{return}
  let alpha=crate::animation::smooth_alpha(self.settings_progress);
  let x=px(728);let y=px(56);let width=px(1280)-x;let height=px(590)-y;
  let mut cache=self.panel_cache.borrow_mut();
  if cache.as_ref().is_none_or(|s|s.width!=width||s.height!=height){
   if let Some(mut surf)=Surface::new(dc,width,height){
    rect_fill(surf.dc,RECT{left:0,top:0,right:width,bottom:height},color(18,30,46));
    self.paint_settings_content(surf.dc,x,y);
    GdiFlush();
    let bounds=[(px(758)-x) as f32,(px(85)-y) as f32,(px(1250)-x) as f32,(px(558)-y) as f32];
    let radius=px(10) as f32;let blur=px(25) as f32;let offset=px(5) as f32;
    let data=surf.bytes();
    for row in 0..height{for col in 0..width{
     let (body,total)=crate::animation::panel_coverage(col as f32+0.5,row as f32+0.5,bounds,radius,blur,offset);
     let i=((row*width+col)*4) as usize;
     if body!=255{for c in 0..3{data[i+c]=((data[i+c] as u16*body as u16+127)/255) as u8;}}
     data[i+3]=total;
    }}
    *cache=Some(surf);
   }
  }
  if self.settings_progress==0{return}
  if let Some(layer)=cache.as_ref(){
   let blend=BLENDFUNCTION{BlendOp:AC_SRC_OVER as u8,BlendFlags:0,SourceConstantAlpha:alpha,AlphaFormat:AC_SRC_ALPHA as u8};
   if GdiAlphaBlend(dc,x,y,width,height,layer.dc,0,0,width,height,blend)!=0{return}
  }
  // Resource failure: preserve a readable settings panel instead of flashing white.
  rounded_logical(dc,RECT{left:758,top:85,right:1250,bottom:558},color(18,30,46),20);
  self.paint_settings_content(dc,0,0);
 }
 fn nav_y(&self)->i32{
  let dest=if self.ps{201}else{111};
  if let Some((time,_,from))=&self.game_fade{let a=crate::visual::easing_ms(time.elapsed().as_millis() as u64) as i32;return from+(dest-from)*a/255}
  dest
 }
 unsafe fn paint_rain(&self,dc:HDC){
  let x=px(80);let width=px(1280)-x;let height=px(720);
  let mut layer=self.rain_cache.borrow_mut();
  if layer.as_ref().is_none_or(|s|s.width!=width||s.height!=height){*layer=Surface::new(dc,width,height);}
  if let Some(s)=layer.as_mut(){
   // No motion or distortion is applied to the artwork; just these translucent droplets.
   GdiFlush();crate::visual::rain_frame(s.bytes(),width,height,(self.last_rain%240_000) as f32/1000.);
   let blend=BLENDFUNCTION{BlendOp:AC_SRC_OVER as u8,BlendFlags:0,SourceConstantAlpha:255,AlphaFormat:AC_SRC_ALPHA as u8};
   GdiAlphaBlend(dc,x,0,width,height,s.dc,0,0,width,height,blend);
  }
 }
 unsafe fn paint_dock(&self,dc:HDC){
  let x=px(84);let y=px(544);let width=px(1280)-x;let height=px(720)-y;
  let mut cache=self.dock_cache.borrow_mut();
  if cache.as_ref().is_none_or(|s|s.width!=width||s.height!=height){
   if let Some(mut surf)=Surface::new(dc,width,height){let scale=px(1000) as f32/1000.;GdiFlush();crate::visual::dock_frame(surf.bytes(),width,height,scale);*cache=Some(surf);}
  }
  if let Some(s)=cache.as_ref(){
   let blend=BLENDFUNCTION{BlendOp:AC_SRC_OVER as u8,BlendFlags:0,SourceConstantAlpha:255,AlphaFormat:AC_SRC_ALPHA as u8};
   if GdiAlphaBlend(dc,x,y,width,height,s.dc,0,0,width,height,blend)!=0{return}
  }
  rounded_logical(dc,RECT{left:112,top:570,right:1250,bottom:700},color(18,30,46),24);
 }
 unsafe fn paint_game_fade(&self,dc:HDC){
  if let Some((time,old,_))=&self.game_fade{
   let a=255-crate::visual::easing_ms(time.elapsed().as_millis() as u64);
   let x=px(80);let width=px(1280)-x;let height=px(720);
   if a>0&&old.width==px(1280)&&old.height==height{let blend=BLENDFUNCTION{BlendOp:AC_SRC_OVER as u8,BlendFlags:0,SourceConstantAlpha:a,AlphaFormat:0};GdiAlphaBlend(dc,x,0,width,height,old.dc,x,0,width,height,blend);}
  }
 }
 unsafe fn paint(&self,dc:HDC){
  let mut info:BITMAPINFO=zeroed();info.bmiHeader.biSize=size_of::<BITMAPINFOHEADER>() as u32;let (aw,ah)=if self.scaled_art.is_some(){(px(1280),px(720))}else{(art::WIDTH,art::HEIGHT)};info.bmiHeader.biWidth=aw;info.bmiHeader.biHeight=-ah;info.bmiHeader.biPlanes=1;info.bmiHeader.biBitCount=32;info.bmiHeader.biCompression=BI_RGB;
  let blended;
  let art:&[u8]=if self.transition.is_some(){blended=self.blended_wallpaper();&blended}else{&self.display_art()[self.slide]};
  SetStretchBltMode(dc,if self.scaled_art.is_some(){COLORONCOLOR as i32}else{HALFTONE as i32});SetBrushOrgEx(dc,0,0,null_mut());
  StretchDIBits(dc,0,0,px(1280),px(720),0,0,aw,ah,art.as_ptr() as *const _,&info,DIB_RGB_COLORS,SRCCOPY);
  self.paint_rain(dc);let accent=color(112,223,230);let gold=color(255,215,104);
  let normal=DT_LEFT|DT_SINGLELINE|DT_END_ELLIPSIS;let bounds=DT_LEFT|DT_WORDBREAK;
  // Sidebar: only the current game's cover and room for the next game.
  text_logical(dc,self.titlefont,"L",12,22,56,48,accent,DT_CENTER|DT_SINGLELINE);
  text_logical(dc,self.small,self.t(0),0,78,79,24,WHITE,DT_CENTER|DT_SINGLELINE|DT_END_ELLIPSIS);
  let nav_y=self.nav_y();rounded_logical(dc,RECT{left:3,top:nav_y,right:7,bottom:nav_y+54},accent,4);
  text_logical(dc,self.small,"BPSR",2,173,76,23,if self.ps{MUTED}else{WHITE},DT_CENTER|DT_SINGLELINE);text_logical(dc,self.small,"PSO2",2,263,76,23,if self.ps{WHITE}else{MUTED},DT_CENTER|DT_SINGLELINE);
  // Large title, no build numbers, patch counts or developer terminology.
  text_logical(dc,self.titlefont,if self.ps{"PHANTASY STAR ONLINE 2"}else{"BLUE PROTOCOL"},138,185,670,49,WHITE,normal);
  text_logical(dc,self.hero,if self.ps{"NEW GENESIS"}else{"STAR RESONANCE"},135,225,695,78,WHITE,normal);
  text_logical(dc,self.font,self.t(16),142,316,570,50,WHITE,bounds);
  text_logical(dc,self.small,"LOCKDOWN LOCALIZATION",142,27,680,24,WHITE,normal);
  if !self.settings_open{for i in 0..self.art.len(){let x=189+(i as i32)*28;rounded_logical(dc,RECT{left:x,top:520,right:x+if i==self.slide{22}else{9},bottom:528},if i==self.slide{gold}else{color(119,134,150)},9);}}
  // One simple footer; technical controls live in Settings.
  self.paint_dock(dc);
  text_logical(dc,self.small,self.t(2),142,588,285,24,WHITE,normal);
  let status=if self.busy{self.status}else if let Some(key)=self.launch.phase.status_key(){key}else if !self.package_available(){12}else if self.selected().is_none(){19}else{self.patch_status_cached};
  let sc=if matches!(status,21|13|40|42|44|55|56){accent}else if matches!(status,26|19|45|46){gold}else{WHITE};
  text_logical(dc,self.small,self.t(61),466,588,285,24,WHITE,normal);rounded_alpha(dc,scale_rect(RECT{left:466,top:612,right:721,bottom:658}),color(30,45,63),px(16),166);rounded_logical(dc,RECT{left:477,top:633,right:484,bottom:640},sc,7);text_logical(dc,self.font,self.t(status),494,615,218,39,sc,DT_LEFT|DT_VCENTER|DT_SINGLELINE|DT_END_ELLIPSIS);
  self.paint_news(dc);
  self.paint_settings(dc);
  self.paint_chrome(dc);
 }
}
// Owner-drawn buttons already paint their entire background in a buffer.
unsafe extern "system" fn no_erase_button(h:HWND,m:u32,wp:WPARAM,lp:LPARAM,id:usize,_data:usize)->LRESULT{
 if m==WM_ERASEBKGND{return 1}
 if m==WM_NCDESTROY{RemoveWindowSubclass(h,Some(no_erase_button),id);}
 DefSubclassProc(h,m,wp,lp)
}
unsafe fn ctrl(parent:HWND,cls:&str,caption:&str,style:u32,ex:u32,x:i32,y:i32,width:i32,height:i32,id:usize,font:HFONT)->HWND{
 let visibility=if matches!(id,UI_LANG|LIST|SEARCH|BROWSE|STOP|REMOVE){0}else{WS_VISIBLE};
 let h=CreateWindowExW(ex,w(cls).as_ptr(),w(caption).as_ptr(),WS_CHILD|visibility|style,px(x),px(y),px(x+width)-px(x),px(y+height)-px(y),parent,id as HMENU,GetModuleHandleW(null()),null());if cls=="BUTTON"&&!h.is_null(){SetWindowSubclass(h,Some(no_erase_button),1,0);} SendMessageW(h,WM_SETFONT,font as usize,1);h
}
unsafe fn copy_backdrop(h:HWND,dc:HDC,r:RECT)->bool{
 STATE.with(|slot|{let Ok(slot)=slot.try_borrow()else{return false};let Some(s)=slot.as_ref()else{return false};
  let Ok(frame)=s.frame_cache.try_borrow()else{return false};let Some(f)=frame.as_ref()else{return false};
  let mut p=POINT{x:0,y:0};MapWindowPoints(h,s.window,&mut p,1);
  let width=r.right-r.left;let height=r.bottom-r.top;
  if p.x<0||p.y<0||p.x+width>f.width||p.y+height>f.height{return false}
  BitBlt(dc,r.left,r.top,width,height,f.dc,p.x,p.y,SRCCOPY)!=0
 })
}
unsafe fn color_button(dis:&windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT,state:&State){
 let id=dis.CtlID as usize;let disabled=dis.itemState & ODS_DISABLED as u32!=0;
 let pressed=dis.itemState & ODS_SELECTED as u32!=0;let hot=dis.hwndItem==state.hover;
 let primary=id==PLAY;let secondary=id==INSTALL;
 let active_launch=primary&&state.launch.phase.locked();
 let c=if active_launch{if state.launch.phase==Phase::Running{color(32,82,87)}else{color(44,63,82)}}else if disabled{color(28,38,53)}else if pressed{color(49,92,115)}else if primary{if hot{color(255,235,150)}else{color(255,218,101)}}else if secondary{if hot{color(137,231,236)}else{color(95,208,218)}}else if hot{color(58,79,103)}else if dis.itemState & ODS_FOCUS as u32!=0{color(45,64,84)}else{color(40,56,74)};
 let fg=if active_launch{color(161,226,229)}else if disabled{color(115,130,148)}else if primary||secondary{color(12,21,30)}else{WHITE};
 let r=dis.rcItem;let width=r.right-r.left;let height=r.bottom-r.top;
 if width<=0||height<=0{return}
 let buf=CreateCompatibleDC(dis.hDC);let bmp=CreateCompatibleBitmap(dis.hDC,width,height);
 let mut b=[0u16;256];GetWindowTextW(dis.hwndItem,b.as_mut_ptr(),256);let caption=fromwide(&b).to_string_lossy().into_owned();
 let render=|dc:HDC,rect:RECT|{
  let glass=(primary||secondary)&&copy_backdrop(dis.hwndItem,dc,rect);
  if !glass{rect_fill(dc,rect,color(18,30,46));rounded(dc,rect,c,px(if primary||secondary{30}else{14}));}else{
   let edge=if active_launch||!disabled{color(100,155,177)}else{color(66,86,109)};
   rounded_alpha(dc,rect,edge,px(30),80);
   let inset=RECT{left:rect.left+1,top:rect.top+1,right:rect.right-1,bottom:rect.bottom-1};
   rounded_alpha(dc,inset,c,px(29),if active_launch{198}else if disabled{180}else{235});
  }
  let pending=primary&&state.launch.phase.pending();
  let font=if primary||secondary{if text_width(state.window,state.action_font,&caption)<=width-px(18){state.action_font}else{state.font}}else{state.font};
  text_at(dc,font,&caption,rect.left+px(7),rect.top,width-px(14),if pending{height-px(7)}else{height},fg,DT_CENTER|DT_SINGLELINE|DT_VCENTER|DT_END_ELLIPSIS|DT_NOPREFIX);
  if pending{
   let track_w=px(64).min(width-px(16));let left=rect.left+(width-track_w)/2;let top=rect.bottom-px(10);let h=px(3).max(1);
   rounded(dc,RECT{left,top,right:left+track_w,bottom:top+h},color(65,84,101),h);
   let segment=px(20).min(track_w);let travel=(track_w-segment).max(0);
   let tick=(state.now_ms()%1400) as i32;let pos=if tick<700{tick}else{1400-tick};
   let x=left+travel*pos/700;rounded(dc,RECT{left:x,top,right:x+segment,bottom:top+h},color(112,223,230),h);
  }
 };
 if !buf.is_null()&&!bmp.is_null(){let old=SelectObject(buf,bmp as HGDIOBJ);render(buf,RECT{left:0,top:0,right:width,bottom:height});BitBlt(dis.hDC,r.left,r.top,width,height,buf,0,0,SRCCOPY);SelectObject(buf,old);}else{render(dis.hDC,r);}
 if !bmp.is_null(){DeleteObject(bmp as HGDIOBJ);}if !buf.is_null(){DeleteDC(buf);}
}
unsafe extern "system" fn wnd(hwnd:HWND,message:u32,wp:WPARAM,lp:LPARAM)->LRESULT{
 match message{
  WM_COMMAND=>{let id=wp&0xffff;let notification=(wp>>16)&0xffff;STATE.with(|slot|{if let Ok(mut slot)=slot.try_borrow_mut(){if let Some(s)=slot.as_mut(){match id{
   LIST if notification==CBN_SELCHANGE as usize=>s.sync(),UI_LANG if notification==CBN_SELCHANGE as usize=>{if let Some(i)=combo_selected(s.ui_lang){s.ui=i;save_settings(s.ui,if s.ps{s.bpsr_lang}else{s.patch_lang},s.slide);s.label_languages();s.sync();}},
   GAME_LANG if notification==CBN_SELCHANGE as usize=>{if !s.ps{if let Some(i)=combo_selected(s.game_lang).and_then(lang::patch_from_row){s.patch_lang=i;s.bpsr_lang=i;save_settings(s.ui,if s.ps{s.bpsr_lang}else{s.patch_lang},s.slide);s.sync();s.prefetch_selected();}}},
   SEARCH=>s.start_scan(1,None),BROWSE=>s.choose(),INSTALL=>s.act(false),REMOVE=>s.act(true),PLAY=>s.play(),STOP=>{s.cancel.store(true,Ordering::Relaxed);},SETTINGS=>s.toggle_settings(),PREV=>s.set_slide((s.slide+s.art.len()-1)%s.art.len()),NEXT=>s.set_slide((s.slide+1)%s.art.len()),MINIMIZE=>{ShowWindow(s.window,SW_MINIMIZE);},QUIT=>{PostMessageW(s.window,WM_CLOSE,0,0);},GAME_NAV=>{s.settings_open=false;s.sync();},_=>{}}}}});0},
  WM_LBUTTONDOWN=>{let x=logical((lp&0xffff) as i16 as i32);let y=logical(((lp>>16)&0xffff) as i16 as i32);
   STATE.with(|slot|{if let Ok(mut slot)=slot.try_borrow_mut(){if let Some(s)=slot.as_mut(){if let Some(i)=s.chrome_hit(x,y){s.chrome_pressed=Some(i);SetCapture(hwnd);s.redraw();}}}});0},
  WM_CAPTURECHANGED=>{STATE.with(|slot|{if let Ok(mut slot)=slot.try_borrow_mut(){if let Some(s)=slot.as_mut(){if s.chrome_pressed.take().is_some(){s.redraw();}}}});0},
  WM_KEYDOWN=>{if wp==0x79{STATE.with(|slot|{if let Ok(mut slot)=slot.try_borrow_mut(){if let Some(s)=slot.as_mut(){s.toggle_settings();}}});0}else{DefWindowProcW(hwnd,message,wp,lp)}},
  WM_LBUTTONUP=>{let x=logical((lp&0xffff) as i16 as i32);let y=logical(((lp>>16)&0xffff) as i16 as i32);
   let pressed=STATE.with(|slot|{if let Ok(mut slot)=slot.try_borrow_mut(){if let Some(s)=slot.as_mut(){if let Some(i)=s.chrome_pressed.take(){let click=s.chrome_hit(x,y)==Some(i);s.redraw();return Some((i,click));}}}None});
   if let Some((i,click))=pressed{if GetCapture()==hwnd{ReleaseCapture();}if click{STATE.with(|slot|{if let Ok(mut slot)=slot.try_borrow_mut(){if let Some(s)=slot.as_mut(){s.chrome_action(i);}}});}return 0}
   let news_clicked=STATE.with(|slot|{if let Ok(mut slot)=slot.try_borrow_mut(){if let Some(s)=slot.as_mut(){if let Some(i)=s.news_hit(x,y){s.news_action(i);return true}}}false});if news_clicked{return 0}
   if (185..=260).contains(&x)&&(505..=541).contains(&y){STATE.with(|s|{if let Ok(mut s)=s.try_borrow_mut(){if let Some(s)=s.as_mut(){if !s.settings_open{s.set_slide(((x-185)/28).max(0) as usize);}}}});}
   if (8..=74).contains(&x)&&(109..=291).contains(&y){STATE.with(|s|{if let Ok(mut s)=s.try_borrow_mut(){if let Some(s)=s.as_mut(){s.select_game(y>=201);}}});}0},
  WM_DPICHANGED=>{if lp!=0{let r=*(lp as *const RECT);let d=(wp&0xffff) as u32;STATE.with(|slot|{if let Ok(mut slot)=slot.try_borrow_mut(){if let Some(s)=slot.as_mut(){s.apply_dpi(d,r);}}});}0},
  WM_TIMER=>{STATE.with(|s|{if let Ok(mut s)=s.try_borrow_mut(){if let Some(s)=s.as_mut(){s.poll();s.poll_launch();s.poll_news();s.poll_repo();s.gallery_tick();}}});0},
  WM_PAINT=>{let mut p:PAINTSTRUCT=zeroed();let dc=BeginPaint(hwnd,&mut p);STATE.with(|s|{if let Ok(s)=s.try_borrow(){if let Some(s)=s.as_ref(){
   let mut cache=s.frame_cache.borrow_mut();let width=px(1280);let height=px(720);
   if cache.as_ref().is_none_or(|f|f.width!=width||f.height!=height){*cache=Surface::new(dc,width,height);}
   if let Some(frame)=cache.as_ref(){s.paint(frame.dc);s.paint_game_fade(frame.dc);BitBlt(dc,0,0,width,height,frame.dc,0,0,SRCCOPY);if s.game_fade.is_some()||s.transition.is_some()||s.last_rain%128<16{for h in [s.install,s.play,s.game_lang]{InvalidateRect(h,null(),0);}}}else{s.paint(dc);}
  }}});EndPaint(hwnd,&p);
   let ready=STATE.with(|s|s.try_borrow().ok().is_some_and(|s|s.as_ref().is_some_and(|s|s.settings_open&&s.settings_progress==255&&!s.settings_children_visible)));
   if ready{PostMessageW(hwnd,SHOW_SETTINGS_CONTROLS,0,0);}0},
  SHOW_SETTINGS_CONTROLS=>{
   let controls=STATE.with(|slot|{let mut slot=slot.try_borrow_mut().ok()?;let s=slot.as_mut()?;if s.settings_open&&s.settings_progress==255&&!s.settings_children_visible{s.settings_children_visible=true;Some(s.settings_controls())}else{None}});
   if let Some(controls)=controls{for h in controls{ShowWindow(h,SW_SHOWNA);InvalidateRect(h,null(),0);}}0},
  WM_ERASEBKGND=>1,
  WM_MEASUREITEM=>{if lp!=0{let m=&mut *(lp as *mut windows_sys::Win32::UI::Controls::MEASUREITEMSTRUCT);if m.CtlType==ODT_COMBOBOX{m.itemHeight=32;}}1},
  WM_NCHITTEST=>{let result=DefWindowProcW(hwnd,message,wp,lp);if result==HTCLIENT as isize{let mut p=POINT{x:(lp&0xffff) as i16 as i32,y:((lp>>16)&0xffff) as i16 as i32};ScreenToClient(hwnd,&mut p);let p=POINT{x:logical(p.x),y:logical(p.y)};if p.y>=0&&p.y<64&&p.x>=80&&p.x<970{let on_button=STATE.with(|slot|slot.try_borrow().ok().and_then(|slot|slot.as_ref().map(|s|s.chrome_hit(p.x,p.y).is_some())).unwrap_or(false));if !on_button{return HTCAPTION as isize;}}}result},

  WM_DRAWITEM=>{if lp!=0{let d=&*(lp as *const windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT);STATE.with(|s|{if let Ok(s)=s.try_borrow(){if let Some(s)=s.as_ref(){color_button(d,s);}}});}1},
  WM_CTLCOLORLISTBOX|WM_CTLCOLOREDIT|WM_CTLCOLORSTATIC=>{let result=STATE.with(|s|s.try_borrow().ok().and_then(|s|s.as_ref().map(|s|{SetTextColor(wp as HDC,WHITE);SetBkColor(wp as HDC,color(30,43,61));s.brush as LRESULT})));result.unwrap_or_else(||DefWindowProcW(hwnd,message,wp,lp))},
  WM_CLOSE=>{let busy=STATE.with(|s|s.try_borrow().ok().is_some_and(|s|s.as_ref().is_some_and(|s|s.busy&&!s.searching)));if busy{STATE.with(|s|{if let Ok(s)=s.try_borrow(){if let Some(s)=s.as_ref(){s.localized_msg(32,MB_ICONWARNING);}}});0}else{DestroyWindow(hwnd);0}},
  WM_DESTROY=>{STATE.with(|s|{if let Ok(mut s)=s.try_borrow_mut(){if let Some(s)=s.take(){s.cancel.store(true,Ordering::Relaxed);for f in [s.font,s.action_font,s.small,s.chrome_font,s.titlefont,s.hero]{DeleteObject(f as HGDIOBJ);}DeleteObject(s.brush as HGDIOBJ);}}});PostQuitMessage(0);0},
  _=>DefWindowProcW(hwnd,message,wp,lp)
 }
}
struct GdiPlusGuard(usize);
impl Drop for GdiPlusGuard{fn drop(&mut self){unsafe{GdiplusShutdown(self.0);}}}
pub fn run(){unsafe{
 if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)==0{SetProcessDPIAware();}
 let mut token:usize=0;let mut startup:GdiplusStartupInput=zeroed();startup.GdiplusVersion=1;
 let _gdip=if GdiplusStartup(&mut token,&startup,null_mut())==0{Some(GdiPlusGuard(token))}else{None};
 CoInitializeEx(null(),COINIT_APARTMENTTHREADED as u32);
 let inst=GetModuleHandleW(null());let cls=w("LockdownLocalizationWindow");
 let mut wc:WNDCLASSW=zeroed();wc.style=CS_DROPSHADOW;wc.lpfnWndProc=Some(wnd);wc.hInstance=inst;wc.lpszClassName=cls.as_ptr();wc.hCursor=LoadCursorW(null_mut(),IDC_ARROW);wc.hbrBackground=null_mut();wc.hIcon=LoadIconW(inst,101usize as *const u16);if wc.hIcon.is_null(){wc.hIcon=LoadIconW(null_mut(),IDI_APPLICATION);}RegisterClassW(&wc);
 let style=WS_POPUP|WS_SYSMENU|WS_MINIMIZEBOX|WS_CLIPCHILDREN;
 let mut work:RECT=zeroed();SystemParametersInfoW(SPI_GETWORKAREA,0,&mut work as *mut _ as *mut _,0);
 dpi::set(dpi::fit_dpi(GetDpiForSystem(),work.right-work.left,work.bottom-work.top));
 let x=work.left+((work.right-work.left-px(1280))/2).max(0);let y=work.top+((work.bottom-work.top-px(720))/2).max(0);
 let window=CreateWindowExW(WS_EX_APPWINDOW,cls.as_ptr(),w("Lockdown Localization").as_ptr(),style,x,y,px(1280),px(720),null_mut(),null_mut(),inst,null());
 if window.is_null(){return}
 let corner=2u32;DwmSetWindowAttribute(window,33,&corner as *const _ as *const _,size_of::<u32>() as u32);
 let art=match wallpapers(){Ok(a)=>a,Err(e)=>{msg(window,&e,MB_ICONERROR);DestroyWindow(window);return}};let mut scaled_art=scale_wallpapers(window,&art);let other_art=match art::wallpapers_for(true){Ok(a)=>a,Err(e)=>{msg(window,&e,MB_ICONERROR);DestroyWindow(window);return}};let mut other_scaled=scale_wallpapers(window,&other_art);if scaled_art.is_none()||other_scaled.is_none(){scaled_art=None;other_scaled=None;}
 let font=make_font(18,600);let action_font=make_font(22,600);let small=make_font(15,400);let chrome_font=make_font(15,600);let titlefont=make_font(33,600);let hero=make_font(55,700);
 let button=|id,x,y,ww,hh|ctrl(window,"BUTTON","",WS_TABSTOP|BS_OWNERDRAW as u32,0,x,y,ww,hh,id,font);
 picker::register();
 let combo=|id,x,y,ww|ctrl(window,"LockdownPicker","",WS_TABSTOP,0,x,y,ww,38,id,small);
 let ui_lang=combo(UI_LANG,786,188,430);let game_lang=combo(GAME_LANG,142,620,300);let list=combo(LIST,786,274,430);SendMessageW(list,CB_SETDROPPEDWIDTH,850,0);SendMessageW(game_lang,CB_SETDROPPEDWIDTH,300,0);for h in [ui_lang,game_lang,list]{SendMessageW(h,CB_SETITEMHEIGHT,usize::MAX,31);SendMessageW(h,CB_SETITEMHEIGHT,0,32);}
 for l in LANGS{combo_add(ui_lang,l.name)}
 let search=button(SEARCH,786,316,215,41);let browse=button(BROWSE,1009,316,207,41);let stop=button(STOP,786,362,430,30);
 let remove=button(REMOVE,786,489,430,44);
 let install=ctrl(window,"BUTTON","",WS_TABSTOP|BS_OWNERDRAW as u32,0,INSTALL_X,ACTION_Y,INSTALL_W,ACTION_H,INSTALL,action_font);let play=ctrl(window,"BUTTON","",WS_TABSTOP|BS_OWNERDRAW as u32,0,PLAY_X,ACTION_Y,PLAY_W,ACTION_H,PLAY,action_font);
 let brush=CreateSolidBrush(color(30,43,61));
 if let Some(root)=storage::root(){let _=storage::ensure(&root);}
 let (ui,patch_lang,slide)=read_settings();save_settings(ui,patch_lang,slide);let news_data=storage::load_news();let manifest=repo::load_manifest();SendMessageW(ui_lang,CB_SETCURSEL,ui,0);
 let(tx,rx)=mpsc::channel();STATE.with(|s|*s.borrow_mut()=Some(State{other_art,other_scaled,game_fade:None,dock_cache:RefCell::new(None),rain_cache:RefCell::new(None),last_rain:0,ps:false,ps_confirmed:false,pending_switch:None,bpsr_lang:patch_lang,ps_manifest:repo::load_pso2_manifest(),window,list,ui_lang,game_lang,search,browse,install,remove,play,stop,settings_open:false,settings_progress:0,settings_last_frame:std::time::Instant::now(),panel_cache:RefCell::new(None),frame_cache:RefCell::new(None),settings_children_visible:false,settings_width:140,chrome_hover:[0;5],chrome_pressed:None,hover:null_mut(),slide,old_slide:slide,transition:None,transition_from:None,art,scaled_art,font,action_font,small,chrome_font,titlefont,hero,brush,games:vec![],rx,tx,cancel:Arc::new(AtomicBool::new(false)),busy:false,searching:false,ui,patch_lang,status:18,status_extra:String::new(),patch_status_cached:19,launch:Tracker::new(),launch_clock:std::time::Instant::now(),next_launch_poll:0,news_data,news_cache:RefCell::new(None),news_filter:Filter::All,news_busy:false,news_fresh:false,news_hover:None,next_news_poll:0,manifest,repo_busy:false,repo_cache_busy:false,next_repo_poll:0}));
 SetTimer(window,TIMER,16,None);
 STATE.with(|s|{let mut s=s.borrow_mut();let state=s.as_mut().unwrap();state.label_languages();state.start_scan(0,None);});ShowWindow(window,SW_SHOW);UpdateWindow(window);
 let mut message:MSG=zeroed();while GetMessageW(&mut message,null_mut(),0,0)>0{if (message.message==WM_KEYDOWN||message.message==WM_SYSKEYDOWN)&&message.wParam==0x79{SendMessageW(window,WM_KEYDOWN,0x79,0);continue}if IsDialogMessageW(window,&mut message)==0{TranslateMessage(&message);DispatchMessageW(&message);}}CoUninitialize();
}}

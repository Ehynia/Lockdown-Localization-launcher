// Owner-drawn, accessible keyboard-operable picker. No system combo chrome.
use super::{w,color,rect_fill,rounded,text_at,fromwide,monitor_work};
use crate::dpi::px;
use std::{mem::zeroed,ptr::{null,null_mut}};
use windows_sys::Win32::{Foundation::*,Graphics::{Gdi::*,Dwm::DwmSetWindowAttribute},System::LibraryLoader::GetModuleHandleW,UI::{WindowsAndMessaging::*,Input::KeyboardAndMouse::*}};
fn row()->i32{px(31).max(1)}
fn pad()->i32{px(8).max(1)}
const VISIBLE:usize=9;
const PICKER:&str="LockdownPicker";
const POPUP:&str="LockdownPickerPopup";
struct Picker { items:Vec<String>, selected:Option<usize>, font:HFONT, popup:HWND, first:usize, hovered:Option<usize>, width:i32, rows:usize, drag:bool }
unsafe fn data(h:HWND)->*mut Picker{GetWindowLongPtrW(h,GWLP_USERDATA) as *mut Picker}
unsafe fn draw_buffer(h:HWND,draw:impl FnOnce(HDC,RECT)){
 let mut p:PAINTSTRUCT=zeroed();let dc=BeginPaint(h,&mut p);let mut r:RECT=zeroed();GetClientRect(h,&mut r);
 let buf=CreateCompatibleDC(dc);let bmp=CreateCompatibleBitmap(dc,r.right,r.bottom);
 if !buf.is_null() && !bmp.is_null(){let old=SelectObject(buf,bmp as HGDIOBJ);draw(buf,r);BitBlt(dc,0,0,r.right,r.bottom,buf,0,0,SRCCOPY);SelectObject(buf,old);}else{draw(dc,r);}
 if !bmp.is_null(){DeleteObject(bmp as HGDIOBJ);}if !buf.is_null(){DeleteDC(buf);}EndPaint(h,&p);
}
unsafe fn arrow(dc:HDC,x:i32,y:i32,up:bool){
 let pen=CreatePen(PS_SOLID,px(2).max(1),color(176,193,210));let old=SelectObject(dc,pen as HGDIOBJ);
 let d=if up{-px(3)}else{px(3)};MoveToEx(dc,x-px(5),y-d,null_mut());LineTo(dc,x,y+d);LineTo(dc,x+px(5),y-d);SelectObject(dc,old);DeleteObject(pen as HGDIOBJ);
}
unsafe fn close(h:HWND){
 let p=data(h);if p.is_null(){return}let pop=(*p).popup;(*p).popup=null_mut();(*p).drag=false;
 if !pop.is_null(){if GetCapture()==pop{ReleaseCapture();}DestroyWindow(pop);}InvalidateRect(h,null(),0);
}
unsafe fn notify(h:HWND,index:usize){
 let p=data(h);if p.is_null()||index>=(*p).items.len(){return}
 let changed=(*p).selected!=Some(index);(*p).selected=Some(index);close(h);
 if changed{let id=GetDlgCtrlID(h) as usize;SendMessageW(GetParent(h),WM_COMMAND,id|((CBN_SELCHANGE as usize)<<16),h as isize);}
}
unsafe fn open(h:HWND){
 let p=data(h);if p.is_null()||(*p).items.is_empty()||IsWindowEnabled(h)==0{return}
 if !(*p).popup.is_null(){close(h);return}
 let mut r:RECT=zeroed();GetWindowRect(h,&mut r);
 let work=monitor_work(h);
 let width=px((*p).width).max(r.right-r.left).min(work.right-work.left);
 let rows=(*p).items.len().min(VISIBLE).min(((work.bottom-work.top-2*pad())/row()).max(1) as usize);let height=rows as i32*row()+2*pad();
 let x=r.left.min(work.right-width).max(work.left);
 let y=if r.bottom+height+px(6)<=work.bottom{r.bottom+px(6)}else{(r.top-height-px(6)).max(work.top)};
 (*p).rows=rows;(*p).first=(*p).selected.unwrap_or(0).saturating_sub(rows/2).min((*p).items.len().saturating_sub(rows));
 (*p).hovered=(*p).selected;(*p).drag=false;
 let pop=CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE, w(POPUP).as_ptr(),w("").as_ptr(),WS_POPUP,x,y,width,height,GetAncestor(h,GA_ROOT),null_mut(),GetModuleHandleW(null()),h as *const _);
 if pop.is_null(){return}(*p).popup=pop;
 let corner=2u32;DwmSetWindowAttribute(pop,33,&corner as *const _ as *const _,4);
 ShowWindow(pop,SW_SHOWNOACTIVATE);SetCapture(pop);InvalidateRect(h,null(),0);
}
unsafe fn get_row(p:&Picker,r:RECT,x:i32,y:i32)->Option<usize>{
 if x<pad()||x>=r.right-pad()-px(12)||y<pad()||y>=r.bottom-pad(){return None}
 let idx=p.first+((y-pad())/row()) as usize;
 (idx<p.items.len()&&idx<p.first+p.rows).then_some(idx)
}
fn thumb(p:&Picker,height:i32)->(i32,i32){
 let track=height-2*pad();let h=(track*p.rows as i32/p.items.len().max(1) as i32).max(px(24)).min(track);
 let max=p.items.len().saturating_sub(p.rows).max(1);
 (pad()+((track-h)*p.first as i32/max as i32),h)
}
unsafe fn scroll_to(p:&mut Picker,r:RECT,y:i32){let (_,h)=thumb(p,r.bottom);let track=(r.bottom-2*pad()-h).max(1);let max=p.items.len().saturating_sub(p.rows);
 p.first=(((y-pad()-h/2).clamp(0,track)*max as i32)/track) as usize;p.hovered=None;
}
unsafe fn scroll(p:&mut Picker,delta:i32){p.first=(p.first as i32+delta).clamp(0,p.items.len().saturating_sub(p.rows) as i32) as usize;p.hovered=None;}
unsafe fn draw_popup(h:HWND,p:&Picker){
 draw_buffer(h,|dc,r|{
  rect_fill(dc,r,color(29,43,61));
  let track=p.items.len()>p.rows;
  let end=r.right-pad()-if track{px(14)}else{0};
  for offset in 0..p.rows{
   let idx=p.first+offset;if let Some(label)=p.items.get(idx){
    let y=pad()+offset as i32*row();let row_rect=RECT{left:pad(),top:y+px(2),right:end,bottom:y+row()-px(2)};
    let checked=p.selected==Some(idx);let hover=p.hovered==Some(idx);
    if checked||hover{rounded(dc,row_rect,if checked{color(39,77,92)}else{color(42,57,76)},px(10));}
    let (name,status)=label.split_once("  ·  ").unwrap_or((label.as_str(),""));
    let fg=if checked{color(143,235,237)}else{color(237,242,248)};
    let flags=DT_SINGLELINE|DT_VCENTER|DT_NOPREFIX|DT_END_ELLIPSIS;
    let status_width=if status.is_empty(){0}else{(end-pad())/3+px(12)};
    text_at(dc,p.font,name,pad()+px(12),y,end-pad()-px(32)-status_width,row(),fg,DT_LEFT|flags);
    if !status.is_empty(){text_at(dc,p.font,status,end-status_width-px(18),y,status_width,row(),if checked{color(143,235,237)}else{color(151,168,188)},DT_RIGHT|flags);}
    if checked{let pen=CreatePen(PS_SOLID,px(2).max(1),color(143,235,237));let old=SelectObject(dc,pen as HGDIOBJ);MoveToEx(dc,end-px(13),y+px(17),null_mut());LineTo(dc,end-px(9),y+px(21));LineTo(dc,end-px(3),y+px(13));SelectObject(dc,old);DeleteObject(pen as HGDIOBJ);}
   }
  }
  if track{let x=r.right-px(9);rounded(dc,RECT{left:x,top:pad(),right:x+px(4),bottom:r.bottom-pad()},color(40,54,70),px(4));let(y,h)=thumb(p,r.bottom);rounded(dc,RECT{left:x,top:y,right:x+px(4),bottom:y+h},color(98,126,150),px(4));}
 });
}
unsafe extern "system" fn popup_proc(h:HWND,m:u32,wp:WPARAM,lp:LPARAM)->LRESULT{
 if m==WM_NCCREATE{let cs=&*(lp as *const CREATESTRUCTW);SetWindowLongPtrW(h,GWLP_USERDATA,cs.lpCreateParams as isize);return 1}
 let owner=GetWindowLongPtrW(h,GWLP_USERDATA) as HWND;if owner.is_null(){return DefWindowProcW(h,m,wp,lp)}
 let ptr=data(owner);if ptr.is_null(){return DefWindowProcW(h,m,wp,lp)}
 let x=(lp&0xffff) as i16 as i32;let y=((lp>>16)&0xffff) as i16 as i32;let mut r:RECT=zeroed();GetClientRect(h,&mut r);
 match m{
  WM_PAINT=>{draw_popup(h,&*ptr);0},
  WM_ERASEBKGND=>1,
  WM_MOUSEMOVE=>{let p=&mut *ptr;if p.drag{scroll_to(p,r,y);}else{p.hovered=get_row(p,r,x,y);}InvalidateRect(h,null(),0);0},
  WM_MOUSEWHEEL=>{let delta=((wp>>16)&0xffff) as i16 as i32;scroll(&mut *ptr,-delta/120*3);InvalidateRect(h,null(),0);0},
  WM_LBUTTONDOWN=>{if x<0||y<0||x>=r.right||y>=r.bottom{close(owner);return 0}
   let p=&mut *ptr;if x>=r.right-px(22)&&p.items.len()>p.rows{p.drag=true;scroll_to(p,r,y);InvalidateRect(h,null(),0);}0},
  WM_LBUTTONUP=>{let p=&mut *ptr;if p.drag{p.drag=false;return 0}if let Some(i)=get_row(p,r,x,y){notify(owner,i);}0},
  WM_RBUTTONDOWN=>{close(owner);0},
  WM_CAPTURECHANGED=>{if (*ptr).popup==h{(*ptr).popup=null_mut();DestroyWindow(h);InvalidateRect(owner,null(),0);}0},
  WM_MOUSEACTIVATE=>MA_NOACTIVATE as isize,
  _=>DefWindowProcW(h,m,wp,lp)
 }
}
pub(super) unsafe fn paint_closed(h:HWND,dc:HDC,r:RECT,interactive:bool){
 let ptr=data(h);if ptr.is_null(){return}let p=&*ptr;
 let glass=interactive&&GetDlgCtrlID(h)==super::GAME_LANG as i32&&super::copy_backdrop(h,dc,r);
 if !glass{rect_fill(dc,r,color(18,30,46));}
 let enabled=IsWindowEnabled(h)!=0;let active=interactive&&!p.popup.is_null();let focus=interactive&&GetFocus()==h;
 if glass{super::rounded_alpha(dc,r,if active||focus{color(58,91,110)}else{color(35,51,70)},px(13),196);}else{rounded(dc,r,if active||focus{color(58,91,110)}else{color(35,51,70)},px(13));}
 if active||focus{rounded(dc,RECT{left:r.left+1,top:r.top+1,right:r.right-1,bottom:r.bottom-1},color(35,51,70),px(12));}
 let label=p.selected.and_then(|i|p.items.get(i)).map(|s|s.split_once("  ·  ").map_or(s.as_str(),|(name,_)|name)).unwrap_or("");
 text_at(dc,p.font,label,r.left+px(14),r.top,r.right-r.left-px(48),r.bottom-r.top,if enabled{color(237,242,248)}else{color(125,142,161)},DT_LEFT|DT_VCENTER|DT_SINGLELINE|DT_NOPREFIX|DT_END_ELLIPSIS);
 arrow(dc,r.right-px(19),r.top+(r.bottom-r.top)/2,active);
}
unsafe extern "system" fn proc(h:HWND,m:u32,wp:WPARAM,lp:LPARAM)->LRESULT{
 if m==WM_NCCREATE{let p=Box::new(Picker{items:vec![],selected:None,font:null_mut(),popup:null_mut(),first:0,hovered:None,width:450,rows:0,drag:false});SetWindowLongPtrW(h,GWLP_USERDATA,Box::into_raw(p) as isize);return 1;}
 let ptr=data(h);if ptr.is_null(){return DefWindowProcW(h,m,wp,lp)}
 match m{
  WM_NCDESTROY=>{close(h);SetWindowLongPtrW(h,GWLP_USERDATA,0);drop(Box::from_raw(ptr));DefWindowProcW(h,m,wp,lp)},
  WM_SETFONT=>{(*ptr).font=wp as HFONT;InvalidateRect(h,null(),0);0},
  WM_GETFONT=>(*ptr).font as isize,
  CB_ADDSTRING=>{let v=lp as *const u16;let mut n=0;while *v.add(n)!=0&&n<8192{n+=1;}let label=fromwide(std::slice::from_raw_parts(v,n)).to_string_lossy().into_owned();let p=&mut *ptr;p.items.push(label);(p.items.len()-1) as isize},
  CB_RESETCONTENT=>{close(h);(*ptr).items.clear();(*ptr).selected=None;0},
  CB_SETCURSEL=>{let p=&mut *ptr;p.selected=(wp<p.items.len()).then_some(wp);InvalidateRect(h,null(),0);p.selected.map_or(-1,|i|i as isize)},
  CB_GETCURSEL=>(*ptr).selected.map_or(-1,|i|i as isize),
  CB_SETDROPPEDWIDTH=>{(*ptr).width=wp as i32;wp as isize},
  CB_SETITEMHEIGHT=>0,
  CB_SHOWDROPDOWN=>{if wp==0{close(h)}else{open(h)};1},
  WM_PAINT=>{draw_buffer(h,|dc,r|paint_closed(h,dc,r,true));0},
  WM_ERASEBKGND=>1,
  WM_LBUTTONDOWN=>{SetFocus(h);open(h);0},
  WM_KILLFOCUS=>{close(h);InvalidateRect(h,null(),0);0},
  WM_SETFOCUS=>{InvalidateRect(h,null(),0);0},
  WM_ENABLE|WM_SHOWWINDOW=>{if wp==0{close(h);}InvalidateRect(h,null(),0);DefWindowProcW(h,m,wp,lp)},
  WM_GETDLGCODE=>DLGC_WANTARROWS as isize|if wp==VK_RETURN as usize||wp==VK_SPACE as usize||wp==VK_F4 as usize||(!(*ptr).popup.is_null()&&wp==VK_ESCAPE as usize){DLGC_WANTMESSAGE as isize}else{0},
  WM_KEYDOWN=>{
   let p=&mut *ptr;let active=!p.popup.is_null();let key=wp as u16;
   match key{
    VK_ESCAPE=>{close(h);},
    VK_SPACE|VK_RETURN|VK_F4=>{if active{if let Some(i)=p.hovered{notify(h,i);}else{close(h);}}else{open(h);}},
    VK_UP|VK_DOWN|VK_PRIOR|VK_NEXT|VK_HOME|VK_END=>{
     if p.items.is_empty(){return 0}
     let base=if active{p.hovered.or(p.selected)}else{p.selected}.unwrap_or(0) as i32;
     let i=match key{VK_UP=>base-1,VK_DOWN=>base+1,VK_PRIOR=>base-9,VK_NEXT=>base+9,VK_HOME=>0,_=>p.items.len() as i32-1}.clamp(0,p.items.len() as i32-1) as usize;
     if active{p.hovered=Some(i);if i<p.first{p.first=i;}if i>=p.first+p.rows{p.first=i+1-p.rows;}InvalidateRect(p.popup,null(),0);}else{notify(h,i);}
    },
    _=>return DefWindowProcW(h,m,wp,lp)
   }0
  },
  _=>DefWindowProcW(h,m,wp,lp)
 }
}
pub unsafe fn register(){
 let inst=GetModuleHandleW(null());
 for (name,f) in [(PICKER,proc as unsafe extern "system" fn(HWND,u32,WPARAM,LPARAM)->LRESULT),(POPUP,popup_proc)]{
  let c=w(name);let mut wc:WNDCLASSW=zeroed();wc.hInstance=inst;wc.lpszClassName=c.as_ptr();wc.lpfnWndProc=Some(f);wc.hCursor=LoadCursorW(null_mut(),IDC_ARROW);wc.style=if name==POPUP{CS_DROPSHADOW}else{0};RegisterClassW(&wc);
 }
}

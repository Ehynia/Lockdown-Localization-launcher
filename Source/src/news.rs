use serde::{Deserialize,Serialize};
use std::time::{SystemTime,UNIX_EPOCH};
pub const SITE:&str="https://playbpsr.com/";
pub const STEAM:&str="https://steamcommunity.com/app/3681810/announcements/";
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]pub enum Source{Site,Steam}
#[derive(Clone,Debug,Serialize,Deserialize)]pub struct Article{pub title:String,pub date:String,pub source:Source,pub url:String}
#[derive(Clone,Debug,Default,Serialize,Deserialize)]pub struct Feed{pub site:Vec<Article>,pub steam:Vec<Article>,pub checked:u64}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum Filter{All,Site,Steam}
pub fn now()->u64{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()}
fn title(s:&str)->String{
 let mut plain=String::new();let mut tag=false;for c in s.chars(){match c{'<'=>{tag=true;plain.push(' ');},'>'=>tag=false,_ if !tag&&!c.is_control()=>plain.push(c),_=>{}}}
 plain.replace("&amp;","&").replace("&quot;","\"").replace("&#39;","'").replace("&nbsp;"," ").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(180).collect()
}
fn date_ok(s:&str)->bool{s.len()==10&&s.bytes().enumerate().all(|(i,b)|if i==4||i==7{b==b'-'}else{b.is_ascii_digit()})}
fn unix_date(secs:u64)->String{
 let z=(secs/86400) as i64+719468;let era=z.div_euclid(146097);let doe=z-era*146097;let yoe=(doe-doe/1460+doe/36524-doe/146096)/365;
 let mut y=yoe+era*400;let doy=doe-(365*yoe+yoe/4-yoe/100);let mp=(5*doy+2)/153;let d=doy-(153*mp+2)/5+1;let m=mp+if mp<10{3}else{-9};if m<=2{y+=1;}format!("{y:04}-{m:02}-{d:02}")
}
pub fn parse_site(bytes:&[u8])->Result<Vec<Article>,String>{
 let v:serde_json::Value=serde_json::from_slice(bytes).map_err(|e|e.to_string())?;
 if v["code"].as_i64()!=Some(100000){return Err("Official website returned an error".into())}
 let items=v["data"]["data"].as_array().ok_or("Missing official site news")?;
 let mut out:Vec<_>=items.iter().filter_map(|x|{let title=title(x["title"].as_str()?);let date=x["display_time"].as_str()?;if title.is_empty()||!date_ok(date){return None}Some(Article{title,date:date.into(),source:Source::Site,url:SITE.into()})}).take(30).collect();
 out.sort_by(|a,b|b.date.cmp(&a.date));if out.is_empty(){return Err("Official website returned no valid stories".into())}Ok(out)
}
pub fn parse_steam(bytes:&[u8])->Result<Vec<Article>,String>{
 let v:serde_json::Value=serde_json::from_slice(bytes).map_err(|e|e.to_string())?;
 if v["appnews"]["appid"].as_u64()!=Some(3681810){return Err("Unexpected Steam app".into())}
 let items=v["appnews"]["newsitems"].as_array().ok_or("Missing Steam news")?;
 let mut out:Vec<_>=items.iter().filter_map(|x|{if x["feedname"].as_str()? != "steam_community_announcements"{return None}
 let gid=x["gid"].as_str()?;if gid.is_empty()||gid.len()>30||!gid.bytes().all(|b|b.is_ascii_digit()){return None}
 let title=title(x["title"].as_str()?);if title.is_empty(){return None}
 let date=unix_date(x["date"].as_u64()?.min(4_102_444_800));Some(Article{title,date,source:Source::Steam,url:format!("https://steamstore-a.akamaihd.net/news/externalpost/steam_community_announcements/{gid}")})}).take(30).collect();
 out.sort_by(|a,b|b.date.cmp(&a.date));if out.is_empty(){return Err("Steam returned no official announcements".into())}Ok(out)
}
impl Feed{
 pub fn seed()->Self{Self{site:parse_site(include_bytes!("../assets/official_news_seed.json")).unwrap_or_default(),steam:parse_steam(include_bytes!("../assets/steam_news_seed.json")).unwrap_or_default(),checked:0}}
 pub fn shown(&self,filter:Filter)->Vec<&Article>{
  let mut items:Vec<_>=match filter{Filter::All=>self.site.iter().chain(self.steam.iter()).collect(),Filter::Site=>self.site.iter().collect(),Filter::Steam=>self.steam.iter().collect()};
  items.sort_by(|a,b|b.date.cmp(&a.date));items.truncate(3);items
 }
 pub fn sanitize(&mut self){
  self.site.retain(|a|a.source==Source::Site&&a.url==SITE&&date_ok(&a.date)&&a.title.len()<=800);
  self.steam.retain(|a|a.source==Source::Steam&&date_ok(&a.date)&&a.title.len()<=800&&a.url.strip_prefix("https://steamstore-a.akamaihd.net/news/externalpost/steam_community_announcements/").is_some_and(|id|!id.is_empty()&&id.len()<=30&&id.bytes().all(|b|b.is_ascii_digit())));
  self.site.truncate(30);self.steam.truncate(30);
 }
}
#[cfg(windows)]pub(crate) mod net{
 use windows_sys::Win32::Networking::WinHttp::*;
 use std::ptr::{null,null_mut};
 struct Handle(*mut core::ffi::c_void);
 impl Drop for Handle{fn drop(&mut self){unsafe{if !self.0.is_null(){WinHttpCloseHandle(self.0);}}}}
 fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain([0]).collect()}
 fn err(s:&str)->String{format!("{s}: {}",std::io::Error::last_os_error())}
 pub fn request(host:&str,path:&str,body:Option<&[u8]>)->Result<Vec<u8>,String>{request_limit(host,path,body,1_000_000)}
 pub fn request_limit(host:&str,path:&str,body:Option<&[u8]>,limit:usize)->Result<Vec<u8>,String>{unsafe{
  let session=Handle(WinHttpOpen(wide("Lockdown Localization/1.19").as_ptr(),WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,null(),null(),0));if session.0.is_null(){return Err(err("HTTP session"))}
  WinHttpSetTimeouts(session.0,5000,5000,10000,15000);
  let conn=Handle(WinHttpConnect(session.0,wide(host).as_ptr(),443,0));if conn.0.is_null(){return Err(err("HTTP connection"))}
  let req=Handle(WinHttpOpenRequest(conn.0,wide(if body.is_some(){"POST"}else{"GET"}).as_ptr(),wide(path).as_ptr(),null(),null(),null(),WINHTTP_FLAG_SECURE));if req.0.is_null(){return Err(err("HTTP request"))}
  let policy=WINHTTP_OPTION_REDIRECT_POLICY_NEVER;WinHttpSetOption(req.0,WINHTTP_OPTION_REDIRECT_POLICY,&policy as *const _ as *const _,4);
  let header=wide(if body.is_some(){"Content-Type: application/json\r\nAccept: application/json\r\n"}else{"Accept: application/json\r\n"});
  let bytes=body.unwrap_or(&[]);
  if WinHttpSendRequest(req.0,header.as_ptr(),u32::MAX,if bytes.is_empty(){null_mut()}else{bytes.as_ptr() as *mut _},bytes.len() as u32,bytes.len() as u32,0)==0{return Err(err("HTTP send"))}
  if WinHttpReceiveResponse(req.0,null_mut())==0{return Err(err("HTTP response"))}
  let mut status=0u32;let mut len=4u32;
  if WinHttpQueryHeaders(req.0,WINHTTP_QUERY_STATUS_CODE|WINHTTP_QUERY_FLAG_NUMBER,null(),&mut status as *mut _ as *mut _,&mut len,null_mut())==0||status!=200{return Err(format!("HTTP status {status}"))}
  let mut out=Vec::new();let mut buffer=[0u8;8192];loop{let mut n=0;if WinHttpReadData(req.0,buffer.as_mut_ptr() as *mut _,buffer.len() as u32,&mut n)==0{return Err(err("HTTP read"))}if n==0{break}if out.len()+n as usize>limit{return Err("Response exceeds configured size".into())}out.extend_from_slice(&buffer[..n as usize]);}
  Ok(out)
 }}
}
#[cfg(windows)]pub fn refresh(mut old:Feed)->(Feed,bool){
 // Sources are independent; failure on one never discards the other source's cache.
 let a=std::thread::spawn(||net::request("eu-web-api.aplus-games.com","/api/client/web/news/latest",Some(br#"{"num":12,"gameid":"bpsr"}"#)).and_then(|b|parse_site(&b)));
 let b=std::thread::spawn(||net::request("api.steampowered.com","/ISteamNews/GetNewsForApp/v2/?appid=3681810&count=12&maxlength=100&feeds=steam_community_announcements",None).and_then(|b|parse_steam(&b)));
 let mut success=0;
 if let Ok(Ok(items))=a.join(){old.site=items;success+=1;}
 if let Ok(Ok(items))=b.join(){old.steam=items;success+=1;}
 if success>0{old.checked=now()}
 (old,success==2)
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn official_feeds_and_filters(){let f=Feed::seed();assert!(!f.site.is_empty());assert!(!f.steam.is_empty());assert!(f.shown(Filter::Site).iter().all(|a|a.source==Source::Site));assert!(f.shown(Filter::Steam).iter().all(|a|a.source==Source::Steam));assert_eq!(f.shown(Filter::All).len(),3);assert_eq!(unix_date(1797998568),"2026-12-23");}
 #[test]fn cache_rejects_untrusted_url(){let mut f=Feed::seed();f.steam[0].url="file:///C:/bad.exe".into();let n=f.steam.len();f.sanitize();assert_eq!(f.steam.len(),n-1);}
}

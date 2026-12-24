use crate::news;
use crate::core;
use std::{fs,io,path::{Path,PathBuf}};
pub fn root()->Option<PathBuf>{std::env::var_os("LOCALAPPDATA").map(|p|PathBuf::from(p).join("Lockdown Localization"))}
pub fn settings_path()->Option<PathBuf>{root().map(|p|p.join("settings/language.txt"))}
pub fn ensure(root:&Path)->io::Result<()>{
 for dir in ["settings","cache","translations/BPSR/ru","logs","checks","conflicts"]{fs::create_dir_all(root.join(dir))?;}Ok(())
}
pub fn atomic_write(path:&Path,data:&[u8])->io::Result<()>{
 if let Some(parent)=path.parent(){fs::create_dir_all(parent)?;}
 let suffix=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
 let tmp=path.with_extension(format!("tmp-{}-{suffix}",std::process::id()));
 fs::write(&tmp,data)?;let result=fs::rename(&tmp,path);if result.is_err(){let _=fs::remove_file(&tmp);}result
}
#[cfg(test)]
static BUNDLE_LOCK:std::sync::Mutex<()>=std::sync::Mutex::new(());
#[cfg(test)]
pub fn prepare_bundle(root:&Path)->io::Result<Vec<Vec<u8>>>{
 let _guard=BUNDLE_LOCK.lock().map_err(|_|io::Error::other("Translation cache lock failed"))?;ensure(root)?;let dir=root.join("translations/BPSR/ru");let mut out=vec![];let mut files=vec![];
 for (n,expected) in core::PATCH{
  let path=dir.join(n);
  if let Ok(b)=fs::read(&path){if b==expected{out.push(b);files.push(serde_json::json!({"file":n,"size":expected.len(),"verified":true}));continue}}
  if path.exists(){let suffix=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();fs::rename(&path,root.join("conflicts").join(format!("{n}.{suffix}")))?;}
  atomic_write(&path,expected)?;
  let stored=fs::read(&path)?;if stored!=expected{return Err(io::Error::other("Saved translation failed verification"))}
  out.push(stored);files.push(serde_json::json!({"file":n,"size":expected.len(),"verified":true}));
 }
 atomic_write(&root.join("checks/translation.json"),&serde_json::to_vec_pretty(&serde_json::json!({"checked":news::now(),"bundle":"1.0.46902","files":files})).unwrap())?;
 Ok(out)
}
pub fn load_news()->news::Feed{
 let mut data=root().and_then(|r|fs::read(r.join("cache/news.json")).ok()).filter(|b|b.len()<1_000_000).and_then(|b|serde_json::from_slice::<news::Feed>(&b).ok()).unwrap_or_else(news::Feed::seed);
 data.sanitize();if data.site.is_empty()&&data.steam.is_empty(){news::Feed::seed()}else{data}
}
pub fn save_news(feed:&news::Feed){if let Some(r)=root(){if let Ok(bytes)=serde_json::to_vec_pretty(feed){let _=atomic_write(&r.join("cache/news.json"),&bytes);}}}
pub fn read_settings()->String{
 let new=settings_path().and_then(|p|fs::read_to_string(p).ok());if let Some(s)=new{return s}
 std::env::var_os("LOCALAPPDATA").and_then(|p|fs::read_to_string(PathBuf::from(p).join("BPSR_Community_Launcher/language.txt")).ok()).unwrap_or_default()
}
pub fn log_error(s:&str){if let Some(r)=root(){let _=atomic_write(&r.join("logs/last_error.txt"),s.as_bytes());}}
pub fn remember_client(game:&core::Game,status:&str){if let Some(r)=root(){let j=serde_json::json!({"path":game.data.to_string_lossy(),"kind":game.kind,"checked":news::now(),"status":status});if let Ok(bytes)=serde_json::to_vec_pretty(&j){let _=atomic_write(&r.join(if game.is_pso2(){"checks/pso2_client.json"}else{"checks/client.json"}),&bytes);}}}
pub fn previous_client_for(ps:bool)->Option<PathBuf>{let data=fs::read(root()?.join(if ps{"checks/pso2_client.json"}else{"checks/client.json"})).ok()?;let j:serde_json::Value=serde_json::from_slice(&data).ok()?;let p=PathBuf::from(j["path"].as_str()?);p.is_absolute().then_some(p)}
pub fn previous_client()->Option<PathBuf>{previous_client_for(false)}
#[cfg(test)]mod tests{use super::*;
 #[test]fn bundle_verifies_and_preserves_modified_cache(){let r=std::env::temp_dir().join(format!("lockdown-cache-test-{}",std::process::id()));let _=fs::remove_dir_all(&r);let b=prepare_bundle(&r).unwrap();assert_eq!(b[0],core::PATCH[0].1);let p=r.join("translations/BPSR/ru").join(core::PATCH[1].0);fs::write(&p,b"changed").unwrap();prepare_bundle(&r).unwrap();assert_eq!(fs::read(p).unwrap(),core::PATCH[1].1);assert_eq!(fs::read_dir(r.join("conflicts")).unwrap().count(),1);fs::remove_dir_all(r).unwrap();}
}

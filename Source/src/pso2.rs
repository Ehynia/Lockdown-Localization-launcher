use crate::{core::Game,repo::{self,Package},storage};
use std::{path::{Path,PathBuf},fs};
pub fn state_dir(root:&Path,game:&Game)->PathBuf{root.join("clients/PSO2NGS").join(repo::hash(game.data.to_string_lossy().to_ascii_lowercase().as_bytes()))}
pub fn backup_exists(game:&Game)->bool{storage::root().is_some_and(|r|state_dir(&r,game).join("backup").is_dir())}
pub fn fingerprint(p:&Package)->String{repo::hash(p.hashes().join("").as_bytes())}
fn valid_rel(s:&str)->bool{
 let v:Vec<_>=s.split('\\').collect();v.len()==3&&matches!(v[0],"win32reboot_na"|"win32_na")&&v[1].len()==2&&v[2].len()==30&&v[1].bytes().chain(v[2].bytes()).all(|b|b.is_ascii_hexdigit())
}
pub fn status(game:&Game,p:&Package)->usize{
 let Some(root)=storage::root()else{return 24};let state=state_dir(&root,game);let Ok(s)=fs::read_to_string(state.join("status.txt"))else{return if state.join("restored.txt").is_file(){22}else if state.join("backup").is_dir(){24}else{22}};
 let parts:Vec<_>=s.lines().collect();if parts.len()!=4||!valid_rel(parts[1]){return 24}
 let archive=game.data.join("data").join(parts[1]);let Ok(b)=fs::read(archive)else{return 24};if repo::hash(&b)!=parts[2]{return 24}
 let Ok(exe)=fs::read(game.data.join("pso2.exe"))else{return 24};if repo::hash(&exe)!=parts[3]{return 24}
 if parts[0]==fingerprint(p){21}else{56}
}
#[cfg(windows)]
pub fn apply(game:&Game,p:&Package,root:&Path,font:Option<PathBuf>,remove:bool)->Result<String,String>{
 use std::{process::Command,os::windows::process::CommandExt};
 if !game.is_pso2()||crate::core::validate_data(&game.data).is_none(){return Err("PSO2 Global client not found.".into())}
 let dir=p.cache_dir(root);
 if !remove{repo::obtain(root,p,|_,_|{})?;}
 let backend=root.join("engine/PSO2NGS/v1");fs::create_dir_all(&backend).map_err(|e|e.to_string())?;
 let engine=backend.join("Pso2Patch.exe");
 // The build embeds a compiled backend from the included source. No remote executable is downloaded.
 let bytes=include_bytes!(concat!(env!("OUT_DIR"),"/Pso2Patch.exe"));
 if fs::read(&engine).is_ok_and(|b|b==bytes){ }else{storage::atomic_write(&engine,bytes).map_err(|e|e.to_string())?;}
 if fs::read(&engine).map_err(|e|e.to_string())?!=bytes{return Err("Embedded PSO2 engine verification failed".into())}
 let state=state_dir(root,game);fs::create_dir_all(&state).map_err(|e|e.to_string())?;
 let fallback=std::env::current_exe().ok().and_then(|p|p.parent().map(|d|d.join("oo2core_8_win64_.dll"))).filter(|p|fs::read(p).is_ok_and(|b|repo::hash(&b)=="d5440627bbde1ef2d9730976dd90c5189d874fb7bb808669734e598cdfdba8d9")).unwrap_or_default();
 let output=Command::new(engine).current_dir(&backend).arg(if remove{"restore"}else{"install"}).arg(crate::core::display_path(&game.data)).arg(&dir).arg(&state).arg(font.unwrap_or_default()).arg(fingerprint(p)).arg(fallback).creation_flags(0x08000000).output().map_err(|e|e.to_string())?;
 let report=String::from_utf8_lossy(&output.stdout).into_owned();let _=storage::atomic_write(&state.join("last-operation.txt"),report.as_bytes());
 if !output.status.success(){return Err(format!("PSO2: incomplete operation. {report}"))}
 Ok(report)
}
#[cfg(test)]mod tests{use super::*;#[test]fn valid_manifest(){let p=repo::pso2_seed();assert_eq!(p.game,"pso2ngs");let p=p.package("ru").unwrap();assert!(p.is_pso2());assert_eq!(p.files.len(),2);assert!(valid_rel("win32reboot_na\\63\\2f73ed72ddda71911ab9020945a949"));assert!(!valid_rel("..\\foo\\bar"));} 
 #[test]fn detection_and_isolation(){
  let root=std::env::temp_dir().join(format!("ps-test-{}",std::process::id()));
  let _=fs::remove_dir_all(&root);let game=root.join("pso2_bin");
  fs::create_dir_all(game.join("data/win32reboot_na")).unwrap();assert!(crate::core::validate_data(&game).is_none());
  fs::write(game.join("pso2.exe"),b"test").unwrap();let game=crate::core::validate_data(&game).unwrap();assert!(game.is_pso2());
  let ps=repo::pso2_seed();let p=ps.package("ru").unwrap();let bp=repo::seed_manifest();let b=bp.package("ru").unwrap();
  assert_ne!(p.cache_dir(&root),b.cache_dir(&root));assert!(p.cache_dir(&root).starts_with(root.join("translations/PSO2NGS")));
  let mut m=ps.clone();m.packages[0].folder=Some("../bad".into());assert!(repo::Manifest::parse(&serde_json::to_vec(&m).unwrap()).is_err());
  fs::remove_dir_all(root).unwrap();
 }
}

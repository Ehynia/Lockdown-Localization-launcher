use crate::{core,storage};
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::{fs,path::{Path,PathBuf}};
pub const REPOSITORY:&str="https://github.com/Ehynia/Lockdown-Localization-launcher";
pub const HOST:&str="raw.githubusercontent.com";
const BASE:&str="/Ehynia/Lockdown-Localization-launcher/main";
const MAX_FILE:u64=64*1024*1024;
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
pub struct PartSpec{pub size:u64,pub sha256:String}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
pub struct FileSpec{pub name:String,pub size:u64,pub sha256:String,
 #[serde(default,skip_serializing_if="Option::is_none")]pub compression:Option<String>,
 #[serde(default,skip_serializing_if="Option::is_none")]pub packed_size:Option<u64>,
 #[serde(default,skip_serializing_if="Option::is_none")]pub packed_sha256:Option<String>,
 #[serde(default,skip_serializing_if="Vec::is_empty")]pub parts:Vec<PartSpec>}
impl FileSpec{
 fn compressed(&self)->bool{self.compression.as_deref()==Some("gzip")}
 fn valid_transport(&self)->bool{
  let valid=match self.compression.as_deref(){None=>self.packed_size.is_none()&&self.packed_sha256.is_none()&&self.parts.is_empty(),Some("gzip")=>self.packed_size.is_some_and(|n|n>0&&n<=MAX_FILE)&&self.packed_sha256.as_deref().is_some_and(valid_hash),_=>false};
  valid&&(self.parts.is_empty()||(self.parts.len()<=256&&self.parts.iter().all(|p|p.size>0&&p.size<=1024*1024&&valid_hash(&p.sha256))&&Some(self.parts.iter().map(|p|p.size).sum::<u64>())==self.packed_size))
 }
 fn download_name(&self)->String{if self.compressed(){format!("{}.gz",self.name)}else{self.name.clone()}}
 fn download_size(&self)->usize{self.packed_size.unwrap_or(self.size) as usize}
 fn decode(&self,b:Vec<u8>)->Result<Vec<u8>,String>{
  use std::io::Read;
  let raw=if self.compressed(){
   if Some(b.len() as u64)!=self.packed_size||Some(hash(&b).as_str())!=self.packed_sha256.as_deref(){return Err(format!("Compressed SHA-256 verification failed: {}",self.name))}
   let mut decoder=flate2::read::GzDecoder::new(b.as_slice()).take(self.size+1);
   let mut data=Vec::new();decoder.read_to_end(&mut data).map_err(|e|e.to_string())?;data
  }else{b};
  if raw.len() as u64!=self.size||hash(&raw)!=self.sha256{return Err(format!("SHA-256 verification failed: {}",self.name))}Ok(raw)
 }
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
pub struct Package{pub language:String,pub version:String,#[serde(default,skip_serializing_if="Option::is_none")]pub folder:Option<String>,pub files:Vec<FileSpec>}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Manifest{pub schema:u32,pub game:String,pub packages:Vec<Package>}
pub fn hash(data:&[u8])->String{format!("{:x}",Sha256::digest(data))}
pub fn bundled_hashes()->Vec<String>{
 #[cfg(test)]{core::PATCH.iter().map(|(_,b)|hash(b)).collect()}
 #[cfg(not(test))]{seed_manifest().package("ru").expect("valid legacy manifest").hashes()}
}
pub fn seed_manifest()->Manifest{Manifest::parse(include_bytes!("../assets/translation_manifest.json")).expect("verified embedded metadata")}

fn language_folder(code:&str)->Option<&'static str>{match code{"ru"=>Some("Russian"),"uk"=>Some("Ukrainian"),"pl"=>Some("Polish"),"cs"=>Some("Czech"),"it"=>Some("Italian"),"tr"=>Some("Turkish"),"nl"=>Some("Dutch"),"vi"=>Some("Vietnamese"),"ar"=>Some("Arabic"),_=>None}}
fn valid_version(v:&str)->bool{!v.is_empty()&&v.len()<=64&&v.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'.'|b'_'|b'-'))&&v!="."&&v!=".." }
fn valid_hash(h:&str)->bool{h.len()==64&&h.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f'))}
impl Manifest{
 pub fn parse(b:&[u8])->Result<Self,String>{
  if b.len()>256_000{return Err("Manifest too large".into())}
  let mut m:Self=serde_json::from_slice(b).map_err(|e|e.to_string())?;
  if m.schema!=1||!matches!(m.game.as_str(),"bpsr"|"pso2ngs")||m.packages.len()>32{return Err("Unsupported manifest".into())}
  let ps=m.game=="pso2ngs";
  let names:&[&str]=if ps{&["translations.json","archives_all.txt"]}else{&core::PATCH_NAMES};
  let mut languages=std::collections::BTreeSet::new();
  for p in &mut m.packages{
   if (ps&&p.language!="ru")||!crate::lang::patch_indices().any(|i|crate::lang::LANGS[i].code==p.language)||!languages.insert(p.language.clone())||!valid_version(&p.version)||p.folder.as_deref().is_some_and(|f|if ps{f!="PSO2NGS/Russian"}else{language_folder(&p.language)!=Some(f)})||p.files.len()!=names.len(){return Err("Invalid translation package".into())}
   let mut ordered=Vec::new();
   for &name in names{
    let f=p.files.iter().find(|f|f.name==name).ok_or("Unexpected translation filename")?;
    if f.size==0||f.size>MAX_FILE||!valid_hash(&f.sha256)||!f.valid_transport(){return Err("Invalid file size or SHA-256".into())}
    ordered.push(f.clone());
   }
   if ordered.iter().map(|f|f.size).sum::<u64>()>128*1024*1024{return Err("Translation package too large".into())}
   p.files=ordered;if ps{p.folder=Some("PSO2NGS/Russian".into());}else if p.folder.is_none(){p.folder=language_folder(&p.language).map(str::to_owned);}
  }Ok(m)
 }
 pub fn package(&self,language:&str)->Option<&Package>{self.packages.iter().find(|p|p.language==language)}
}
impl Package{
 pub fn is_pso2(&self)->bool{self.folder.as_deref()==Some("PSO2NGS/Russian")}
 pub fn hashes(&self)->Vec<String>{self.files.iter().map(|f|f.sha256.clone()).collect()}
 pub fn cache_dir(&self,root:&Path)->PathBuf{
  let key=hash(self.files.iter().map(|x|x.sha256.as_str()).collect::<String>().as_bytes());
  root.join(if self.is_pso2(){"translations/PSO2NGS"}else{"translations/BPSR"}).join(&self.language).join(format!("{}-{}",&self.version,&key[..16]))
 }
 pub fn verify(&self,files:&[Vec<u8>])->bool{files.len()==self.files.len()&&files.iter().zip(&self.files).all(|(b,f)|b.len() as u64==f.size&&hash(b)==f.sha256)}
 fn raw_path(&self,name:&str)->String{if let Some(folder)=&self.folder{format!("{BASE}/{folder}/{name}")}else{format!("{BASE}/translations/BPSR/{}/{}/{}",self.language,self.version,name)}}
}
pub fn load_manifest()->Option<Manifest>{let cached=(||{let r=storage::root()?;let p=r.join("cache/manifest.json");if fs::metadata(&p).ok()?.len()>256_000{return None}Manifest::parse(&fs::read(p).ok()?).ok().filter(|m|m.game=="bpsr")})();cached.or_else(||Some(seed_manifest()))}
#[cfg(windows)]pub fn refresh_manifest()->Result<Manifest,String>{
 let bytes=crate::news::net::request_limit(HOST,&format!("{BASE}/manifest.json"),None,256_000)?;
 let m=Manifest::parse(&bytes)?;
 if m.game!="bpsr"{return Err("Wrong game manifest".into())} if let Some(r)=storage::root(){storage::atomic_write(&r.join("cache/manifest.json"),&bytes).map_err(|e|e.to_string())?;}Ok(m)
}
pub fn pso2_seed()->Manifest{Manifest::parse(include_bytes!("../assets/pso2_manifest.json")).expect("verified PSO2 metadata")}
pub fn load_pso2_manifest()->Manifest{storage::root().and_then(|r|fs::read(r.join("cache/pso2_manifest.json")).ok()).and_then(|b|Manifest::parse(&b).ok()).filter(|m|m.game=="pso2ngs").unwrap_or_else(pso2_seed)}
#[cfg(windows)]pub fn refresh_pso2_manifest()->Result<Manifest,String>{
 let bytes=crate::news::net::request_limit(HOST,&format!("{BASE}/PSO2NGS/manifest.json"),None,256_000)?;
 let m=Manifest::parse(&bytes)?;if m.game!="pso2ngs"{return Err("Wrong game manifest".into())}
 if let Some(r)=storage::root(){storage::atomic_write(&r.join("cache/pso2_manifest.json"),&bytes).map_err(|e|e.to_string())?;}Ok(m)
}
pub fn read_cached(root:&Path,p:&Package)->Option<Vec<Vec<u8>>>{
 let dir=p.cache_dir(root);let mut files=vec![];for f in &p.files{let path=dir.join(&f.name);if fs::metadata(&path).ok()?.len()!=f.size{return None}files.push(fs::read(path).ok()?);}
 p.verify(&files).then_some(files)
}
fn matching_file(path:&Path,f:&FileSpec)->Option<Vec<u8>>{
 if fs::metadata(path).ok()?.len()!=f.size{return None}
 fs::read(path).ok().filter(|b|hash(b)==f.sha256)
}
fn reuse_file(root:&Path,p:&Package,f:&FileSpec)->Option<Vec<u8>>{
 // Reuse a verified file from the legacy cache or any previous package.
 let parent=root.join(if p.is_pso2(){"translations/PSO2NGS"}else{"translations/BPSR"}).join(&p.language);
 if let Some(b)=matching_file(&parent.join(&f.name),f){return Some(b)}
 if let Ok(entries)=fs::read_dir(parent){for e in entries.flatten().take(64){if e.file_type().is_ok_and(|t|t.is_dir()&&!t.is_symlink()){if let Some(b)=matching_file(&e.path().join(&f.name),f){return Some(b)}}}}
 None
}
#[cfg(windows)]fn download_transport(p:&Package,f:&FileSpec,dir:&Path)->Result<Vec<u8>,String>{
 if f.parts.is_empty(){return crate::news::net::request_limit(HOST,&p.raw_path(&f.download_name()),None,f.download_size())}
 let parts_dir=dir.join("parts");fs::create_dir_all(&parts_dir).map_err(|e|e.to_string())?;
 let mut joined=Vec::with_capacity(f.download_size());
 for (i,spec) in f.parts.iter().enumerate(){
  let name=format!("{}.part{:02}",f.download_name(),i+1);let cache=parts_dir.join(&name);
  let local=if fs::metadata(&cache).is_ok_and(|m|m.len()==spec.size){fs::read(&cache).ok().filter(|b|hash(b)==spec.sha256)}else{None};
  let b=match local{Some(b)=>b,None=>{
   let b=crate::news::net::request_limit(HOST,&p.raw_path(&name),None,spec.size as usize)?;
   if b.len() as u64!=spec.size||hash(&b)!=spec.sha256{return Err(format!("Part SHA-256 verification failed: {name}"))}
   storage::atomic_write(&cache,&b).map_err(|e|e.to_string())?;b
  }};
  joined.extend_from_slice(&b);
 }
 if joined.len()!=f.download_size(){return Err("Incomplete compressed package".into())}Ok(joined)
}
#[cfg(windows)]static CACHE_LOCK:std::sync::Mutex<()>=std::sync::Mutex::new(());
#[cfg(windows)]pub fn obtain(root:&Path,p:&Package,mut progress:impl FnMut(usize,usize))->Result<Vec<Vec<u8>>,String>{
 let _guard=CACHE_LOCK.lock().map_err(|_|"Translation cache lock failed".to_string())?;
 if let Some(files)=read_cached(root,p){record_check(root,p)?;return Ok(files)}
 let dir=p.cache_dir(root);fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
 let mut out=vec![];
 for (i,f) in p.files.iter().enumerate(){progress(i+1,p.files.len());let path=dir.join(&f.name);
  let local=matching_file(&path,f);
  let bytes=match local{Some(b)=>b,None=>{
   let bytes=if let Some(b)=reuse_file(root,p,f){b}else{f.decode(download_transport(p,f,&dir)?)?};
   if bytes.len() as u64!=f.size||hash(&bytes)!=f.sha256{return Err(format!("SHA-256 verification failed: {}",f.name))}
   // Preserve suspicious or manually edited cached data instead of installing it.
   if path.exists(){let suffix=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();let conflict=root.join("conflicts").join(format!("{}-{suffix}",f.name));fs::create_dir_all(conflict.parent().unwrap()).map_err(|e|e.to_string())?;fs::rename(&path,&conflict).map_err(|e|e.to_string())?;}
   storage::atomic_write(&path,&bytes).map_err(|e|e.to_string())?;bytes
  }};
  out.push(bytes);
 }
 if !p.verify(&out){return Err("Final translation verification failed".into())}
 storage::atomic_write(&dir.join("verified.json"),&serde_json::to_vec_pretty(p).unwrap()).map_err(|e|e.to_string())?;
 record_check(root,p)?;
 Ok(out)
}
#[cfg(windows)]fn record_check(root:&Path,p:&Package)->Result<(),String>{let j=serde_json::json!({"checked":crate::news::now(),"source":REPOSITORY,"language":p.language,"version":p.version,"files":p.files});storage::atomic_write(&root.join(if p.is_pso2(){"checks/pso2_translation.json"}else{"checks/remote_translation.json"}),&serde_json::to_vec_pretty(&j).unwrap()).map_err(|e|e.to_string())}
#[cfg(test)]
pub fn bundled_package()->Package{
 Package{language:"ru".into(),version:"1.0.46902-r1".into(),folder:Some("Russian".into()),files:core::PATCH.iter().map(|(n,b)|FileSpec{name:(*n).into(),size:b.len() as u64,sha256:hash(b),compression:None,packed_size:None,packed_sha256:None,parts:vec![]}).collect()}
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn validates_manifest_and_known_names(){let p=bundled_package();let m=Manifest{schema:1,game:"bpsr".into(),packages:vec![p.clone()]};let v=serde_json::to_vec(&m).unwrap();assert_eq!(Manifest::parse(&v).unwrap().package("ru"),Some(&p));let mut bad=m.clone();bad.packages[0].version="../danger".into();assert!(Manifest::parse(&serde_json::to_vec(&bad).unwrap()).is_err());bad=m.clone();bad.packages[0].files[0].name="evil.exe".into();assert!(Manifest::parse(&serde_json::to_vec(&bad).unwrap()).is_err());bad=Manifest{schema:1,game:"bpsr".into(),packages:vec![p.clone()]};bad.packages[0].folder=Some("../bad".into());assert!(Manifest::parse(&serde_json::to_vec(&bad).unwrap()).is_err());}
 #[test]fn reuses_only_matching_legacy_cache(){let p=bundled_package();let root=std::env::temp_dir().join(format!("legacy-{}",std::process::id()));let dir=root.join("translations/BPSR/ru");let _=fs::remove_dir_all(&root);fs::create_dir_all(&dir).unwrap();for (n,b) in core::PATCH{fs::write(dir.join(n),b).unwrap();}for f in &p.files{assert_eq!(hash(&reuse_file(&root,&p,f).unwrap()),f.sha256);}fs::write(dir.join(&p.files[0].name),b"bad").unwrap();assert!(reuse_file(&root,&p,&p.files[0]).is_none());fs::remove_dir_all(root).unwrap();}
 #[test]fn seed_contains_public_metadata_not_translation(){let m=seed_manifest();let r=m.package("ru").unwrap();assert_eq!(r.folder.as_deref(),Some("Russian"));assert_eq!(r.files[0].size,19334548);assert_eq!(r.files[0].parts.len(),10);}
 #[test]fn gzip_verifies_both_forms_and_rejects_bad_payload(){
  use std::io::Write;
  let data=b"translation content";let mut e=flate2::write::GzEncoder::new(Vec::new(),flate2::Compression::default());e.write_all(data).unwrap();let packed=e.finish().unwrap();
  let f=FileSpec{name:"3281192900.bytes".into(),size:data.len() as u64,sha256:hash(data),compression:Some("gzip".into()),packed_size:Some(packed.len() as u64),packed_sha256:Some(hash(&packed)),parts:vec![]};
  assert!(f.valid_transport());assert_eq!(f.decode(packed.clone()).unwrap(),data);let mut bad=packed;bad[0]^=1;assert!(f.decode(bad).is_err());
 }
 #[test]fn checks_sha256(){let p=bundled_package();let mut b:Vec<_>=core::PATCH.iter().map(|(_,x)|x.to_vec()).collect();assert!(p.verify(&b));b[0][0]^=1;assert!(!p.verify(&b));}
}

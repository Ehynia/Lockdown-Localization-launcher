use std::{collections::{BTreeSet, VecDeque}, env, fs, io, path::{Path, PathBuf}, sync::atomic::{AtomicBool, Ordering}};
pub const PATCH_NAMES:[&str;3]=["3281192900.bytes","283164427.bytes","3010727443.bytes"];
// Small synthetic fixtures only. Production builds never contain a translation table.
#[cfg(test)]
pub const PATCH:[(&str,&[u8]);3]=[(PATCH_NAMES[0],b"fixture translation"),(PATCH_NAMES[1],b"fixture2"),(PATCH_NAMES[2],b"fixture3")];
const DATA: [&str;3] = ["BPSR_STEAM_Data","BPSR_Data","BPSR_EPIC_Data"];
const BACKUP: &str = ".bpsr_ru_launcher_backup_v1";
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Game { pub data: PathBuf, pub kind: &'static str }
impl Game {
    pub fn is_pso2(&self)->bool { self.kind=="PSO2 Steam" }
    pub fn container(&self) -> PathBuf { self.data.join("StreamingAssets").join("container") }
    pub fn patch(&self) -> PathBuf { self.container().join("Patch") }
    pub fn backup(&self) -> PathBuf { self.data.join("StreamingAssets").join(BACKUP) }
    pub fn label(&self) -> String {
        let version = self.data.ancestors().filter_map(|p|p.file_name()?.to_str()).find(|s|s.starts_with("release_")).unwrap_or("");
        format!("{} {} • {}", self.kind, version, display_path(&self.data))
    }
    #[cfg(test)]
    pub fn status(&self) -> String {
        let p=self.patch();
        if PATCH.iter().all(|(n,b)|fs::read(p.join(n)).is_ok_and(|v|v==*b)) { "Русификатор установлен".into() }
        else if self.backup().exists() { "Патч изменён или удалён после установки".into() }
        else if PATCH.iter().any(|(n,_)|p.join(n).exists()) { "Найден другой патч (будет сохранён)".into() }
        else { "Русификатор не установлен".into() }
    }
    pub fn status_for_hashes(&self, desired:&[String])->usize{
        let Ok(current)=captured(&self.patch())else{return 24};
        let hashes:Vec<_>=current.iter().map(|b|b.as_ref().map(|v|crate::repo::hash(v))).collect();
        if hashes.iter().zip(desired).all(|(a,b)|a.as_ref()==Some(b))&&desired.len()==PATCH_NAMES.len(){return 21}
        if self.backup().exists(){
            let known=installed_hashes(&self.backup());
            if hashes.iter().zip(&known).all(|(a,b)|a.as_ref()==Some(b)){return 56}
            return 24
        }
        if current.iter().any(|b|b.is_some()){23}else{22}
    }

}
pub fn display_path(p:&Path)->String{
    let s=p.to_string_lossy();
    if let Some(t)=s.strip_prefix(r"\\?\UNC\"){format!(r"\\{t}")}
    else{s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()}
}
pub fn validate_data(path: &Path) -> Option<Game> {
    let name=path.file_name()?.to_str()?;
    if name.eq_ignore_ascii_case("pso2_bin") && path.join("pso2.exe").is_file() && path.join("data/win32reboot_na").is_dir() && safe_dir(path) && safe_dir(&path.join("data")) && safe_dir(&path.join("data/win32reboot_na")) { return Some(Game{data:fs::canonicalize(path).ok()?,kind:"PSO2 Steam"}) }
    let kind=if name.eq_ignore_ascii_case(DATA[0]) {"Steam"} else if name.eq_ignore_ascii_case(DATA[1]) {"Отдельный лаунчер"} else if name.eq_ignore_ascii_case(DATA[2]) {"Epic Games"} else {return None};
    let container=path.join("StreamingAssets").join("container");
    if !container.join("meta.pkg").is_file() || !container.join("m0.pkg").is_file() {return None}
    Some(Game {data:fs::canonicalize(path).ok()?,kind})
}
fn safe_dir(p:&Path) -> bool {
    let Ok(meta)=fs::symlink_metadata(p) else{return false};
    if !meta.is_dir() || meta.file_type().is_symlink(){return false}
    #[cfg(windows)] { use std::os::windows::fs::MetadataExt; if meta.file_attributes()&0x400!=0 {return false} }
    true
}
fn ignored(p:&Path) -> bool {
    let n=p.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    matches!(n.as_str(),"windows"|"$recycle.bin"|"system volume information"|"$windows.~bt"|"winsxs"|"node_modules"|".git"|"container"|"streamingassets"|"il2cpp_data"|"__macosx"|"cache"|"caches"|"temp"|"tmp")
}
pub fn scan(roots: Vec<PathBuf>, depth: Option<usize>, cancel:&AtomicBool, mut event:impl FnMut(&Path)) -> Vec<Game> {
    let mut found=Vec::new(); let mut seen=BTreeSet::new(); let mut queue=VecDeque::new();
    for p in roots { if p.is_file(){if let Some(parent)=p.parent(){queue.push_back((parent.to_owned(),0));}}else{queue.push_back((p,0));} }
    let mut counter=0usize;
    while let Some((p,d))=queue.pop_front() {
        if cancel.load(Ordering::Relaxed){break}
        if !safe_dir(&p){continue}
        let Ok(p)=fs::canonicalize(p) else{continue};
        if !seen.insert(p.clone()){continue}
        counter+=1; if counter%400==1 {event(&p)}
        if let Some(game)=validate_data(&p) { found.push(game);continue }
        if depth.is_some_and(|max|d>=max){continue}
        if let Ok(entries)=fs::read_dir(&p) { for entry in entries.flatten() { let q=entry.path(); if !ignored(&q)&&safe_dir(&q) {queue.push_back((q,d+1));} } }
    }
    sort_games(&mut found); found
}
fn version(p:&Path)->Vec<u32>{ p.ancestors().filter_map(|p|p.file_name()?.to_str()).find_map(|s|s.strip_prefix("release_")).map(|s|s.split(|c:char|!c.is_ascii_digit()).filter_map(|n|n.parse().ok()).collect()).unwrap_or_default() }
pub fn sort_games(games:&mut Vec<Game>){
    games.sort_by(|a,b| a.kind.cmp(b.kind).then_with(||version(&b.data).cmp(&version(&a.data))).then_with(||a.data.cmp(&b.data)));games.dedup_by(|a,b|a.data==b.data);
}
fn quoted(line:&str)->Vec<String>{
    let mut parts=Vec::new();let mut cur=String::new();let mut inside=false;let mut iter=line.chars();
    while let Some(c)=iter.next(){match(c,inside){('"',false)=>{inside=true;cur.clear()},('"',true)=>{inside=false;parts.push(std::mem::take(&mut cur))},('\\',true)=>{if let Some(x)=iter.next(){if x=='\\'||x=='"'{cur.push(x)}else{cur.push('\\');cur.push(x)}}},(_,true)=>cur.push(c),_=>{}}}parts
}
pub fn vdf_libraries(text:&str)->Vec<PathBuf>{
    text.lines().filter_map(|line|{let v=quoted(line); if v.len()>=2&&(v[0]=="path" || (v[0].chars().all(|c|c.is_ascii_digit())&&(v[1].contains(':')||v[1].starts_with('/')))){Some(PathBuf::from(&v[1]))}else{None}}).collect()
}
pub fn manifest_dir(text:&str)->Option<String>{
    text.lines().find_map(|line|{let v=quoted(line);if v.len()>=2&&v[0]=="installdir"&&!v[1].contains(['/', '\\', ':'])&&v[1]!=".."&&v[1]!="."&& !v[1].is_empty(){Some(v[1].clone())}else{None}})
}
pub fn steam_roots(steam:&Path)->Vec<PathBuf>{
    let mut libs=vec![steam.to_owned()];
    for x in ["steamapps/libraryfolders.vdf","config/libraryfolders.vdf"] { if let Ok(s)=fs::read_to_string(steam.join(x)){libs.extend(vdf_libraries(&s));} }
    let mut out=vec![];
    for lib in libs {let apps=lib.join("steamapps"); if let Ok(s)=fs::read_to_string(apps.join("appmanifest_3681810.acf")){if let Some(dir)=manifest_dir(&s){out.push(apps.join("common").join(dir));}}
        if let Ok(s)=fs::read_to_string(apps.join("appmanifest_1056640.acf")){if let Some(dir)=manifest_dir(&s){out.push(apps.join("common").join(dir));}}
        out.push(apps.join("common").join("PHANTASYSTARONLINE2_NA_STEAM"));
        out.push(apps.join("common").join("Blue Protocol Star Resonance"));
        out.push(apps.join("common").join("Blue Protocol_ Star Resonance"));
    }out
}
pub fn common_roots()->Vec<PathBuf>{
    let mut roots=vec![];
    for name in ["LOCALAPPDATA","ProgramFiles","ProgramFiles(x86)","ProgramData","USERPROFILE"]{
        if let Some(base)=env::var_os(name){let p=PathBuf::from(base);
            for rel in ["Blue Protocol Star Resonance","Blue Protocol","BPSR","StarLauncher","A Plus","A PLUS JAPAN","Programs/Blue Protocol Star Resonance","Programs/BPSR","Programs/StarLauncher","Epic Games/BlueProtocolStarResonance","Epic Games/Blue Protocol Star Resonance","Games/Blue Protocol Star Resonance","Games/BPSR"] {roots.push(p.join(rel));}
            roots.extend(steam_roots(&p.join("Steam")));
        }
    }roots
}
fn ensure(game:&Game)->io::Result<()>{
    if game.is_pso2()||validate_data(&game.data).is_none(){return Err(io::Error::other("Папка игры больше не существует или неполная."))}
    for p in [game.container(), game.patch(),game.backup()] {if p.exists()&&!safe_dir(&p){return Err(io::Error::other("Обнаружена ссылка или перенаправление папки. Установка отменена."))}}
    for n in PATCH_NAMES {let p=game.patch().join(n); if fs::symlink_metadata(&p).is_ok_and(|m|!m.file_type().is_file()){return Err(io::Error::other("Файл патча не является обычным файлом."))}}
    Ok(())
}
fn read_optional(p:&Path)->io::Result<Option<Vec<u8>>>{match fs::read(p){Ok(b)=>Ok(Some(b)),Err(e) if e.kind()==io::ErrorKind::NotFound=>Ok(None),Err(e)=>Err(e)}}
fn replace(p:&Path,b:&[u8])->io::Result<()>{
    use std::io::Write;
    let file=p.file_name().unwrap_or_default().to_string_lossy();
    let temp=p.with_file_name(format!(".{file}.bpsr-tmp-{}",std::process::id()));
    let mut f=fs::OpenOptions::new().create_new(true).write(true).open(&temp)?;
    let result=(||{f.write_all(b)?;f.sync_all()?;drop(f);fs::rename(&temp,p)})();
    if result.is_err(){let _=fs::remove_file(&temp);}result
}
fn set_file(p:&Path,data:Option<&[u8]>)->io::Result<()>{match data{Some(b)=>replace(p,b),None=>match fs::remove_file(p){Err(e) if e.kind()==io::ErrorKind::NotFound=>Ok(()),r=>r}}}
fn captured(p:&Path)->io::Result<Vec<Option<Vec<u8>>>>{PATCH_NAMES.iter().map(|n|read_optional(&p.join(n))).collect()}
fn change(p:&Path,from:&[Option<Vec<u8>>],to:&[Option<Vec<u8>>])->io::Result<()>{
    for (i,n) in PATCH_NAMES.iter().enumerate(){if let Err(e)=set_file(&p.join(n),to[i].as_deref()){
        let mut errors=vec![];for (j,old) in PATCH_NAMES.iter().enumerate().take(i){if let Err(e)=set_file(&p.join(old),from[j].as_deref()){errors.push(e.to_string())}}
        return Err(io::Error::other(format!("Не удалось записать {n}: {e}. {}",if errors.is_empty(){"Предыдущие изменения отменены.".into()}else{format!("Откат неполный: {}",errors.join("; "))})))
    }}Ok(())
}
fn original(backup:&Path)->io::Result<Vec<Option<Vec<u8>>>>{
    let state=fs::read_to_string(backup.join("state.txt"))?;
    let bits=state.trim();
    if bits.len()!=3||!bits.chars().all(|x|x=='0'||x=='1'){return Err(io::Error::other("Неверная резервная копия."))}
    PATCH_NAMES.iter().zip(bits.bytes()).map(|(n,yes)| if yes==b'1'{fs::read(backup.join(n)).map(Some)}else{Ok(None)}).collect()
}
fn installed_hashes(backup:&Path)->Vec<String>{
    fs::read_to_string(backup.join("installed.sha256")).ok().and_then(|s|{let v:Vec<String>=s.lines().map(str::to_owned).collect();(v.len()==PATCH_NAMES.len()&&v.iter().all(|h|h.len()==64&&h.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f')))).then_some(v)}).unwrap_or_else(crate::repo::bundled_hashes)
}
#[cfg(test)]
pub fn install(game:&Game)->io::Result<String>{
    let package:Vec<Vec<u8>>=PATCH.iter().map(|(_,b)|b.to_vec()).collect();
    install_verified(game,package)
}
#[cfg(test)]
pub fn install_verified(game:&Game,package:Vec<Vec<u8>>)->io::Result<String>{
    install_package(game,package,&crate::repo::bundled_hashes())
}
pub fn install_package(game:&Game,package:Vec<Vec<u8>>,expected:&[String])->io::Result<String>{
    if package.len()!=PATCH_NAMES.len()||expected.len()!=PATCH_NAMES.len()||!package.iter().zip(expected).all(|(data,h)|crate::repo::hash(data)==*h){return Err(io::Error::other("Translation package failed SHA-256 verification"))}
    ensure(game)?;
    let p=game.patch();let backup=game.backup();fs::create_dir_all(&p)?;
    let before=captured(&p)?;let after:Vec<Option<Vec<u8>>>=package.into_iter().map(Some).collect();
    if before==after{return Ok("Уже установлен этот перевод.".into())}
    if backup.exists(){
        let old=original(&backup)?;let owned=installed_hashes(&backup);
        for (i,f) in before.iter().enumerate(){if f.is_some()&&*f!=old[i]&&*f!=after[i]&&f.as_ref().is_some_and(|b|crate::repo::hash(b)!=owned[i]){
            return Err(io::Error::other("Файлы изменены другой программой. Сначала сохраните/проверьте их вручную."))
        }}
    }else{
        fs::create_dir(&backup)?;
        let result=(||->io::Result<()>{let mut bits=String::new();for (n,v) in PATCH_NAMES.iter().zip(before.iter()){match v{Some(b)=>{replace(&backup.join(n),b)?;bits.push('1')},None=>bits.push('0')}} replace(&backup.join("state.txt"),bits.as_bytes())})();
        if let Err(e)=result {let _=fs::remove_dir_all(&backup);return Err(e)}
    }
    change(&p,&before,&after)?;
    if captured(&p)?!=after{return Err(io::Error::other("Проверка записанных файлов не прошла; резервная копия сохранена."))}
    if let Err(e)=replace(&backup.join("installed.sha256"),expected.join("
").as_bytes()){
        let _=change(&p,&after,&before);return Err(e)
    }
    Ok("Перевод установлен. Резервная копия сохранена.".into())
}
pub fn uninstall(game:&Game)->io::Result<String>{
    ensure(game)?;let p=game.patch();let backup=game.backup();
    if !backup.exists(){return Ok("Нет установки, выполненной этой утилитой. Чужие файлы не тронуты.".into())}
    let before=captured(&p)?;let old=original(&backup)?;
    let owned=installed_hashes(&backup);
    for (i,_) in PATCH_NAMES.iter().enumerate(){if before[i]!=old[i]&&before[i].as_ref().is_some_and(|b|crate::repo::hash(b)!=owned[i]){return Err(io::Error::other("Патч был изменён после установки. Не буду перезаписывать его автоматически."))}}
    fs::create_dir_all(&p)?;change(&p,&before,&old)?;
    if captured(&p)?!=old{return Err(io::Error::other("Проверка отката не прошла. Бэкап сохранён."))}
    // Delete only the three known backups and state file, not unrelated data.
    for n in PATCH_NAMES{if backup.join(n).is_file(){fs::remove_file(backup.join(n))?}}fs::remove_file(backup.join("state.txt"))?;let _=fs::remove_file(backup.join("installed.sha256"));let _=fs::remove_dir(&backup);
    Ok("Предыдущие файлы восстановлены. Русификатор удалён.".into())
}
#[cfg(test)]
mod tests{
    use super::*;
    fn fixture(name:&str)->(PathBuf,Game){let root=env::temp_dir().join(format!("bpsr-test-{}-{name}",std::process::id()));let _=fs::remove_dir_all(&root);let d=root.join("game/release_4.2/game_mini/BPSR_Data");let p=d.join("StreamingAssets/container");fs::create_dir_all(&p).unwrap();fs::write(p.join("meta.pkg"),b"meta").unwrap();fs::write(p.join("m0.pkg"),b"data").unwrap();let game=validate_data(&d).unwrap();(root,game)}
    #[test]fn detect_install_rollback(){let(root,g)=fixture("rollback");fs::create_dir_all(g.patch()).unwrap();fs::write(g.patch().join(PATCH[0].0),b"original").unwrap();fs::write(g.patch().join("foreign.bytes"),b"untouched").unwrap();assert_eq!(scan(vec![root.clone()],None,&AtomicBool::new(false),|_|{}),vec![g.clone()]);install(&g).unwrap();assert_eq!(g.status(),"Русификатор установлен");install(&g).unwrap();uninstall(&g).unwrap();assert_eq!(fs::read(g.patch().join(PATCH[0].0)).unwrap(),b"original");assert!(!g.patch().join(PATCH[1].0).exists());assert_eq!(fs::read(g.patch().join("foreign.bytes")).unwrap(),b"untouched");fs::remove_dir_all(root).unwrap()}
    #[test]fn verified_remote_update_and_rollback(){
       let(root,g)=fixture("remote");fs::create_dir_all(g.patch()).unwrap();fs::write(g.patch().join(PATCH[0].0),b"original").unwrap();
       install(&g).unwrap();let remote:Vec<Vec<u8>>=vec![b"new-translation".to_vec(),b"new2".to_vec(),b"new3".to_vec()];let hashes:Vec<String>=remote.iter().map(|b|crate::repo::hash(b)).collect();
       assert_eq!(g.status_for_hashes(&hashes),56);install_package(&g,remote.clone(),&hashes).unwrap();assert_eq!(g.status_for_hashes(&hashes),21);assert_eq!(fs::read(g.patch().join(PATCH[0].0)).unwrap(),remote[0]);uninstall(&g).unwrap();assert_eq!(fs::read(g.patch().join(PATCH[0].0)).unwrap(),b"original");fs::remove_dir_all(root).unwrap();
    }
    #[test]fn no_foreign_overwrite(){let(root,g)=fixture("foreign");install(&g).unwrap();fs::write(g.patch().join(PATCH[0].0),b"new foreign").unwrap();assert!(uninstall(&g).is_err());assert!(install(&g).is_err());assert_eq!(fs::read(g.patch().join(PATCH[0].0)).unwrap(),b"new foreign");fs::remove_dir_all(root).unwrap()}
    #[test]fn clean_install_uninstall(){let(root,g)=fixture("clean");install(&g).unwrap();uninstall(&g).unwrap();assert!(PATCH.iter().all(|(n,_)|!g.patch().join(n).exists()));fs::remove_dir_all(root).unwrap()}
    #[test]fn invalid_detect(){assert!(validate_data(Path::new("BPSR_STEAM_Data")).is_none());}
    #[test]fn vdf(){assert_eq!(vdf_libraries(r#""path" "D:\\SteamLibrary""#),vec![PathBuf::from(r"D:\SteamLibrary")]);assert_eq!(manifest_dir(r#""installdir" "My Game""#),Some("My Game".into()));assert_eq!(manifest_dir(r#""installdir" "../escape""#),None);}

    #[test]fn custom_steam_library_and_versions(){
        let root=env::temp_dir().join(format!("bpsr-test-{}-custom",std::process::id()));let _=fs::remove_dir_all(&root);
        let steam=root.join("Steam");let custom=root.join("OtherDisk");fs::create_dir_all(steam.join("steamapps")).unwrap();fs::create_dir_all(custom.join("steamapps")).unwrap();
        fs::write(steam.join("steamapps/libraryfolders.vdf"),format!("\"path\" \"{}\"",custom.display())).unwrap();
        fs::write(custom.join("steamapps/appmanifest_3681810.acf"),"\"installdir\" \"Custom game\"").unwrap();
        let data=custom.join("steamapps/common/Custom game/bpsr/BPSR_STEAM_Data");let p=data.join("StreamingAssets/container");fs::create_dir_all(&p).unwrap();fs::write(p.join("meta.pkg"),b"meta").unwrap();fs::write(p.join("m0.pkg"),b"data").unwrap();
        let games=scan(steam_roots(&steam),Some(9),&AtomicBool::new(false),|_|{});assert_eq!(games.len(),1);assert_eq!(games[0].kind,"Steam");fs::remove_dir_all(root).unwrap();
    }
}

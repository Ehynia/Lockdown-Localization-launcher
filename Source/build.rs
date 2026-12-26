use std::{env,path::PathBuf,process::Command};
fn main(){
 println!("cargo:rerun-if-changed=assets/launcher.ico");
 println!("cargo:rerun-if-env-changed=WINDRES");
 println!("cargo:rerun-if-env-changed=PSO2_ENGINE_EXE");
 for f in ["Pso2Engine.cs","ArchiveTransaction.cs","Pso2Cli.cs"]{println!("cargo:rerun-if-changed=backend/{f}");}
 if env::var("CARGO_CFG_TARGET_OS").as_deref()!=Ok("windows"){return}
 let out=PathBuf::from(env::var_os("OUT_DIR").unwrap());
 let engine=out.join("Pso2Patch.exe");
 if let Some(prebuilt)=env::var_os("PSO2_ENGINE_EXE"){
  std::fs::copy(prebuilt,&engine).expect("copy compiled PSO2 backend");
 }else{
  let windows=PathBuf::from(env::var_os("WINDIR").expect("On non-Windows, set PSO2_ENGINE_EXE to the compiled .NET Framework x64 backend"));
  let compiler=windows.join("Microsoft.NET/Framework64/v4.0.30319/csc.exe");
  let source=PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("backend");
  let status=Command::new(compiler).args(["/nologo","/optimize+","/target:exe","/platform:x64"]).arg(format!("/out:{}",engine.display())).arg(source.join("Pso2Engine.cs")).arg(source.join("ArchiveTransaction.cs")).arg(source.join("Pso2Cli.cs")).status().expect(".NET Framework compiler not available");
  assert!(status.success(),"PSO2 backend compile failed");
 }
 let icon=PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("assets/launcher.ico");
 let rc=out.join("launcher.rc");
 let version=env!("CARGO_PKG_VERSION");
 let nums:Vec<_>=version.split('.').map(|x|x.parse::<u16>().expect("numeric version")).collect();
 assert_eq!(nums.len(),3);
 let resource=format!(r#"101 ICON "{}"
1 VERSIONINFO
FILEVERSION {},{},{},0
PRODUCTVERSION {},{},{},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "Lockdown Localization Launcher\0"
   VALUE "FileVersion", "{}\0"
   VALUE "InternalName", "Lockdown_Localization\0"
   VALUE "OriginalFilename", "Lockdown_Localization.exe\0"
   VALUE "ProductName", "Lockdown Localization\0"
   VALUE "ProductVersion", "{}\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END
"#,icon.to_string_lossy().replace('\\',"/"),nums[0],nums[1],nums[2],nums[0],nums[1],nums[2],version,version);
 std::fs::write(&rc,resource).expect("write Windows icon and version metadata");
 let res=out.join("launcher.res");
 let target=env::var("TARGET").unwrap_or_default();
 let result=if target.ends_with("msvc"){
  Command::new("rc.exe").arg("/nologo").arg(format!("/fo{}",res.display())).arg(&rc).status()
 }else{
  let tool=env::var("WINDRES").unwrap_or_else(|_|"x86_64-w64-mingw32-windres".into());
  Command::new(tool).arg(&rc).args(["-O","coff","-o"]).arg(&res).status()
 };
 if result.is_ok_and(|s|s.success()){println!("cargo:rustc-link-arg={}",res.display())}else{panic!("Windows resource compiler unavailable; cannot build release metadata");}
}

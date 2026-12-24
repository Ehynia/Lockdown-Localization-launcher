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
  let status=Command::new(compiler).args(["/nologo","/optimize+","/target:exe","/platform:x64"]).arg(format!("/out:{}",engine.display())).args(["backend/Pso2Engine.cs","backend/ArchiveTransaction.cs","backend/Pso2Cli.cs"]).status().expect(".NET Framework compiler not available");
  assert!(status.success(),"PSO2 backend compile failed");
 }
 let icon=PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("assets/launcher.ico");
 let rc=out.join("launcher.rc");
 std::fs::write(&rc,format!("101 ICON \"{}\"\n",icon.to_string_lossy().replace('\\',"/"))).unwrap();
 let res=out.join("launcher.res");
 let target=env::var("TARGET").unwrap_or_default();
 let result=if target.ends_with("msvc"){
  Command::new("rc.exe").arg("/nologo").arg(format!("/fo{}",res.display())).arg(&rc).status()
 }else{
  let tool=env::var("WINDRES").unwrap_or_else(|_|"x86_64-w64-mingw32-windres".into());
  Command::new(tool).arg(&rc).args(["-O","coff","-o"]).arg(&res).status()
 };
 if result.is_ok_and(|s|s.success()){println!("cargo:rustc-link-arg={}",res.display())}else{println!("cargo:warning=Icon resource compiler unavailable; default icon used");}
}

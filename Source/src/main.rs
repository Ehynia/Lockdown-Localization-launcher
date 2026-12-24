#![cfg_attr(all(windows,not(test)),windows_subsystem = "windows")]
mod core;
mod lang;
mod news;
mod storage;
mod repo;
mod pso2;
mod visual;
#[cfg(any(windows,test))] mod launch;
#[cfg(any(windows,test))] mod animation;
#[cfg(windows)] mod win;
#[cfg(windows)]fn main(){win::run();}
#[cfg(not(windows))]fn main(){println!("BPSR RU Launcher предназначен для Windows");}

#[cfg(any(windows,test))] mod dpi;
#[cfg(any(windows,test))] mod art;

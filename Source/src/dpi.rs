use std::sync::atomic::{AtomicU32,Ordering};
static EFFECTIVE_DPI:AtomicU32=AtomicU32::new(96);
pub fn fit_dpi(native:u32,work_w:i32,work_h:i32)->u32{
    native.clamp(48,384).min((work_w.max(1) as u32*96/1280).max(1)).min((work_h.max(1) as u32*96/720).max(1))
}
pub fn scale(value:i32,dpi:u32)->i32{((value as i64*dpi as i64+48)/96) as i32}
pub fn set(dpi:u32){EFFECTIVE_DPI.store(dpi.max(1),Ordering::Relaxed)}
pub fn px(v:i32)->i32{scale(v,EFFECTIVE_DPI.load(Ordering::Relaxed))}
pub fn logical(v:i32)->i32{((v as i64*96).div_euclid(EFFECTIVE_DPI.load(Ordering::Relaxed) as i64)) as i32}
#[cfg(test)]mod tests{use super::*;
 #[test]fn dpi_scaling(){assert_eq!(scale(1280,120),1600);assert_eq!(scale(720,120),900);assert_eq!(scale(15,120),19);assert_eq!(scale(1280,144),1920);}
 #[test]fn fits_small_displays(){let d=fit_dpi(144,1366,728);assert!(scale(1280,d)<=1366);assert!(scale(720,d)<=728);assert_eq!(fit_dpi(120,1920,1040),120);}
}

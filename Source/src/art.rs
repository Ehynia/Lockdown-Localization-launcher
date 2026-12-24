use std::io::Cursor;
pub const WIDTH:i32=1920;
pub const HEIGHT:i32=1080;
const ART:[&[u8];3]=[include_bytes!("../assets/wallpaper_0.jpg"),include_bytes!("../assets/wallpaper_1.jpg"),include_bytes!("../assets/wallpaper_2.jpg")];
// Original 256px resource from BPSR_STEAM.exe; only the outer tile corners are masked.
const ICON:&[u8;256*256*4]=include_bytes!("../assets/bpsr_icon.rgba");
/// Re-render the sidebar tile at the actual pixel scale instead of stretching a low-res screenshot.
const PS_ICON:&[u8;256*256*4]=include_bytes!("../assets/pso2_icon.rgba");
pub fn stamp_icon(image:&mut [u8],width:i32,height:i32){
 stamp_tile(image,width,height,166,ICON);stamp_tile(image,width,height,302,PS_ICON);
}
fn stamp_tile(image:&mut [u8],width:i32,height:i32,y0_native:i32,icon:&[u8]){
 if width<80||height<50||image.len()!=(width as usize*height as usize*4){return}
 let sx=|v:i32|(v*width+WIDTH/2)/WIDTH;
 let sy=|v:i32|(v*height+HEIGHT/2)/HEIGHT;
 let index=|x:i32,y:i32|((y*width+x)*4) as usize;
 let sample=index(sx(55),sy(148));let bg=[image[sample],image[sample+1],image[sample+2],255];
 // Cover the baked old tile and its small JPEG edge halo, keeping the sidebar separator untouched.
 for y in sy(y0_native-8)..sy(y0_native+87){for x in sx(13)..sx(110){let i=index(x,y);image[i..i+4].copy_from_slice(&bg);}}
 let x0=sx(19);let y0=sy(y0_native);let w=(sx(100)-x0).max(1) as usize;let h=(sy(y0_native+81)-y0).max(1) as usize;
 // Area-weighted resampling of the original RGBA icon. Alpha and color are averaged together,
 // so tiny rounded edges do not acquire a bright fringe.
 for y in 0..h{let ya=y*256;let yb=(y+1)*256;
  for x in 0..w{let xa=x*256;let xb=(x+1)*256;let mut total=0u64;let mut a=0u64;let mut prem=[0u64;3];
   for yy in (ya/h)..=((yb-1)/h){let wy=yb.min((yy+1)*h)-ya.max(yy*h);
    for xx in (xa/w)..=((xb-1)/w){let wx=xb.min((xx+1)*w)-xa.max(xx*w);let weight=(wx*wy) as u64;let i=(yy*256+xx)*4;let alpha=icon[i+3] as u64;total+=weight;a+=weight*alpha;
     prem[0]+=icon[i+2] as u64*alpha*weight;prem[1]+=icon[i+1] as u64*alpha*weight;prem[2]+=icon[i] as u64*alpha*weight;
    }
   }
   let i=index(x0+x as i32,y0+y as i32);let denom=total*255;
   for c in 0..3{image[i+c]=((prem[c]+bg[c] as u64*(denom-a)+denom/2)/denom) as u8;}image[i+3]=255;
  }
 }
}
const PS_ART:[&[u8];3]=[include_bytes!("../assets/pso2_0.jpg"),include_bytes!("../assets/pso2_1.jpg"),include_bytes!("../assets/pso2_2.jpg")];
pub fn wallpapers_for(ps:bool)->Result<Vec<Vec<u8>>,String>{
 (if ps{&PS_ART}else{&ART}).iter().map(|bytes|{let mut decoder=jpeg_decoder::Decoder::new(Cursor::new(*bytes));let rgb=decoder.decode().map_err(|e|e.to_string())?;
  let info=decoder.info().ok_or("Missing wallpaper info")?;
  if info.width as i32!=WIDTH||info.height as i32!=HEIGHT||info.pixel_format!=jpeg_decoder::PixelFormat::RGB24{return Err("Invalid wallpaper".into())}
  let mut bgrx=Vec::with_capacity((WIDTH*HEIGHT*4) as usize);
  for x in rgb.chunks_exact(3){bgrx.extend_from_slice(&[x[2],x[1],x[0],255]);}stamp_icon(&mut bgrx,WIDTH,HEIGHT);Ok(bgrx)
 }).collect()
}
pub fn wallpapers()->Result<Vec<Vec<u8>>,String>{wallpapers_for(false)}
#[cfg(test)]#[test]fn embedded_gallery_is_valid(){let images=wallpapers().unwrap();assert_eq!(images.len(),3);for im in images{assert_eq!(im.len(),(WIDTH*HEIGHT*4) as usize);}assert_eq!(wallpapers_for(true).unwrap().len(),3);}

#[cfg(test)]#[test]fn icon_native_dpi(){let(w,h)=(1600,900);let mut image=vec![20u8;(w*h*4) as usize];stamp_icon(&mut image,w,h);let i=((173*w+49)*4) as usize;assert_ne!(&image[i..i+3],&[20,20,20]);assert_eq!(image[i+3],255);}

//! Small, deterministic, premultiplied glass/rain overlays. No backdrop distortion.
pub const TRANSITION_MS:u64=170;
pub fn easing_ms(elapsed:u64)->u8{crate::animation::smooth_alpha((elapsed.min(TRANSITION_MS)*255/TRANSITION_MS) as u8)}
fn hash(mut n:u32)->u32{n^=n>>16;n=n.wrapping_mul(0x7feb352d);n^=n>>15;n=n.wrapping_mul(0x846ca68b);n^(n>>16)}
fn unit(n:u32)->f32{(hash(n)&65535) as f32/65535.}
/// premultiplied BGRA, alpha no greater than 42 on the moving rain layer.
fn dot(b:&mut[u8],w:i32,h:i32,x:i32,y:i32,rgb:[u8;3],alpha:u8){
 if x<0||y<0||x>=w||y>=h{return}
 let i=((y*w+x)*4) as usize;
 // The highest-coverage contour wins; no bright buildup at intersections.
 if b[i+3]>=alpha{return}
 for j in 0..3{b[i+j]=((rgb[2-j] as u16*alpha as u16+127)/255) as u8}b[i+3]=alpha;
}
fn line(b:&mut[u8],w:i32,h:i32,x0:f32,y0:f32,x1:f32,y1:f32,rgb:[u8;3],a:u8){
 let dx=x1-x0;let dy=y1-y0;let steps=dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
 for j in 0..=steps{let t=j as f32/steps as f32;let x=x0+t*dx;let y=y0+t*dy;let xi=x.floor();let yi=y.floor();let fx=x-xi;let fy=y-yi;
  for (ox,oy,m) in [(0,0,(1.-fx)*(1.-fy)),(1,0,fx*(1.-fy)),(0,1,(1.-fx)*fy),(1,1,fx*fy)]{dot(b,w,h,xi as i32+ox,yi as i32+oy,rgb,(a as f32*m).round() as u8)}
 }
}
pub fn rain_frame(buf:&mut[u8],w:i32,h:i32,seconds:f32){
 buf.fill(0);if w<=0||h<=0||buf.len()!=w as usize*h as usize*4{return}
 let sx=w as f32/1200.;let sy=h as f32/720.;let t=seconds;
 for j in 0..125u32 {
  let x=20.+unit(j*7+1)*1170.;let mut y=-15.+unit(j*7+2)*750.;
  let r=if j<105{1.+unit(j*7+3)*2.8}else{3.2+unit(j*7+3)*4.2};
  let speed=if j<105{2.+unit(j*7+4)*13.}else{18.+unit(j*7+4)*27.};
  let phi=unit(j*7+5)*6.283185; y=(y+t*speed+15.).rem_euclid(750.)-15.;
  let x=x+1.5*(phi+t*0.72+y*0.018).sin();
  let ry=r*(1.15+0.25*phi.sin());
  // Split the contour into a muted dark rim and a faint specular highlight.
  let mut last=None;
  for k in 0..21{
   let a=k as f32*6.283185/20.;let pt=((x+r*a.cos())*sx,(y+ry*a.sin())*sy);
   if let Some((lx,ly))=last {if k<=10{line(buf,w,h,lx,ly,pt.0,pt.1,[7,18,28],25)}else{line(buf,w,h,lx,ly,pt.0,pt.1,[205,235,247],36)}}
   last=Some(pt);
  }
  if r>2.3{line(buf,w,h,(x-r*0.45)*sx,(y-ry*0.45)*sy,(x+r*0.15)*sx,(y-ry*0.68)*sy,[235,249,255],27)}
 }
 for j in 0..9u32{
  let x=55.+unit(1300+j*6)*1110.;let length=52.+unit(1301+j*6)*98.;let speed=32.+unit(1302+j*6)*43.;let phi=unit(1303+j*6)*6.283185;
  let tip=(unit(1304+j*6)*1040.+t*speed).rem_euclid(1040.)-160.;let mut last=None;
  let count=(length/3.).ceil() as i32;
  for k in 0..=count{let u=k as f32/count as f32;let y=tip-length+u*length;let cx=x+2.6*(u*11.+phi).sin()+1.2*(u*23.+phi+t*0.6).sin();
   let pt=(cx*sx,y*sy);if let Some((lx,ly))=last{
    line(buf,w,h,lx+sx,ly,pt.0+sx,pt.1,[6,17,28],21);
    line(buf,w,h,lx-sx*0.7,ly,pt.0-sx*0.7,pt.1,[213,239,250],30);
   }last=Some(pt);
  }
  if let Some((x,y))=last {line(buf,w,h,x-1.,y,x,y+2.,[213,239,250],36);}
 }
}
/// A single cached translucent dock with a soft shadow and fine glass grain.
pub fn dock_frame(buf:&mut[u8],w:i32,h:i32,scale:f32){
 if w<=0||h<=0||buf.len()!=w as usize*h as usize*4{return}
 let bounds=[(112.-84.)*scale,(570.-544.)*scale,(1250.-84.)*scale,(700.-544.)*scale];
 let inner=[bounds[0]+scale,bounds[1]+scale,bounds[2]-scale,bounds[3]-scale];
 for y in 0..h{for x in 0..w{
  let (body,total)=crate::animation::panel_coverage(x as f32+0.5,y as f32+0.5,bounds,12.*scale,24.*scale,8.*scale);
  let (inside,_)=crate::animation::panel_coverage(x as f32+0.5,y as f32+0.5,inner,11.*scale,1.,0.);
  let edge=body.saturating_sub(inside) as u32;
  let a=(body as u32* (130.+(y as f32/scale-26.).clamp(0.,130.)*0.25) as u32/255).min(255);
  let shadow=total.saturating_sub(body) as u32;
  let border=edge*52/255;
  let grain=((hash((x as u32).wrapping_add((y as u32).wrapping_mul(65537)))&7) as i32)-3;
  let tint=[(15+grain).clamp(0,255) as u32,(29+grain).clamp(0,255) as u32,(46+grain).clamp(0,255) as u32];
  let i=((y*w+x)*4) as usize;
  let mut alpha=(a+shadow*(255-a)/255).min(255);
  // Add independent, cached soft shadows below both raised buttons.
  for r in [[(740.-84.)*scale,(602.-544.)*scale,(970.-84.)*scale,(680.-544.)*scale],[(982.-84.)*scale,(602.-544.)*scale,(1226.-84.)*scale,(680.-544.)*scale]]{
   let (b,s)=crate::animation::panel_coverage(x as f32+0.5,y as f32+0.5,r,10.*scale,10.*scale,5.*scale);
   let k=s.saturating_sub(b) as u32*body as u32/255;alpha=(alpha+k*(255-alpha)/255).min(255);
  }
  for j in 0..3{buf[i+j]=((tint[2-j]*a/255+[151u32,192,218][2-j]*border/255).min(alpha+border).min(255)) as u8;}
  buf[i+3]=(alpha+border*(255-alpha)/255).min(255) as u8;
  // Guarantee valid premultiplied alpha, including thin border pixels.
  for j in 0..3{buf[i+j]=buf[i+j].min(buf[i+3]);}
 }}
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn rain_is_translucent_and_changes_without_image_warp(){let mut a=vec![0;600*360*4];let mut b=a.clone();rain_frame(&mut a,600,360,0.);rain_frame(&mut b,600,360,0.25);assert_ne!(a,b);assert!(a.chunks_exact(4).any(|p|p[3]>0));assert!(a.chunks_exact(4).all(|p|p[3]<=36&&p[..3].iter().all(|v|*v<=p[3])));}
 #[test]fn dock_is_translucent_and_premultiplied(){let (w,h)=(1194,176);let mut a=vec![0;w*h*4];dock_frame(&mut a,w as i32,h as i32,1.);assert_eq!(a[3],0);let q=((90*w+100)*4) as usize;assert!(a[q+3]>100&&a[q+3]<220);assert!(a.chunks_exact(4).all(|p|p[..3].iter().all(|v|*v<=p[3])));}
 #[test]fn short_transition(){assert_eq!(easing_ms(0),0);assert_eq!(easing_ms(170),255);assert!(easing_ms(85)>120&&easing_ms(85)<135);}
}

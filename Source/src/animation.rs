/// Interpolate from the currently displayed frame, not the previous wallpaper asset.
pub fn blend_frame(from:&[u8],to:&[u8],a:u16)->Vec<u8>{
    debug_assert_eq!(from.len(),to.len());
    let a=a.min(255);
    from.iter().zip(to).map(|(&l,&r)|((l as u16*(255-a)+r as u16*a)/255) as u8).collect()
}
pub fn hover_step(value:u8,hot:bool)->u8{
    if hot {value.saturating_add(51)} else {value.saturating_sub(51)}
}
/// A short reversible settings-panel fade. Never jumps to a new endpoint.
pub fn panel_step(progress:u8,open:bool,elapsed_ms:u64)->u8{let step=((elapsed_ms.min(140)*255+70)/140) as u8;if open{progress.saturating_add(step)}else{progress.saturating_sub(step)}}
pub fn smooth_alpha(progress:u8)->u8{let a=progress as u32;((a*a*(765-2*a)+32512)/65025).min(255) as u8}
fn rounded_distance(x:f32,y:f32,rect:[f32;4],radius:f32)->f32{
 let [l,t,r,b]=rect;let hx=(r-l)/2.0;let hy=(b-t)/2.0;
 let dx=(x-(l+r)/2.0).abs()-(hx-radius);let dy=(y-(t+b)/2.0).abs()-(hy-radius);
 (dx.max(0.0).powi(2)+dy.max(0.0).powi(2)).sqrt()+dx.max(dy).min(0.0)-radius
}
/// Body coverage and a soft shadow. Calculated once for a cached panel, not per animation frame.
pub fn panel_coverage(x:f32,y:f32,rect:[f32;4],radius:f32,blur:f32,offset:f32)->(u8,u8){
 let body=((0.5-rounded_distance(x,y,rect,radius)).clamp(0.0,1.0)*255.0).round() as u8;
 if body==255{return (255,255)}
 let d=rounded_distance(x,y-offset,rect,radius).max(0.0);
 let falloff=(1.0-d/blur.max(1.0)).clamp(0.0,1.0);
 let shadow=(falloff*falloff*111.0).round() as u8;
 let total=body as u16+(shadow as u16*(255-body as u16)+127)/255;
 (body,total as u8)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn shadow_is_transparent_outside_and_opaque_inside(){let r=[30.0,30.0,100.0,100.0];assert_eq!(panel_coverage(65.0,65.0,r,10.,24.,6.),(255,255));assert_eq!(panel_coverage(0.0,0.0,r,10.,24.,6.),(0,0));let a=panel_coverage(65.0,108.0,r,10.,24.,6.);assert_eq!(a.0,0);assert!(a.1>0&&a.1<255);}
    #[test] fn panel_transition_reverses(){let mut v=0;v=panel_step(v,true,70);assert_eq!(v,128);let a=smooth_alpha(v);v=panel_step(v,false,35);assert!(smooth_alpha(v)<a);v=panel_step(v,false,150);assert_eq!(smooth_alpha(v),0);v=panel_step(v,true,140);assert_eq!(smooth_alpha(v),255);}
    #[test] fn hover_reverses_without_reset(){
        let mut a=0;
        for _ in 0..3{a=hover_step(a,true);}
        assert_eq!(a,153);assert_eq!(hover_step(a,false),102);
        for _ in 0..10{a=hover_step(a,true);}assert_eq!(a,255);
        for _ in 0..10{a=hover_step(a,false);}assert_eq!(a,0);
    }
    #[test] fn wallpaper_interruption_starts_at_visible_frame(){
        let a=[0,255,90,255];let b=[255,0,180,255];let c=[5,25,55,255];
        assert_eq!(blend_frame(&a,&b,0),a);assert_eq!(blend_frame(&a,&b,255),b);
        let frame=blend_frame(&a,&b,127);assert_eq!(frame,[127,128,134,255]);
        assert_eq!(blend_frame(&frame,&c,0),frame);
        assert_eq!(blend_frame(&frame,&c,255),c);
    }
}

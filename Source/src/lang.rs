//! Translation catalog: ui.tsv fields in the documented order.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind { Ready, Official, Regional, Planned }
pub struct Lang {pub code:&'static str,pub name:&'static str,pub ui:&'static str,pub kind:Kind}
pub const LANGS:&[Lang]=&[
 Lang{code:"ru",name:"Русский",ui:"ru",kind:Kind::Ready},
 Lang{code:"en",name:"English",ui:"en",kind:Kind::Official},
 Lang{code:"de",name:"Deutsch",ui:"de",kind:Kind::Official},
 Lang{code:"fr",name:"Français",ui:"fr",kind:Kind::Official},
 Lang{code:"es-ES",name:"Español (España)",ui:"es",kind:Kind::Official},
 Lang{code:"es-419",name:"Español (Latinoamérica)",ui:"es",kind:Kind::Planned},
 Lang{code:"pt-BR",name:"Português (Brasil)",ui:"pt",kind:Kind::Official},
 Lang{code:"pt-PT",name:"Português (Portugal)",ui:"pt",kind:Kind::Planned},
 Lang{code:"pl",name:"Polski",ui:"pl",kind:Kind::Planned},
 Lang{code:"it",name:"Italiano",ui:"it",kind:Kind::Planned},
 Lang{code:"tr",name:"Türkçe",ui:"tr",kind:Kind::Planned},
 Lang{code:"uk",name:"Українська",ui:"uk",kind:Kind::Planned},
 Lang{code:"ja",name:"日本語",ui:"ja",kind:Kind::Regional},
 Lang{code:"ko",name:"한국어",ui:"ko",kind:Kind::Regional},
 Lang{code:"zh-Hans",name:"简体中文",ui:"zh-Hans",kind:Kind::Regional},
 Lang{code:"zh-Hant",name:"繁體中文",ui:"zh-Hant",kind:Kind::Regional},
 Lang{code:"th",name:"ไทย",ui:"th",kind:Kind::Regional},
 Lang{code:"id",name:"Bahasa Indonesia",ui:"id",kind:Kind::Regional},
 Lang{code:"vi",name:"Tiếng Việt",ui:"vi",kind:Kind::Planned},
 Lang{code:"ar",name:"العربية",ui:"ar",kind:Kind::Planned},
 Lang{code:"cs",name:"Čeština",ui:"cs",kind:Kind::Planned},
 Lang{code:"nl",name:"Nederlands",ui:"nl",kind:Kind::Planned},
];
// The patch menu is intentionally separate from the launcher UI catalog.
// Existing official/region languages do not require a fan patch.
const PATCH_CODES:&[&str]=&["ru","uk","pl","cs","it","tr","nl","vi","ar"];
pub fn patch_indices()->impl Iterator<Item=usize>{
 PATCH_CODES.iter().filter_map(|code|LANGS.iter().position(|l|l.code==*code))
}
pub fn patch_from_row(row:usize)->Option<usize>{patch_indices().nth(row)}
pub fn patch_row(index:usize)->usize{patch_indices().position(|i|i==index).unwrap_or(0)}
pub fn patch_from_saved(code:&str)->usize{patch_indices().find(|&i|LANGS[i].code==code).unwrap_or(0)}
pub fn tr(lang:usize,key:usize)->&'static str {
 let code=LANGS.get(lang).unwrap_or(&LANGS[0]).ui;
 include_str!("../assets/ui.tsv").lines().find_map(|s|{let mut fields=s.split('|');(fields.next()==Some(code)).then(||fields.nth(key).unwrap_or(""))}).unwrap_or("")
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn patch_menu_is_only_fan_translations(){let list:Vec<_>=patch_indices().collect();assert_eq!(list.len(),9);assert_eq!(list[0],0);for (row,i) in list.into_iter().enumerate(){assert!(matches!(LANGS[i].kind,Kind::Ready|Kind::Planned));assert_eq!(patch_from_row(row),Some(i));assert_eq!(patch_row(i),row);assert_eq!(patch_from_saved(LANGS[i].code),i);}for code in ["en","de","fr","es-ES","es-419","pt-BR","pt-PT","zh-Hans","ja","ko"]{assert_eq!(patch_from_saved(code),0);}assert_eq!(patch_from_row(9),None);}
 #[test]fn experimental_ps_confirmation_is_localized(){for l in 0..LANGS.len(){assert!(tr(l,62).contains("PSO2: New Genesis"));assert!(!tr(l,62).is_empty());assert_ne!(tr(l,59),tr(l,62));assert_ne!(tr(l,60),tr(l,62));}}
 #[test]fn all_languages_have_all_strings(){for l in 0..LANGS.len(){for k in 0..63{assert!(!tr(l,k).is_empty(),"{} {k}",LANGS[l].code)}}
 assert_eq!(LANGS.iter().filter(|l|l.kind==Kind::Ready).count(),1);}
}

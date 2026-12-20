//! Non-English locale tables. Unspecified keys fall back to English via the macro.

macro_rules! translations {
    (fn $name:ident { $($key:pat => $value:expr,)* }) => {
        #[allow(unreachable_patterns)]
        pub(in crate::i18n) fn $name(key: L10nKey) -> &'static str {
            match key {
                $($key => $value,)*
                _ => $crate::i18n::en::t_en(key),
            }
        }
    };
}
pub(crate) use translations;

mod bg;
mod cs;
mod da;
mod de;
mod el;
mod es;
mod et;
mod fi;
mod fr;
mod gl;
mod hr;
mod hu;
mod id;
mod it;
mod lt;
mod lv;
mod ms;
mod nb;
mod nl;
mod pl;
mod pt;
mod pt_br;
mod ro;
mod ru;
mod sk;
mod sl;
mod sv;
mod tr;
mod uk;

pub(super) use bg::t_bg;
pub(super) use cs::t_cs;
pub(super) use da::t_da;
pub(super) use de::t_de;
pub(super) use el::t_el;
pub(super) use es::t_es;
pub(super) use et::t_et;
pub(super) use fi::t_fi;
pub(super) use fr::t_fr;
pub(super) use gl::t_gl;
pub(super) use hr::t_hr;
pub(super) use hu::t_hu;
pub(super) use id::t_id;
pub(super) use it::t_it;
pub(super) use lt::t_lt;
pub(super) use lv::t_lv;
pub(super) use ms::t_ms;
pub(super) use nb::t_nb;
pub(super) use nl::t_nl;
pub(super) use pl::t_pl;
pub(super) use pt::t_pt;
pub(super) use pt_br::t_pt_br;
pub(super) use ro::t_ro;
pub(super) use ru::t_ru;
pub(super) use sk::t_sk;
pub(super) use sl::t_sl;
pub(super) use sv::t_sv;
pub(super) use tr::t_tr;
pub(super) use uk::t_uk;

//! The on-disk cache: record mirrors ([`mod@format`]), module-local pools
//! ([`pools`]), module files ([`module`]) and the pinned index ([`index`]).

pub mod format;
pub mod index;
pub mod module;
pub mod pools;

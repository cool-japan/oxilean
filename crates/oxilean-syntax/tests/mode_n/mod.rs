//! **The mode-N corpus gates** (wave W11; test code): summaries made from the grammar dump's
//! records ([`dump_summaries`]) and the pass over the state after every gold header
//! ([`headers`], gate G-B1), the module graph from the headers read in mode N ([`graph`], gate
//! G-GRAPH).
//!
//! The library parts they drive are `oxilean_syntax::frontend` ([`oxilean_syntax::frontend::
//! layered::Layered`], [`oxilean_syntax::frontend::header::HeaderState`],
//! [`oxilean_syntax::frontend::cache::HeaderStateCache`]); everything that reads files is here.

#![allow(dead_code)]

pub mod corpus;
pub mod dump_summaries;
pub mod graph;
pub mod headers;
pub mod init_answers;

//! **The planted faults of the native family `toml`** (gate G-ORC of the W10 native design,
//! decision N2.6): each fault is an `EngineFault::Native { family: "toml", fault }` id that the
//! family's module switches on under the feature `instrument-faults`, with the oracle cases it
//! must break written before it is run.
//!
//! A placeholder written by W10 step S0a1 (the `[[test]]` entry with
//! `required-features = ["instrument-faults"]` is in `Cargo.toml`, so no track edits it); the
//! fault switch comes with step S0b and the track of the family fills this file.

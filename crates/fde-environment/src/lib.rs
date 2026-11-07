//! Optional, deterministic adapters for semantic world observations.
//! This crate does not infer terrain, stocks, or native game effects.
pub mod fake_adapter;
pub mod laboratory;
pub mod local_map;
pub mod local_positions;
pub mod semantic_graph;

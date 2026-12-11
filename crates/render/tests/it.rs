#[path = "atlas_loads.rs"]
mod atlas_loads;
#[path = "graph.rs"]
mod graph;
#[path = "graph_lit.rs"]
mod graph_lit;
#[path = "graph_water.rs"]
mod graph_water;
#[path = "grid_phase.rs"]
mod grid_phase;
#[path = "ground_sets_static.rs"]
mod ground_sets_static;
#[path = "march_scale.rs"]
mod march_scale;
#[path = "shader_scan.rs"]
mod shader_scan;
// BUILD-093: the shader statistics example's tier A tests (its `main` and the driver-only paths are unused here).
#[allow(dead_code)]
#[path = "../examples/shader_stats.rs"]
mod shader_stats;
#[path = "ui_graph.rs"]
mod ui_graph;

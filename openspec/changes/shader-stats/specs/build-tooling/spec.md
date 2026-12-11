## ADDED Requirements

### Requirement: BUILD-093 The shader statistics command reports the driver's counts per stage of a WGSL entry point
`cargo xtask shader-stats [--vertex NAME] [--fragment NAME[,NAME]...] [--format F] [--adapter TEXT] [--constant NAME=VALUE]... [--raw] FILE.wgsl...` SHALL run the `planet-render` example `shader_stats` (ash and naga stay render's, ADR 0004), which SHALL compile each file's entry points with naga to SPIR-V with the options wgpu-hal passes on Vulkan, create a pipeline per fragment entry point (with the vertex entry point) and per compute entry point on a Vulkan device with `VK_KHR_pipeline_executable_properties`, and print per stage the driver's register count, local memory, stack and binary size; it draws and times nothing. `test-render` and `editor` SHALL write the terrain's composed WGSL modules into DIR with `--shader-dump DIR`, and only then.

Verify: A
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 S4; IDs), owner 2026-12-11 (the WGSL toolchain note), ADR 0142
Detail:
- the SPIR-V options are wgpu-hal 30's for a Vulkan 1.3 device of a release build: SPIR-V 1.6, `LABEL_VARYINGS` and `FORCE_POINT_SIZE`, loop bounding on, the overrides processed per entry point, index bounds checks `Restrict`, buffer and image-load checks `Unchecked` where the device has `robustBufferAccess2` and robust image access, else `Restrict`; the device is opened with the robustness features wgpu-hal enables;
- each fragment entry point is paired with the module's vertex stage and a pipeline layout holding every resource the module declares (as the renderer's bind group layouts do), since register allocation can depend on the interface (lead, 2026-12-11); the Vulkan bindings and naga's binding map are wgpu-hal's renumbering (each group's WGSL bindings, in ascending order, become 0, 1, 2 ...); the vertex inputs are one interleaved buffer by location, a float colour output takes `--format` (default `rgba16float`) and an integer output RGBA32 of its kind; a depth attachment is bound;
- `--constant NAME=VALUE` sets a pipeline override constant as wgpu's `PipelineCompilationOptions::constants` does (`true` is 1, `false` 0), and the output names them; the renderer's material pipelines set `SURFACE_MATERIAL` to 1, without which the surface material function is dead code;
- the vertex entry point is `--vertex`, else the file's only one; several without `--vertex` is an error naming them; an unknown entry point is an error naming it;
- the device is the first Vulkan 1.3 device with the extension, a discrete GPU first; `--adapter` picks by part of the name; none is an error listing every device and what it lacks;
- for every row to be reproducible the output prints the adapter, vendor, driver version, naga version and the bounds-check policies, and per file its FNV-1a 64 source hash (the dump's file-name hash); then one line per stage with `registers`, `local B`, `stack B` and `binary B` (a missing statistic is `-`); each file after the first shows its change against the first file's same entry point and stage; `--raw` prints every statistic as the driver names it;
- caveats, stated in the output on NVIDIA: (1) "Local Memory Size" is decoded from the lower 32 bits of the driver's value (driver 621.01 puts the constant 16 in the upper half: 0, 768 and 1,024 bytes read for 0, 48 and 64 indexed `vec4`); (2) local memory counts register spills and indexed arrays together; (3) the driver reports no instruction count and no ISA, so binary size is the only size measure;
- the counts are one driver's; specs cite them only as examples (no occupancy threshold as a rule);
- the dump writes `<label>-<fnv64 of the source>.wgsl` per new source of the modules `terrain-compact`, `terrain-compact-lit` and `terrain-compact-lit-atmosphere` and a line `<label> <file> <bytes>` to `index.txt`; a write error is printed, never raised; `generate` refuses the option.

#### Scenario: A file with two fragment entry points
- **WHEN** the command runs on a file with one vertex and two fragment entry points
- **THEN** it prints the adapter line and four stage lines (VS and FS of each pipeline) with registers and local memory

#### Scenario: Before and after
- **WHEN** the command runs on the dump of main's terrain module and a changed copy
- **THEN** the second file's lines show the change of each count against the first's

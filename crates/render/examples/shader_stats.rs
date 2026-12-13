//! BUILD-093: the shader statistics tool, run by `cargo xtask shader-stats` (a render example, so ash and naga stay render's: ADR 0004). It compiles WGSL the way wgpu does on Vulkan (naga to SPIR-V with wgpu-hal's options) and asks the driver,
//! through `VK_KHR_pipeline_executable_properties`, what it made of each stage: registers, local memory, stack and binary size (ADR 0142).
//! No frame is drawn and nothing is timed: REND-077's timing stays the verdict on a change, these counts say why.
use ash::vk;
use naga::back::spv;
use std::ffi::CStr;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

pub type Res<T = ()> = Result<T, String>;

const USAGE: &str = "shader-stats [--vertex NAME] [--fragment NAME[,NAME]...] [--format F] [--adapter TEXT] [--constant NAME=VALUE]... [--raw] FILE.wgsl...";

/// The colour format of a float fragment output (`--format`), Vulkan's name in lower case.
const FORMATS: [(&str, vk::Format); 4] = [
    ("rgba16float", vk::Format::R16G16B16A16_SFLOAT),
    ("rgba8unorm", vk::Format::R8G8B8A8_UNORM),
    ("rgba32float", vk::Format::R32G32B32A32_SFLOAT),
    ("bgra8unorm", vk::Format::B8G8R8A8_UNORM),
];

#[derive(Debug, Default)]
struct Args {
    files: Vec<PathBuf>,
    vertex: Option<String>,
    fragments: Vec<String>,
    format: Option<vk::Format>,
    adapter: Option<String>,
    raw: bool,
    constants: Vec<(String, f64)>,
}

fn parse(args: &[String]) -> Res<Args> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(x) = it.next() {
        let mut value = |what: &str| it.next().cloned().ok_or_else(|| format!("{x} needs {what}; usage: {USAGE}"));
        match x.as_str() {
            "--vertex" => a.vertex = Some(value("an entry point name")?),
            "--fragment" => a.fragments.extend(value("entry point names")?.split(',').map(str::to_string)),
            "--format" => {
                let f = value("a format")?;
                a.format =
                    Some(FORMATS.iter().find(|(n, _)| *n == f).map(|(_, v)| *v).ok_or_else(|| {
                        format!("--format {f}: one of {}", FORMATS.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", "))
                    })?);
            }
            "--adapter" => a.adapter = Some(value("part of an adapter name")?),
            "--raw" => a.raw = true,
            "--constant" => {
                let c = value("NAME=VALUE")?;
                let (n, v) = c.split_once('=').ok_or_else(|| format!("--constant {c}: NAME=VALUE"))?;
                let v = match v {
                    "true" => 1.0,
                    "false" => 0.0,
                    v => v.parse::<f64>().map_err(|e| format!("--constant {c}: {e}"))?,
                };
                a.constants.push((n.to_string(), v));
            }
            f if f.starts_with("--") => return Err(format!("unknown option {f}; usage: {USAGE}")),
            f => a.files.push(PathBuf::from(f)),
        }
    }
    if a.files.is_empty() {
        return Err(format!("no WGSL file; usage: {USAGE}"));
    }
    Ok(a)
}

/// What the device has enabled that changes wgpu's SPIR-V (wgpu-hal 30's `naga_options`): the robustness features pick the bounds-check policies.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Robustness {
    pub buffer_access2: bool,
    pub image_access: bool,
}

/// wgpu-hal 30's SPIR-V options for a Vulkan 1.3 device of a release build (no `DEBUG` instance flag, not Qualcomm), with the features the
/// renderer requests (none that adds a SPIR-V capability) and the runtime checks of `create_shader_module` (all on).
pub fn spv_options(r: Robustness) -> spv::Options<'static> {
    let caps = [
        spv::Capability::Shader,
        spv::Capability::Matrix,
        spv::Capability::Sampled1D,
        spv::Capability::Image1D,
        spv::Capability::ImageQuery,
        spv::Capability::DerivativeControl,
        spv::Capability::StorageImageExtendedFormats,
        spv::Capability::SampledCubeArray,
        spv::Capability::SampleRateShading,
    ];
    let policy =
        |unchecked: bool| if unchecked { naga::proc::BoundsCheckPolicy::Unchecked } else { naga::proc::BoundsCheckPolicy::Restrict };
    spv::Options {
        lang_version: (1, 6),
        flags: spv::WriterFlags::LABEL_VARYINGS | spv::WriterFlags::FORCE_POINT_SIZE,
        capabilities: Some(caps.into_iter().collect()),
        bounds_check_policies: naga::proc::BoundsCheckPolicies {
            index: naga::proc::BoundsCheckPolicy::Restrict,
            buffer: policy(r.buffer_access2),
            image_load: policy(r.image_access),
            binding_array: naga::proc::BoundsCheckPolicy::Unchecked,
        },
        zero_initialize_workgroup_memory: spv::ZeroInitializeWorkgroupMemoryMode::Native,
        force_loop_bounding: true,
        ray_query_initialization_tracking: true,
        use_storage_input_output_16: false,
        fake_missing_bindings: false,
        ..Default::default()
    }
}

/// A pipeline stage's statistics as the driver names them: `(executable name, [(statistic, value)])`.
pub type Executable = (String, Vec<(String, Value)>);
/// A vertex attribute: `(location, format, offset)`.
pub type VertexAttr = (u32, vk::Format, u32);
/// A resource the pipeline layout must hold: `(group, binding, descriptor type, count)`.
pub type LayoutBinding = (u32, u32, vk::DescriptorType, u32);

/// The pipeline layout's descriptor bindings: every resource the module declares, sorted by group and binding, as the renderer's bind group
/// layouts declare one binding per resource of the module (the lead, 2026-12-11: the real interface, since register allocation can depend on it).
/// wgpu-hal's renumbering of a layout (`create_bind_group_layout`): in each group the WGSL bindings, in order, become Vulkan bindings 0, 1, 2 ...;
/// returns naga's binding map and the layout with the Vulkan numbers.
pub fn vulkan_bindings(b: &[LayoutBinding]) -> (spv::BindingMap, Vec<LayoutBinding>) {
    let mut map = spv::BindingMap::default();
    let mut out = Vec::new();
    let mut next = std::collections::BTreeMap::<u32, u32>::new();
    for &(group, binding, ty, count) in b {
        let n = next.entry(group).or_insert(0);
        map.insert(
            naga::ResourceBinding { group, binding },
            spv::BindingInfo { descriptor_set: group, binding: *n, binding_array_size: (count > 1).then_some(count) },
        );
        out.push((group, *n, ty, count));
        *n += 1;
    }
    (map, out)
}

pub fn bindings(module: &naga::Module) -> Res<Vec<LayoutBinding>> {
    let mut out = Vec::new();
    for (_, g) in module.global_variables.iter() {
        let Some(rb) = &g.binding else { continue };
        let name = g.name.as_deref().unwrap_or("?");
        let (inner, count) = match &module.types[g.ty].inner {
            naga::TypeInner::BindingArray { base, size } => match size {
                naga::ArraySize::Constant(n) => (&module.types[*base].inner, n.get()),
                _ => return Err(format!("{name}: a binding array without a constant size is not supported")),
            },
            t => (t, 1),
        };
        let ty = match g.space {
            naga::AddressSpace::Uniform => vk::DescriptorType::UNIFORM_BUFFER,
            naga::AddressSpace::Storage { .. } => vk::DescriptorType::STORAGE_BUFFER,
            naga::AddressSpace::Handle => match inner {
                naga::TypeInner::Sampler { .. } => vk::DescriptorType::SAMPLER,
                naga::TypeInner::Image { class: naga::ImageClass::Sampled { .. } | naga::ImageClass::Depth { .. }, .. } => {
                    vk::DescriptorType::SAMPLED_IMAGE
                }
                naga::TypeInner::Image { class: naga::ImageClass::Storage { .. }, .. } => vk::DescriptorType::STORAGE_IMAGE,
                t => return Err(format!("{name}: the resource type {t:?} is not supported")),
            },
            s => return Err(format!("{name}: the address space {s:?} is not supported")),
        };
        out.push((rb.group, rb.binding, ty, count));
    }
    out.sort_by_key(|b| (b.0, b.1));
    Ok(out)
}

/// The vertex format of a location's type (one buffer, the attributes packed in order): `(format, bytes)`.
fn vertex_format(inner: &naga::TypeInner) -> Res<(vk::Format, u32)> {
    use naga::{ScalarKind as K, TypeInner as T, VectorSize as V};
    let (kind, width, n) = match inner {
        T::Scalar(s) => (s.kind, s.width, 1),
        T::Vector { size, scalar } => (
            scalar.kind,
            scalar.width,
            match size {
                V::Bi => 2,
                V::Tri => 3,
                V::Quad => 4,
            },
        ),
        t => return Err(format!("a vertex input of type {t:?} is not supported")),
    };
    if width != 4 {
        return Err(format!("a {width}-byte vertex input is not supported"));
    }
    let f = match (kind, n) {
        (K::Float, 1) => vk::Format::R32_SFLOAT,
        (K::Float, 2) => vk::Format::R32G32_SFLOAT,
        (K::Float, 3) => vk::Format::R32G32B32_SFLOAT,
        (K::Float, _) => vk::Format::R32G32B32A32_SFLOAT,
        (K::Uint, 1) => vk::Format::R32_UINT,
        (K::Uint, 2) => vk::Format::R32G32_UINT,
        (K::Uint, 3) => vk::Format::R32G32B32_UINT,
        (K::Uint, _) => vk::Format::R32G32B32A32_UINT,
        (K::Sint, 1) => vk::Format::R32_SINT,
        (K::Sint, 2) => vk::Format::R32G32_SINT,
        (K::Sint, 3) => vk::Format::R32G32B32_SINT,
        (K::Sint, _) => vk::Format::R32G32B32A32_SINT,
        (k, _) => return Err(format!("a vertex input of kind {k:?} is not supported")),
    };
    Ok((f, 4 * n))
}

/// The `(location, type)` pairs of a list of bindings and types: a struct's members with a location, or the value itself.
fn locations<'a>(
    module: &'a naga::Module,
    ty: naga::Handle<naga::Type>,
    binding: Option<&naga::Binding>,
) -> Vec<(u32, &'a naga::TypeInner)> {
    match (&module.types[ty].inner, binding) {
        (naga::TypeInner::Struct { members, .. }, None) => members
            .iter()
            .filter_map(|m| match m.binding {
                Some(naga::Binding::Location { location, .. }) => Some((location, &module.types[m.ty].inner)),
                _ => None,
            })
            .collect(),
        (t, Some(naga::Binding::Location { location, .. })) => vec![(*location, t)],
        _ => Vec::new(),
    }
}

/// The vertex entry point's inputs as one interleaved buffer: `(location, format, offset)` and the stride.
pub fn vertex_inputs(module: &naga::Module, ep: usize) -> Res<(Vec<VertexAttr>, u32)> {
    let f = &module.entry_points[ep].function;
    let mut locs: Vec<(u32, &naga::TypeInner)> = f.arguments.iter().flat_map(|a| locations(module, a.ty, a.binding.as_ref())).collect();
    locs.sort_by_key(|l| l.0);
    let mut offset = 0;
    let mut out = Vec::new();
    for (location, t) in locs {
        let (format, bytes) = vertex_format(t)?;
        out.push((location, format, offset));
        offset += bytes;
    }
    Ok((out, offset))
}

/// The fragment entry point's colour targets by location (`UNDEFINED` in a gap): a float output takes `float`, an integer one RGBA32 of its kind.
pub fn fragment_targets(module: &naga::Module, ep: usize, float: vk::Format) -> Vec<vk::Format> {
    let Some(r) = &module.entry_points[ep].function.result else { return Vec::new() };
    let locs = locations(module, r.ty, r.binding.as_ref());
    let n = locs.iter().map(|l| l.0 + 1).max().unwrap_or(0) as usize;
    let mut out = vec![vk::Format::UNDEFINED; n];
    for (location, t) in locs {
        let kind = match t {
            naga::TypeInner::Scalar(s) => s.kind,
            naga::TypeInner::Vector { scalar, .. } => scalar.kind,
            _ => naga::ScalarKind::Float,
        };
        out[location as usize] = match kind {
            naga::ScalarKind::Uint => vk::Format::R32G32B32A32_UINT,
            naga::ScalarKind::Sint => vk::Format::R32G32B32A32_SINT,
            _ => float,
        };
    }
    out
}

/// A statistic as the driver gave it.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Uint(u64),
    Float(f64),
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Bool(b) => write!(f, "{b}"),
            Value::Int(v) => write!(f, "{v}"),
            Value::Uint(v) => write!(f, "{v}"),
            Value::Float(v) => write!(f, "{v}"),
        }
    }
}

/// The NVIDIA vendor id.
pub const NVIDIA: u32 = 0x10de;

/// A statistic's value in bytes or registers for the table. NVIDIA's driver (621.01 on Rasierklinge) puts a constant in the upper 32 bits of
/// "Local Memory Size" (16; the probe of 2026-12-11 read 0, 768 and 1024 bytes in the lower half for 0, 48 and 64 vec4 of indexed array), so
/// on NVIDIA that statistic is read from its lower 32 bits.
pub fn decode(vendor: u32, name: &str, v: &Value) -> Option<u64> {
    let x = match v {
        Value::Uint(x) => *x,
        Value::Int(x) if *x >= 0 => *x as u64,
        Value::Float(x) if *x >= 0.0 => *x as u64,
        _ => return None,
    };
    Some(if vendor == NVIDIA && name == "Local Memory Size" { x & 0xffff_ffff } else { x })
}

/// The table's columns: the statistic names of NVIDIA's driver (other drivers name theirs differently; `--raw` prints every one).
pub const COLUMNS: [(&str, &str); 4] =
    [("Register Count", "registers"), ("Local Memory Size", "local B"), ("Stack Size", "stack B"), ("Binary Size", "binary B")];

/// One stage of one pipeline: `(file, entry point, stage, statistics)`.
#[derive(Clone, Debug)]
pub struct Row {
    pub file: String,
    pub entry: String,
    pub stage: String,
    pub stats: Vec<(String, Value)>,
}

/// The table: one line per stage with the four columns, and for each file after the first the change against the first file's same entry and stage.
pub fn table(vendor: u32, rows: &[Row]) -> String {
    let mut s = String::new();
    let _ = write!(s, "{:<44} {:<28} {:<6}", "file", "entry point", "stage");
    for (_, c) in COLUMNS {
        let _ = write!(s, " {c:>12}");
    }
    s.push('\n');
    let get = |r: &Row, name: &str| r.stats.iter().find(|(n, _)| n == name).and_then(|(n, v)| decode(vendor, n, v));
    let first = rows.first().map(|r| r.file.clone());
    for r in rows {
        let base = rows
            .iter()
            .find(|b| Some(&b.file) == first.as_ref() && b.entry == r.entry && b.stage == r.stage && Some(&r.file) != first.as_ref());
        let _ = write!(s, "{:<44} {:<28} {:<6}", r.file, r.entry, r.stage);
        for (name, _) in COLUMNS {
            let cell = match (get(r, name), base.and_then(|b| get(b, name))) {
                (Some(v), Some(b)) if v != b => format!("{v} ({:+})", v as i64 - b as i64),
                (Some(v), _) => v.to_string(),
                (None, _) => "-".into(),
            };
            let _ = write!(s, " {cell:>12}");
        }
        s.push('\n');
    }
    s
}

fn cstr(b: &[std::ffi::c_char]) -> String {
    CStr::from_bytes_until_nul(unsafe { std::slice::from_raw_parts(b.as_ptr().cast(), b.len()) })
        .map(|c| c.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// FNV-1a 64 of a source, as the renderer's shader dump names its files (`<label>-<hash>.wgsl`).
pub fn source_hash(source: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in source.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// A WGSL file parsed and validated as wgpu validates it, with its source hash.
fn load(path: &Path) -> Res<(naga::Module, naga::valid::ModuleInfo, u64)> {
    let src = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let module = naga::front::wgsl::parse_str(&src).map_err(|e| format!("{}: {}", path.display(), e.emit_to_string(&src)))?;
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .map_err(|e| format!("{}: {}", path.display(), e.emit_to_string(&src)))?;
    Ok((module, info, source_hash(&src)))
}

/// One stage's SPIR-V as wgpu-hal 30 makes it: overrides processed for the entry point, then written for it alone.
pub fn stage_spirv(
    module: &naga::Module,
    info: &naga::valid::ModuleInfo,
    ep: usize,
    options: &spv::Options,
    overrides: &[(String, f64)],
) -> Res<Vec<u32>> {
    let e = &module.entry_points[ep];
    let mut constants: naga::back::PipelineConstants = Default::default();
    for (n, v) in overrides {
        constants.insert(n.clone(), *v);
    }
    let (m, i) = naga::back::pipeline_constants::process_overrides(module, info, Some((e.stage, e.name.as_str())), &constants)
        .map_err(|err| format!("{}: overrides: {err}", e.name))?;
    let po = spv::PipelineOptions { entry_point: e.name.clone(), shader_stage: e.stage };
    spv::write_vec(&m, &i, options, Some(&po)).map_err(|err| format!("{}: SPIR-V: {err}", e.name))
}

struct Gpu {
    _entry: ash::Entry,
    inst: ash::Instance,
    dev: ash::Device,
    pep: ash::khr::pipeline_executable_properties::Device,
    vendor: u32,
    robust: Robustness,
    header: String,
    /// The pipeline's override constants (`--constant`), as wgpu's `PipelineCompilationOptions::constants`.
    constants: Vec<(String, f64)>,
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            self.dev.destroy_device(None);
            self.inst.destroy_instance(None);
        }
    }
}

/// The first Vulkan 1.3 device with `VK_KHR_pipeline_executable_properties` (a discrete GPU first; `--adapter` picks by name), opened with the
/// robustness features wgpu-hal enables.
fn open(adapter: Option<&str>) -> Res<Gpu> {
    unsafe {
        let entry = ash::Entry::load().map_err(|e| format!("no Vulkan loader: {e}"))?;
        let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_3);
        let inst =
            entry.create_instance(&vk::InstanceCreateInfo::default().application_info(&app), None).map_err(|e| format!("instance: {e}"))?;
        let mut seen = Vec::new();
        let mut cands = Vec::new();
        for pd in inst.enumerate_physical_devices().map_err(|e| format!("devices: {e}"))? {
            let p = inst.get_physical_device_properties(pd);
            let name = cstr(&p.device_name);
            let exts: Vec<String> =
                inst.enumerate_device_extension_properties(pd).unwrap_or_default().iter().map(|e| cstr(&e.extension_name)).collect();
            let has = |n: &CStr| exts.iter().any(|e| e.as_str() == n.to_string_lossy());
            let ok = p.api_version >= vk::API_VERSION_1_3 && has(ash::khr::pipeline_executable_properties::NAME);
            seen.push(format!(
                "{name} (Vulkan {}.{}{})",
                vk::api_version_major(p.api_version),
                vk::api_version_minor(p.api_version),
                if ok { "" } else { ", no 1.3 or no VK_KHR_pipeline_executable_properties" }
            ));
            if ok && adapter.is_none_or(|a| name.to_lowercase().contains(&a.to_lowercase())) {
                cands.push((p.device_type != vk::PhysicalDeviceType::DISCRETE_GPU, pd, p, name, has(ash::ext::robustness2::NAME)));
            }
        }
        cands.sort_by_key(|c| c.0);
        let Some((_, pd, p, name, r2)) = cands.into_iter().next() else {
            inst.destroy_instance(None);
            return Err(format!("no Vulkan device can report pipeline statistics: {}", seen.join("; ")));
        };
        let mut f_r2 = vk::PhysicalDeviceRobustness2FeaturesEXT::default();
        let mut f13 = vk::PhysicalDeviceVulkan13Features::default();
        let mut f2 = vk::PhysicalDeviceFeatures2::default().push_next(&mut f13);
        if r2 {
            f2 = f2.push_next(&mut f_r2);
        }
        inst.get_physical_device_features2(pd, &mut f2);
        let core = f2.features;
        let robust = Robustness {
            buffer_access2: r2 && f_r2.robust_buffer_access2 == vk::TRUE,
            image_access: (r2 && f_r2.robust_image_access2 == vk::TRUE) || f13.robust_image_access == vk::TRUE,
        };
        let qf = inst
            .get_physical_device_queue_family_properties(pd)
            .iter()
            .position(|q| q.queue_flags.contains(vk::QueueFlags::GRAPHICS))
            .ok_or("no graphics queue")? as u32;
        let mut exts = vec![ash::khr::pipeline_executable_properties::NAME.as_ptr()];
        if r2 {
            exts.push(ash::ext::robustness2::NAME.as_ptr());
        }
        let core_on = vk::PhysicalDeviceFeatures::default().robust_buffer_access(core.robust_buffer_access == vk::TRUE);
        let mut pef = vk::PhysicalDevicePipelineExecutablePropertiesFeaturesKHR::default().pipeline_executable_info(true);
        let mut on13 =
            vk::PhysicalDeviceVulkan13Features::default().dynamic_rendering(true).robust_image_access(f13.robust_image_access == vk::TRUE);
        let mut on_r2 = vk::PhysicalDeviceRobustness2FeaturesEXT::default()
            .robust_buffer_access2(robust.buffer_access2)
            .robust_image_access2(r2 && f_r2.robust_image_access2 == vk::TRUE);
        let qp = [1.0f32];
        let qci = [vk::DeviceQueueCreateInfo::default().queue_family_index(qf).queue_priorities(&qp)];
        let mut dci = vk::DeviceCreateInfo::default()
            .queue_create_infos(&qci)
            .enabled_extension_names(&exts)
            .enabled_features(&core_on)
            .push_next(&mut pef)
            .push_next(&mut on13);
        if r2 {
            dci = dci.push_next(&mut on_r2);
        }
        let dev = inst.create_device(pd, &dci, None).map_err(|e| format!("{name}: device: {e}"))?;
        let pep = ash::khr::pipeline_executable_properties::Device::new(&inst, &dev);
        let driver = if p.vendor_id == NVIDIA {
            let v = p.driver_version;
            format!("{}.{:02}", v >> 22, (v >> 14) & 0xff)
        } else {
            format!("{:#x}", p.driver_version)
        };
        let header = format!(
            "adapter: {name} (vendor {:#06x}, driver {driver}, Vulkan {}.{}.{}); naga 30.0.1 SPIR-V 1.6 as wgpu-hal 30 (bounds: index restrict, buffer {}, image {}); counts are this driver's, examples only",
            p.vendor_id,
            vk::api_version_major(p.api_version),
            vk::api_version_minor(p.api_version),
            vk::api_version_patch(p.api_version),
            if robust.buffer_access2 { "unchecked (robustBufferAccess2)" } else { "restrict" },
            if robust.image_access { "unchecked (robustImageAccess)" } else { "restrict" },
        );
        Ok(Gpu { _entry: entry, inst, dev, pep, vendor: p.vendor_id, robust, header, constants: Vec::new() })
    }
}

impl Gpu {
    fn layout(&self, b: &[LayoutBinding], stages: vk::ShaderStageFlags) -> Res<(vk::PipelineLayout, Vec<vk::DescriptorSetLayout>)> {
        let groups = b.iter().map(|x| x.0 + 1).max().unwrap_or(0);
        let mut sets = Vec::new();
        unsafe {
            for g in 0..groups {
                let lb: Vec<vk::DescriptorSetLayoutBinding> = b
                    .iter()
                    .filter(|x| x.0 == g)
                    .map(|x| {
                        vk::DescriptorSetLayoutBinding::default()
                            .binding(x.1)
                            .descriptor_type(x.2)
                            .descriptor_count(x.3)
                            .stage_flags(stages)
                    })
                    .collect();
                sets.push(
                    self.dev
                        .create_descriptor_set_layout(&vk::DescriptorSetLayoutCreateInfo::default().bindings(&lb), None)
                        .map_err(|e| format!("set layout {g}: {e}"))?,
                );
            }
            let layout = self
                .dev
                .create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&sets), None)
                .map_err(|e| format!("pipeline layout: {e}"))?;
            Ok((layout, sets))
        }
    }

    fn module(&self, words: &[u32]) -> Res<vk::ShaderModule> {
        unsafe {
            self.dev
                .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(words), None)
                .map_err(|e| format!("shader module: {e}"))
        }
    }

    /// Every executable's statistics of `pipeline`: `(stage name, statistics)`.
    fn stats(&self, pipeline: vk::Pipeline) -> Res<Vec<Executable>> {
        let mut out = Vec::new();
        unsafe {
            let execs = self
                .pep
                .get_pipeline_executable_properties(&vk::PipelineInfoKHR::default().pipeline(pipeline))
                .map_err(|e| format!("executables: {e}"))?;
            for (i, e) in execs.iter().enumerate() {
                let info = vk::PipelineExecutableInfoKHR::default().pipeline(pipeline).executable_index(i as u32);
                let stats = self.pep.get_pipeline_executable_statistics(&info).map_err(|e| format!("statistics: {e}"))?;
                let values = stats
                    .iter()
                    .map(|s| {
                        let v = match s.format {
                            vk::PipelineExecutableStatisticFormatKHR::BOOL32 => Value::Bool(s.value.b32 == vk::TRUE),
                            vk::PipelineExecutableStatisticFormatKHR::INT64 => Value::Int(s.value.i64),
                            vk::PipelineExecutableStatisticFormatKHR::FLOAT64 => Value::Float(s.value.f64),
                            _ => Value::Uint(s.value.u64),
                        };
                        (cstr(&s.name), v)
                    })
                    .collect();
                out.push((cstr(&e.name), values));
            }
        }
        Ok(out)
    }

    fn graphics(
        &self,
        module: &naga::Module,
        info: &naga::valid::ModuleInfo,
        vs: usize,
        fs: usize,
        float: vk::Format,
    ) -> Res<Vec<Executable>> {
        let (map, b) = vulkan_bindings(&bindings(module)?);
        let options = spv::Options { binding_map: map, ..spv_options(self.robust) };
        let vwords = stage_spirv(module, info, vs, &options, &self.constants)?;
        let fwords = stage_spirv(module, info, fs, &options, &self.constants)?;
        let (attrs, stride) = vertex_inputs(module, vs)?;
        let targets = fragment_targets(module, fs, float);
        unsafe {
            let (layout, sets) = self.layout(&b, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)?;
            let vm = self.module(&vwords)?;
            let fm = self.module(&fwords)?;
            let vname = std::ffi::CString::new(module.entry_points[vs].name.as_str()).map_err(|e| e.to_string())?;
            let fname = std::ffi::CString::new(module.entry_points[fs].name.as_str()).map_err(|e| e.to_string())?;
            let stages = [
                vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(vm).name(&vname),
                vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::FRAGMENT).module(fm).name(&fname),
            ];
            let vb =
                [vk::VertexInputBindingDescription::default().binding(0).stride(stride.max(4)).input_rate(vk::VertexInputRate::VERTEX)];
            let va: Vec<vk::VertexInputAttributeDescription> = attrs
                .iter()
                .map(|(l, f, o)| vk::VertexInputAttributeDescription::default().location(*l).binding(0).format(*f).offset(*o))
                .collect();
            let vi = if va.is_empty() {
                vk::PipelineVertexInputStateCreateInfo::default()
            } else {
                vk::PipelineVertexInputStateCreateInfo::default().vertex_binding_descriptions(&vb).vertex_attribute_descriptions(&va)
            };
            let ia = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
            let vp = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
            let rs = vk::PipelineRasterizationStateCreateInfo::default().line_width(1.0).cull_mode(vk::CullModeFlags::BACK);
            let ms = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
            let att: Vec<vk::PipelineColorBlendAttachmentState> = targets
                .iter()
                .map(|_| vk::PipelineColorBlendAttachmentState::default().color_write_mask(vk::ColorComponentFlags::RGBA))
                .collect();
            let cb = vk::PipelineColorBlendStateCreateInfo::default().attachments(&att);
            let ds = vk::PipelineDepthStencilStateCreateInfo::default()
                .depth_test_enable(true)
                .depth_write_enable(true)
                .depth_compare_op(vk::CompareOp::GREATER);
            let dyns = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
            let dy = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyns);
            let mut pr = vk::PipelineRenderingCreateInfo::default()
                .color_attachment_formats(&targets)
                .depth_attachment_format(vk::Format::D32_SFLOAT);
            let ci = vk::GraphicsPipelineCreateInfo::default()
                .flags(vk::PipelineCreateFlags::CAPTURE_STATISTICS_KHR)
                .stages(&stages)
                .vertex_input_state(&vi)
                .input_assembly_state(&ia)
                .viewport_state(&vp)
                .rasterization_state(&rs)
                .multisample_state(&ms)
                .color_blend_state(&cb)
                .depth_stencil_state(&ds)
                .dynamic_state(&dy)
                .layout(layout)
                .push_next(&mut pr);
            let made = self.dev.create_graphics_pipelines(vk::PipelineCache::null(), &[ci], None);
            let result = match made {
                Ok(p) => {
                    let s = self.stats(p[0]);
                    self.dev.destroy_pipeline(p[0], None);
                    s
                }
                Err((_, e)) => Err(format!("pipeline: {e}")),
            };
            self.dev.destroy_shader_module(vm, None);
            self.dev.destroy_shader_module(fm, None);
            self.dev.destroy_pipeline_layout(layout, None);
            for s in sets {
                self.dev.destroy_descriptor_set_layout(s, None);
            }
            result
        }
    }

    fn compute(&self, module: &naga::Module, info: &naga::valid::ModuleInfo, cs: usize) -> Res<Vec<Executable>> {
        let (map, b) = vulkan_bindings(&bindings(module)?);
        let words = stage_spirv(module, info, cs, &spv::Options { binding_map: map, ..spv_options(self.robust) }, &self.constants)?;
        unsafe {
            let (layout, sets) = self.layout(&b, vk::ShaderStageFlags::COMPUTE)?;
            let m = self.module(&words)?;
            let name = std::ffi::CString::new(module.entry_points[cs].name.as_str()).map_err(|e| e.to_string())?;
            let stage = vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::COMPUTE).module(m).name(&name);
            let ci =
                vk::ComputePipelineCreateInfo::default().flags(vk::PipelineCreateFlags::CAPTURE_STATISTICS_KHR).stage(stage).layout(layout);
            let result = match self.dev.create_compute_pipelines(vk::PipelineCache::null(), &[ci], None) {
                Ok(p) => {
                    let s = self.stats(p[0]);
                    self.dev.destroy_pipeline(p[0], None);
                    s
                }
                Err((_, e)) => Err(format!("pipeline: {e}")),
            };
            self.dev.destroy_shader_module(m, None);
            self.dev.destroy_pipeline_layout(layout, None);
            for s in sets {
                self.dev.destroy_descriptor_set_layout(s, None);
            }
            result
        }
    }
}

/// The pipelines of one file: each fragment entry point (all, or `--fragment`'s) with the vertex entry point (`--vertex`, else the only one),
/// and each compute entry point.
pub fn plan(module: &naga::Module, vertex: Option<&str>, fragments: &[String]) -> Res<Vec<(Option<usize>, usize)>> {
    let of = |s: naga::ShaderStage| module.entry_points.iter().enumerate().filter(move |(_, e)| e.stage == s);
    let mut out = Vec::new();
    let frags: Vec<usize> =
        of(naga::ShaderStage::Fragment).filter(|(_, e)| fragments.is_empty() || fragments.contains(&e.name)).map(|(i, _)| i).collect();
    for f in fragments {
        if !module.entry_points.iter().any(|e| &e.name == f && e.stage == naga::ShaderStage::Fragment) {
            return Err(format!("--fragment {f}: no such fragment entry point"));
        }
    }
    if !frags.is_empty() {
        let verts: Vec<(usize, &naga::EntryPoint)> = of(naga::ShaderStage::Vertex).collect();
        let vs = match vertex {
            Some(v) => verts
                .iter()
                .find(|(_, e)| e.name == v)
                .map(|(i, _)| *i)
                .ok_or_else(|| format!("--vertex {v}: no such vertex entry point"))?,
            None if verts.len() == 1 => verts[0].0,
            None => {
                return Err(format!(
                    "{} vertex entry points ({}): name one with --vertex",
                    verts.len(),
                    verts.iter().map(|(_, e)| e.name.as_str()).collect::<Vec<_>>().join(", ")
                ))
            }
        };
        out.extend(frags.into_iter().map(|f| (Some(vs), f)));
    }
    if fragments.is_empty() {
        out.extend(of(naga::ShaderStage::Compute).map(|(i, _)| (None, i)));
    }
    Ok(out)
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("shader-stats: {e}");
            std::process::ExitCode::from(1)
        }
    }
}

pub fn run(args: &[String]) -> Res {
    let a = parse(args)?;
    let mut gpu = open(a.adapter.as_deref())?;
    gpu.constants = a.constants.clone();
    println!("{}", gpu.header);
    println!(
        "override constants: {}",
        if a.constants.is_empty() {
            "none (each override at its default)".to_string()
        } else {
            a.constants.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join(", ")
        }
    );
    let mut rows = Vec::new();
    for file in &a.files {
        let (module, info, hash) = load(file)?;
        let label = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        println!("source: {label} fnv64 {hash:016x} ({})", file.display());
        for (vs, ep) in plan(&module, a.vertex.as_deref(), &a.fragments)? {
            let entry = match vs {
                Some(v) => format!("{}+{}", module.entry_points[v].name, module.entry_points[ep].name),
                None => module.entry_points[ep].name.clone(),
            };
            let execs = match vs {
                Some(v) => gpu.graphics(&module, &info, v, ep, a.format.unwrap_or(vk::Format::R16G16B16A16_SFLOAT)),
                None => gpu.compute(&module, &info, ep),
            }
            .map_err(|e| format!("{label} {entry}: {e}"))?;
            for (stage, stats) in execs {
                if a.raw {
                    for (n, v) in &stats {
                        println!("{label} {entry} {stage}: {n} = {v}");
                    }
                }
                rows.push(Row { file: label.clone(), entry: entry.clone(), stage, stats });
            }
        }
    }
    print!("{}", table(gpu.vendor, &rows));
    if gpu.vendor == NVIDIA {
        println!("caveats: (1) local B is the lower 32 bits of the driver's \"Local Memory Size\" (the upper half holds a constant); (2) it counts register spills and indexed arrays together, per thread; (3) this driver reports no instruction count and no ISA.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = r#"
struct G { a: vec4<f32> }
@group(0) @binding(0) var<uniform> g: G;
@group(0) @binding(2) var<storage, read> buf: array<vec4<f32>>;
@group(1) @binding(0) var tex: texture_2d_array<f32>;
@group(1) @binding(1) var samp: sampler;
@group(2) @binding(0) var unused: texture_2d<f32>;
struct VIn { @location(1) b: vec2<u32>, @location(0) a: vec3<f32> }
struct VOut { @builtin(position) p: vec4<f32>, @location(0) c: vec4<f32> }
@vertex fn vs_main(v: VIn, @location(2) k: f32) -> VOut {
    var o: VOut;
    o.p = vec4<f32>(v.a, k) + g.a;
    o.c = buf[v.b.x];
    return o;
}
struct FOut { @location(0) c: vec4<f32>, @location(1) id: vec4<u32> }
@fragment fn fs_main(i: VOut) -> FOut {
    return FOut(textureSample(tex, samp, i.c.xy, 0) * i.c, vec4<u32>(1u));
}
@fragment fn fs_flat() -> @location(0) vec4<f32> { return vec4<f32>(1.0); }
@compute @workgroup_size(8) fn cs_main() {}
"#;

    fn parsed() -> (naga::Module, naga::valid::ModuleInfo) {
        let m = naga::front::wgsl::parse_str(SRC).unwrap();
        let i = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).unwrap();
        (m, i)
    }

    fn ep(m: &naga::Module, n: &str) -> usize {
        m.entry_points.iter().position(|e| e.name == n).unwrap()
    }

    // spec: BUILD-093, TEST-236
    #[test]
    fn layout_holds_every_resource_the_module_declares() {
        let (m, _) = parsed();
        assert_eq!(
            bindings(&m).unwrap(),
            vec![
                (0, 0, vk::DescriptorType::UNIFORM_BUFFER, 1),
                (0, 2, vk::DescriptorType::STORAGE_BUFFER, 1),
                (1, 0, vk::DescriptorType::SAMPLED_IMAGE, 1),
                (1, 1, vk::DescriptorType::SAMPLER, 1),
                (2, 0, vk::DescriptorType::SAMPLED_IMAGE, 1),
            ]
        );
        // FNV-1a 64 of "a", the same value the renderer's shader dump test pins for its file names (BUILD-093)
        assert_eq!(source_hash("a"), 0xaf63_dc4c_8601_ec8c);
    }

    // spec: BUILD-093, TEST-236
    #[test]
    fn vertex_inputs_are_one_buffer_by_location_and_targets_follow_the_outputs() {
        let (m, _) = parsed();
        let (attrs, stride) = vertex_inputs(&m, ep(&m, "vs_main")).unwrap();
        assert_eq!(attrs, vec![(0, vk::Format::R32G32B32_SFLOAT, 0), (1, vk::Format::R32G32_UINT, 12), (2, vk::Format::R32_SFLOAT, 20)]);
        assert_eq!(stride, 24);
        let t = fragment_targets(&m, ep(&m, "fs_main"), vk::Format::R16G16B16A16_SFLOAT);
        assert_eq!(t, vec![vk::Format::R16G16B16A16_SFLOAT, vk::Format::R32G32B32A32_UINT]);
    }

    // spec: BUILD-093, TEST-236
    #[test]
    fn plan_pairs_fragments_with_the_vertex_and_lists_compute() {
        let (m, _) = parsed();
        let p = plan(&m, None, &[]).unwrap();
        assert_eq!(
            p,
            vec![(Some(ep(&m, "vs_main")), ep(&m, "fs_main")), (Some(ep(&m, "vs_main")), ep(&m, "fs_flat")), (None, ep(&m, "cs_main"))]
        );
        assert_eq!(plan(&m, None, &["fs_flat".into()]).unwrap(), vec![(Some(ep(&m, "vs_main")), ep(&m, "fs_flat"))]);
        assert!(plan(&m, None, &["fs_none".into()]).unwrap_err().contains("fs_none"));
        assert!(plan(&m, Some("vs_none"), &[]).unwrap_err().contains("vs_none"));
    }

    // spec: BUILD-093, TEST-236
    #[test]
    fn options_match_wgpu_hal_and_follow_robustness() {
        let o = spv_options(Robustness { buffer_access2: true, image_access: false });
        assert_eq!(o.lang_version, (1, 6));
        assert!(o.force_loop_bounding);
        assert_eq!(o.flags, spv::WriterFlags::LABEL_VARYINGS | spv::WriterFlags::FORCE_POINT_SIZE);
        assert_eq!(o.bounds_check_policies.index, naga::proc::BoundsCheckPolicy::Restrict);
        assert_eq!(o.bounds_check_policies.buffer, naga::proc::BoundsCheckPolicy::Unchecked);
        assert_eq!(o.bounds_check_policies.image_load, naga::proc::BoundsCheckPolicy::Restrict);
        let o = spv_options(Robustness::default());
        assert_eq!(o.bounds_check_policies.buffer, naga::proc::BoundsCheckPolicy::Restrict);
        let (m, i) = parsed();
        let (map, vb) = vulkan_bindings(&bindings(&m).unwrap());
        assert_eq!(vb[1], (0, 1, vk::DescriptorType::STORAGE_BUFFER, 1), "group 0's binding 2 is Vulkan binding 1, as wgpu-hal numbers it");
        let words =
            stage_spirv(&m, &i, ep(&m, "fs_main"), &spv::Options { binding_map: map, ..spv_options(Robustness::default()) }, &[]).unwrap();
        assert_eq!(words[0], 0x0723_0203, "SPIR-V magic");
        assert_eq!(words[1], 0x0001_0600, "SPIR-V 1.6");
    }

    // spec: BUILD-093, TEST-236
    #[test]
    fn nvidia_local_memory_reads_the_lower_half_and_the_table_shows_changes() {
        assert_eq!(decode(NVIDIA, "Local Memory Size", &Value::Uint(68_719_477_760)), Some(1024));
        assert_eq!(decode(0x1002, "Local Memory Size", &Value::Uint(68_719_477_760)), Some(68_719_477_760));
        assert_eq!(decode(NVIDIA, "Register Count", &Value::Uint(21)), Some(21));
        let row = |file: &str, regs: u64| Row {
            file: file.into(),
            entry: "vs+fs".into(),
            stage: "FS".into(),
            stats: vec![("Register Count".into(), Value::Uint(regs)), ("Local Memory Size".into(), Value::Uint(1 << 36))],
        };
        let t = table(NVIDIA, &[row("a.wgsl", 40), row("b.wgsl", 56)]);
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines.len(), 3, "{t}");
        assert!(lines[1].contains(" 40 ") && lines[1].contains(" 0 "), "{t}");
        assert!(lines[2].contains("56 (+16)"), "{t}");
        assert!(lines[2].trim_end().ends_with('-'), "no binary size given: {t}");
    }

    // spec: BUILD-093, TEST-236
    #[test]
    fn override_constants_reach_the_spirv() {
        let src = "override HEAVY: bool = false;
@fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    var x = p.x;
    if (HEAVY) { for (var k = 0u; k < 8u; k++) { x = sin(x * 1.3 + f32(k)); } }
    return vec4<f32>(x);
}
";
        let m = naga::front::wgsl::parse_str(src).unwrap();
        let i = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).unwrap();
        let o = spv_options(Robustness::default());
        let off = stage_spirv(&m, &i, 0, &o, &[]).unwrap();
        let on = stage_spirv(&m, &i, 0, &o, &[("HEAVY".into(), 1.0)]).unwrap();
        assert_ne!(off, on, "the renderer's material pipelines set SURFACE_MATERIAL this way; without it the function is dead code");
    }

    // spec: BUILD-093, TEST-236
    #[test]
    fn arguments_are_checked() {
        assert!(parse(&[]).unwrap_err().contains("no WGSL file"));
        assert!(parse(&["--format".into(), "rgb9".into(), "a.wgsl".into()]).unwrap_err().contains("rgba16float"));
        assert!(parse(&["--nope".into()]).unwrap_err().contains("--nope"));
        let a = parse(&["--fragment".into(), "fs_a,fs_b".into(), "x.wgsl".into(), "y.wgsl".into()]).unwrap();
        assert_eq!(a.fragments, vec!["fs_a", "fs_b"]);
        assert_eq!(a.files.len(), 2);
        let c =
            parse(&["--constant".into(), "SURFACE_MATERIAL=true".into(), "--constant".into(), "K=0.5".into(), "x.wgsl".into()]).unwrap();
        assert_eq!(c.constants, vec![("SURFACE_MATERIAL".to_string(), 1.0), ("K".to_string(), 0.5)]);
        assert!(parse(&["--constant".into(), "K".into(), "x.wgsl".into()]).unwrap_err().contains("NAME=VALUE"));
    }

    // spec: BUILD-093, TEST-236
    #[test]
    #[ignore = "needs a Vulkan 1.3 driver with VK_KHR_pipeline_executable_properties (BUILD-093); run locally on Rasierklinge"]
    fn the_driver_reports_registers_and_local_memory() {
        let gpu = open(None).unwrap();
        let src = r#"
@vertex fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> { return vec4<f32>(f32(i), 0.0, 0.0, 1.0); }
@fragment fn fs_small(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> { return vec4<f32>(sin(p.x), cos(p.y), 0.0, 1.0); }
@fragment fn fs_array(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    var arr: array<vec4<f32>, 64>;
    for (var k = 0u; k < 64u; k++) { arr[k] = vec4<f32>(sin(p.x * f32(k)), cos(p.y * f32(k)), p.x * f32(k), p.y); }
    var acc = vec4<f32>(0.0);
    for (var k = 0u; k < 64u; k++) { acc += arr[(k * 7u + u32(p.x)) % 64u]; }
    return acc;
}
"#;
        let m = naga::front::wgsl::parse_str(src).unwrap();
        let i = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).unwrap();
        let local = |fs: &str| {
            let s = gpu.graphics(&m, &i, ep(&m, "vs_main"), ep(&m, fs), vk::Format::R8G8B8A8_UNORM).unwrap();
            let (_, stats) =
                s.iter().find(|(n, _)| n.contains("FS") || n.to_lowercase().contains("fragment")).expect("a fragment executable");
            let get = |name: &str| stats.iter().find(|(n, _)| n == name).and_then(|(n, v)| decode(gpu.vendor, n, v));
            (get("Register Count"), get("Local Memory Size"))
        };
        let (small_regs, small_local) = local("fs_small");
        let (_, array_local) = local("fs_array");
        assert!(small_regs.is_some_and(|r| r > 0), "{small_regs:?}");
        assert_eq!(small_local, Some(0));
        assert!(array_local.is_some_and(|l| l >= 1024), "{array_local:?}");
    }
}

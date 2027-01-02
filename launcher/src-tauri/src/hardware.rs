// Multi-monitor enumeration (`MonitorInfo`, `enumerate_monitors`, `sort_monitors`) adapted from
// Tequila v1.0.0 (`recompdev/tequila`, `launcher/src-tauri/src/hardware.rs`, GPL-3.0-or-later).
// X3D SMT detection (`SmtThreads`, `smt_tip`) and physical primary display / auto-resolution
// (`primary_display`, `auto_size`) ported from Tequila v1.1.0 (`recompdev/tequila`, `156812b6`, GPL-3.0-or-later).
use serde::Serialize;

use crate::settings::TITLE_SIZES;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    /// 1-based monitor index matching `LARP_DISPLAY` (primary first, then `(left, top)`).
    pub index: usize,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

/// What Windows reports of the whole processor, whatever this process may use of it.
/// Ported from Tequila v1.1.0 (`recompdev/tequila`, `156812b6`) `cpu_profile.rs` (GPL-3.0-or-later).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SmtThreads {
    pub cores: usize,
    pub logical: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub gpu: Option<String>,
    pub display_width: Option<u32>,
    pub display_height: Option<u32>,
    pub vram_bytes: Option<usize>,
    pub logical_cores: usize,
    pub os: String,
    pub monitors: Vec<MonitorInfo>,
    /// Whether Resizable BAR is active on an NVIDIA GPU (`None` if non-NVIDIA or unknown).
    pub rebar: Option<bool>,
    /// Cores and logical threads of an AMD Ryzen X3D whose SMT appears disabled.
    pub smt_tip: Option<SmtThreads>,
}

/// Ryzen X3D models with two threads per core. Unlisted models get no advisory.
const X3D_WITH_SMT: &[&str] = &[
    "5500X3D", "5600X3D", "5700X3D", "5800X3D", "7500X3D", "7600X3D", "7800X3D", "7900X3D",
    "7945HX3D", "7950X3D", "9800X3D", "9850X3D", "9900X3D", "9950X3D", "9955HX3D",
];

fn smt_off(name: Option<&str>, threads: Option<SmtThreads>, guest: bool) -> Option<SmtThreads> {
    let known = |word: &str| X3D_WITH_SMT.iter().any(|model| word.eq_ignore_ascii_case(model));
    let has_smt = name?.split_whitespace().any(known);
    threads.filter(|t| has_smt && !guest && t.cores > 1 && t.logical == t.cores)
}

/// Whether Windows runs in a virtual machine (Hyper-V host / memory integrity is NOT a guest).
#[cfg(target_arch = "x86_64")]
fn guest() -> bool {
    use std::arch::x86_64::__cpuid;
    if __cpuid(1).ecx & (1 << 31) == 0 {
        return false;
    }
    let first = __cpuid(0x4000_0000);
    let vendor = [first.ebx, first.ecx, first.edx].map(u32::to_le_bytes).concat();
    is_guest(&vendor, if first.eax >= 0x4000_0003 { __cpuid(0x4000_0003).ebx } else { 0 })
}

#[cfg(not(target_arch = "x86_64"))]
fn guest() -> bool {
    false
}

fn is_guest(vendor: &[u8], rights: u32) -> bool {
    vendor != b"Microsoft Hv" || rights & 1 == 0
}

#[cfg(target_arch = "x86_64")]
fn cpu_name() -> Option<String> {
    use std::arch::x86_64::__cpuid;
    let max = __cpuid(0x8000_0000).eax;
    if max < 0x8000_0004 {
        return None;
    }
    let mut bytes = Vec::with_capacity(48);
    for leaf in 0x8000_0002u32..=0x8000_0004 {
        let r = __cpuid(leaf);
        for reg in [r.eax, r.ebx, r.ecx, r.edx] {
            bytes.extend_from_slice(&reg.to_le_bytes());
        }
    }
    let name = String::from_utf8_lossy(&bytes);
    let name = name.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}

#[cfg(not(target_arch = "x86_64"))]
fn cpu_name() -> Option<String> {
    None
}

#[cfg(windows)]
fn processor_threads() -> Option<SmtThreads> {
    use windows::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorCore,
        SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };
    let mut length = 0u32;
    let _ = unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut length) };
    if length == 0 {
        return None;
    }
    let mut buffer = vec![0u64; (length as usize).div_ceil(8)];
    let base = buffer.as_mut_ptr().cast::<u8>();
    // SAFETY: `buffer` holds `length` aligned writable bytes.
    unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            Some(base.cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()),
            &mut length,
        )
    }
    .ok()?;
    let mut cores = 0usize;
    let mut logical = 0usize;
    let mut offset = 0usize;
    while offset + std::mem::size_of::<u32>() * 2 <= length as usize {
        // SAFETY: each record lies within `length` and reports its own byte size.
        let record = unsafe { &*base.add(offset).cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>() };
        if record.Size == 0 {
            break;
        }
        if record.Relationship == RelationProcessorCore {
            let core = unsafe { &record.Anonymous.Processor };
            cores += 1;
            logical += core.GroupMask[0].Mask.count_ones() as usize;
        }
        offset += record.Size as usize;
    }
    (cores > 0).then_some(SmtThreads { cores, logical })
}

#[cfg(not(windows))]
fn processor_threads() -> Option<SmtThreads> {
    None
}

/// Cores and logical threads for the AMD X3D SMT advisory, or `None` when nothing is amiss.
pub fn smt_tip() -> Option<SmtThreads> {
    smt_off(cpu_name().as_deref(), processor_threads(), guest())
}

// Adapted from Tequila v1.1.0 (`recompdev/tequila`, `156812b6`) / VK 94ca6b8 (GPL-3.0-or-later).
// Reads the physical primary screen size even when Windows DPI scaling is active.
#[cfg(windows)]
pub(crate) fn primary_display() -> Option<(u32, u32)> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
        fn SetThreadDpiAwarenessContext(context: isize) -> isize;
    }
    // SAFETY: per-monitor V2 context is restored before returning.
    unsafe {
        let previous = SetThreadDpiAwarenessContext(-4);
        let (w, h) = (GetSystemMetrics(0), GetSystemMetrics(1));
        if previous != 0 {
            SetThreadDpiAwarenessContext(previous);
        }
        (w > 0 && h > 0).then_some((w as u32, h as u32))
    }
}

#[cfg(not(windows))]
pub(crate) fn primary_display() -> Option<(u32, u32)> {
    None
}

/// What Resolution on Auto asks the game for: the largest of its own sizes (`TITLE_SIZES`) that
/// fits the screen, never exceeding Series X's native 3840x2160. `None` when already explicit,
/// ultrawide is active, the screen is unknown, or 3840x2160 fits (which the game uses by default).
pub(crate) fn auto_size(opt: &crate::config::LaunchOptions, display: Option<(u32, u32)>) -> Option<String> {
    if opt.resolution != crate::settings::DEFAULT || opt.ultrawide {
        return None;
    }
    let (width, height) = display?;
    let own = (3840u32, 2160u32);
    let sizes = || TITLE_SIZES.iter().copied().filter(|&(w, h)| w <= own.0 && h <= own.1);
    let fits = sizes()
        .filter(|&(w, h)| w <= width && h <= height)
        .max()
        .or_else(|| sizes().min())?;
    (fits != own).then(|| format!("{}x{}", fits.0, fits.1))
}

#[derive(Clone, Debug)]
struct RawMonitor {
    name: String,
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    primary: bool,
}

fn sort_monitors(mut raw: Vec<RawMonitor>) -> Vec<MonitorInfo> {
    raw.sort_by(|a, b| {
        b.primary
            .cmp(&a.primary)
            .then_with(|| a.left.cmp(&b.left))
            .then_with(|| a.top.cmp(&b.top))
            .then_with(|| a.name.cmp(&b.name))
    });
    raw.into_iter()
        .enumerate()
        .map(|(i, m)| MonitorInfo {
            index: i + 1,
            name: m.name,
            width: m.width,
            height: m.height,
            primary: m.primary,
        })
        .collect()
}

#[cfg(windows)]
fn enumerate_monitors() -> Vec<MonitorInfo> {
    const MONITORINFOF_PRIMARY: u32 = 1;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MonitorInfoExW {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
        sz_device: [u16; 32],
    }

    #[repr(C)]
    struct DisplayDeviceW {
        cb: u32,
        device_name: [u16; 32],
        device_string: [u16; 128],
        state_flags: u32,
        device_id: [u16; 128],
        device_key: [u16; 128],
    }

    type MonitorEnumProc = unsafe extern "system" fn(isize, isize, *mut Rect, isize) -> i32;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetThreadDpiAwarenessContext(context: isize) -> isize;
        fn EnumDisplayMonitors(
            hdc: isize,
            lprc_clip: *const Rect,
            lpfn_enum: MonitorEnumProc,
            dw_data: isize,
        ) -> i32;
        fn GetMonitorInfoW(hmonitor: isize, lpmi: *mut MonitorInfoExW) -> i32;
        fn EnumDisplayDevicesW(
            lp_device: *const u16,
            i_dev_num: u32,
            lp_display_device: *mut DisplayDeviceW,
            dw_flags: u32,
        ) -> i32;
    }

    fn utf16_z(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len]).trim().to_owned()
    }

    unsafe extern "system" fn callback(
        hmonitor: isize,
        _hdc: isize,
        _rect: *mut Rect,
        lparam: isize,
    ) -> i32 {
        let mut info = MonitorInfoExW {
            cb_size: std::mem::size_of::<MonitorInfoExW>() as u32,
            rc_monitor: Rect::default(),
            rc_work: Rect::default(),
            dw_flags: 0,
            sz_device: [0; 32],
        };
        if unsafe { GetMonitorInfoW(hmonitor, &mut info) } == 0 {
            return 1;
        }
        let width = info.rc_monitor.right.saturating_sub(info.rc_monitor.left).max(0) as u32;
        let height = info.rc_monitor.bottom.saturating_sub(info.rc_monitor.top).max(0) as u32;
        if width == 0 || height == 0 {
            return 1;
        }
        let raw_device = utf16_z(&info.sz_device);
        let fallback = raw_device
            .strip_prefix(r"\\.\")
            .unwrap_or(&raw_device)
            .to_owned();
        let mut dev = DisplayDeviceW {
            cb: std::mem::size_of::<DisplayDeviceW>() as u32,
            device_name: [0; 32],
            device_string: [0; 128],
            state_flags: 0,
            device_id: [0; 128],
            device_key: [0; 128],
        };
        let friendly = if unsafe { EnumDisplayDevicesW(info.sz_device.as_ptr(), 0, &mut dev, 0) } != 0 {
            let s = utf16_z(&dev.device_string);
            if s.is_empty()
                || s.eq_ignore_ascii_case("Generic PnP Monitor")
                || s.eq_ignore_ascii_case("Generic Non-PnP Monitor")
                || s.eq_ignore_ascii_case("Generic Monitor")
            {
                None
            } else {
                Some(s)
            }
        } else {
            None
        };
        let name = friendly.unwrap_or_else(|| {
            if fallback.is_empty() {
                "Display".to_owned()
            } else {
                fallback
            }
        });
        let out = unsafe { &mut *(lparam as *mut Vec<RawMonitor>) };
        out.push(RawMonitor {
            name,
            left: info.rc_monitor.left,
            top: info.rc_monitor.top,
            width,
            height,
            primary: (info.dw_flags & MONITORINFOF_PRIMARY) != 0,
        });
        1
    }

    let mut raw = Vec::new();
    // SAFETY: per-monitor V2 DPI awareness is restored before returning.
    unsafe {
        let previous = SetThreadDpiAwarenessContext(-4);
        EnumDisplayMonitors(
            0,
            std::ptr::null(),
            callback,
            (&mut raw as *mut Vec<RawMonitor>) as isize,
        );
        if previous != 0 {
            SetThreadDpiAwarenessContext(previous);
        }
    }
    sort_monitors(raw)
}

#[cfg(not(windows))]
fn enumerate_monitors() -> Vec<MonitorInfo> {
    Vec::new()
}

#[cfg(windows)]
pub fn detect() -> Hardware {
    use windows::{
        Wdk::System::SystemServices::RtlGetVersion,
        Win32::{
            Graphics::Dxgi::{
                CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
                DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, IDXGIAdapter1, IDXGIFactory1, IDXGIFactory6,
            },
            System::SystemInformation::OSVERSIONINFOW,
        },
        core::Interface,
    };

    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // DXGI fills the adapter descriptor and ntdll fills the sized version structure.
    let adapter = unsafe {
        CreateDXGIFactory1::<IDXGIFactory1>()
            .ok()
            .and_then(|factory| {
                let preferred = factory.cast::<IDXGIFactory6>().ok();
                (0..)
                    .map_while(|index| {
                        preferred
                            .as_ref()
                            .map_or_else(
                                || factory.EnumAdapters1(index),
                                |factory| {
                                    factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                                        index,
                                        DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
                                    )
                                },
                            )
                            .ok()
                    })
                    .filter_map(|adapter| adapter.GetDesc1().ok())
                    .find(|desc| desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
            })
    };
    let os = if unsafe { RtlGetVersion(&mut version) }.is_ok() {
        let name = if version.dwBuildNumber >= 22000 {
            "Windows 11"
        } else {
            "Windows"
        };
        format!(
            "{name} · {}.{}.{}",
            version.dwMajorVersion, version.dwMinorVersion, version.dwBuildNumber
        )
    } else {
        "Windows".into()
    };
    let display = primary_display();
    let rebar = adapter
        .as_ref()
        .and_then(|desc| crate::pcsetup::detect_rebar_for_vendor(desc.VendorId));
    Hardware {
        gpu: adapter.as_ref().map(|desc| {
            String::from_utf16_lossy(&desc.Description)
                .trim_end_matches('\0')
                .to_owned()
        }),
        display_width: display.map(|d| d.0),
        display_height: display.map(|d| d.1),
        vram_bytes: adapter.map(|desc| desc.DedicatedVideoMemory),
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os,
        monitors: enumerate_monitors(),
        rebar,
        smt_tip: smt_tip(),
    }
}

#[cfg(not(windows))]
pub fn detect() -> Hardware {
    let display = primary_display();
    Hardware {
        gpu: None,
        display_width: display.map(|d| d.0),
        display_height: display.map(|d| d.1),
        vram_bytes: None,
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os: std::env::consts::OS.to_owned(),
        monitors: enumerate_monitors(),
        rebar: None,
        smt_tip: smt_tip(),
    }
}

/// The number of this Windows' build; 0 if it does not say.
#[cfg(windows)]
pub fn windows_build() -> u32 {
    use windows::{
        Wdk::System::SystemServices::RtlGetVersion,
        Win32::System::SystemInformation::OSVERSIONINFOW,
    };
    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: ntdll fills the structure, whose size it is told.
    if unsafe { RtlGetVersion(&mut version) }.is_ok() {
        version.dwBuildNumber
    } else {
        0
    }
}

#[cfg(not(windows))]
pub fn windows_build() -> u32 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitors_sort_primary_first_then_left_to_right_and_top_to_bottom() {
        let raw = vec![
            RawMonitor { name: "Right".into(), left: 2560, top: 0, width: 1920, height: 1080, primary: false },
            RawMonitor { name: "LeftBottom".into(), left: -1920, top: 1080, width: 1920, height: 1080, primary: false },
            RawMonitor { name: "Primary".into(), left: 0, top: 0, width: 2560, height: 1440, primary: true },
            RawMonitor { name: "LeftTop".into(), left: -1920, top: 0, width: 1920, height: 1080, primary: false },
        ];
        let sorted = sort_monitors(raw);
        let labels: Vec<(usize, &str, bool)> = sorted
            .iter()
            .map(|m| (m.index, m.name.as_str(), m.primary))
            .collect();
        assert_eq!(
            labels,
            vec![
                (1, "Primary", true),
                (2, "LeftTop", false),
                (3, "LeftBottom", false),
                (4, "Right", false),
            ]
        );
    }

    #[test]
    fn an_x3d_with_one_thread_to_a_core_may_have_smt_off() {
        let off = |name: &str, cores, logical, guest| smt_off(Some(name), Some(SmtThreads { cores, logical }), guest);
        let x3d = "AMD Ryzen 7 7800X3D 8-Core Processor";
        assert_eq!(off(x3d, 8, 8, false), Some(SmtThreads { cores: 8, logical: 8 }));
        assert_eq!(off("AMD Ryzen 9 9950X3D 16-Core Processor", 16, 16, false), Some(SmtThreads { cores: 16, logical: 16 }));
        for model in X3D_WITH_SMT {
            assert!(off(&format!("AMD Ryzen 7 {model} 8-Core Processor"), 8, 8, false).is_some(), "{model}");
        }
        assert_eq!(off(x3d, 8, 16, false), None);
        assert_eq!(off(x3d, 1, 1, false), None);
        assert_eq!(off(x3d, 8, 8, true), None);
        for name in ["AMD Ryzen 5 7500F 6-Core Processor", "Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz", "AMD Ryzen 7 1234X3D"] {
            assert_eq!(off(name, 6, 6, false), None, "{name}");
        }
    }

    #[test]
    fn the_pcs_own_windows_on_hyper_v_is_not_a_virtual_machine() {
        assert!(!is_guest(b"Microsoft Hv", 0x2bb9ff));
        assert!(is_guest(b"Microsoft Hv", 0x2bb9fe));
        assert!(is_guest(b"VMwareVMware", 0x1) && is_guest(b"KVMKVMKVM\0\0\0", 0));
    }

    #[test]
    fn auto_resolution_fits_the_screen_up_to_4k() {
        let opt = crate::config::LaunchOptions::default();
        assert_eq!(auto_size(&opt, Some((2560, 1440))).as_deref(), Some("2560x1440"));
        assert_eq!(auto_size(&opt, Some((1920, 1080))).as_deref(), Some("1920x1080"));
        assert_eq!(auto_size(&opt, Some((3440, 1440))).as_deref(), Some("2560x1440"));
        assert_eq!(auto_size(&opt, Some((1024, 768))).as_deref(), Some("1280x720"));
        assert_eq!(auto_size(&opt, Some((3840, 2160))), None);
        assert_eq!(auto_size(&opt, Some((5120, 2880))), None);
        assert_eq!(auto_size(&opt, None), None);
        let explicit = crate::config::LaunchOptions { resolution: "1920x1080".into(), ..Default::default() };
        assert_eq!(auto_size(&explicit, Some((2560, 1440))), None);
    }
}

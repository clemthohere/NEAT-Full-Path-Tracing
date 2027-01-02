// Multi-monitor enumeration (`MonitorInfo`, `enumerate_monitors`, `sort_monitors`) adapted from
// Tequila v1.0.0 (`recompdev/tequila`, `launcher/src-tauri/src/hardware.rs`, GPL-3.0-or-later).
use serde::Serialize;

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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub gpu: Option<String>,
    pub vram_bytes: Option<usize>,
    pub logical_cores: usize,
    pub os: String,
    pub monitors: Vec<MonitorInfo>,
    /// Whether Resizable BAR is active on an NVIDIA GPU (`None` if non-NVIDIA or unknown).
    pub rebar: Option<bool>,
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
    let rebar = adapter
        .as_ref()
        .and_then(|desc| crate::pcsetup::detect_rebar_for_vendor(desc.VendorId));
    Hardware {
        gpu: adapter.as_ref().map(|desc| {
            String::from_utf16_lossy(&desc.Description)
                .trim_end_matches('\0')
                .to_owned()
        }),
        vram_bytes: adapter.map(|desc| desc.DedicatedVideoMemory),
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os,
        monitors: enumerate_monitors(),
        rebar,
    }
}

#[cfg(not(windows))]
pub fn detect() -> Hardware {
    Hardware {
        gpu: None,
        vram_bytes: None,
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os: std::env::consts::OS.to_owned(),
        monitors: enumerate_monitors(),
        rebar: None,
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
}

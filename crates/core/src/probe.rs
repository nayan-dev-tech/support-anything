//! Fast, native Windows PC capability probe (CPU, RAM, OS, DXGI GPUs, OpenGL WGL,
//! Vulkan hardware ICDs, DirectX 11/12 feature levels, VC++ Redistributables, .NET).
//!
//! Uses dynamic `LoadLibraryW` so Support Anything launches cleanly even on stripped PCs
//! missing `vulkan-1.dll`, `d3d12.dll`, or `d3d11.dll`.

use crate::models::{GpuInfo, PcCapabilities};

/// Probes the current PC synchronously in ~20–60 ms (zero PowerShell/WMI overhead).
pub fn probe_pc() -> PcCapabilities {
    #[cfg(windows)]
    {
        win::probe_windows()
    }
    #[cfg(not(windows))]
    {
        PcCapabilities {
            os_name: std::env::consts::OS.to_string(),
            logical_cores: std::thread::available_parallelism()
                .map(|n| n.get() as u32)
                .unwrap_or(1),
            ..Default::default()
        }
    }
}

/// Parses an OpenGL version string like `"4.0.0 - Build 10.18.10.5161"` into `(4, 0)`.
pub fn parse_gl_major_minor(version_str: &str) -> Option<(u32, u32)> {
    let token = version_str.split_whitespace().next()?;
    let mut parts = token.split('.');
    let maj = parts.next()?.parse::<u32>().ok()?;
    let min = parts.next()?.parse::<u32>().ok()?;
    Some((maj, min))
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::{CStr, OsStr, c_char, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};

    type Hwnd = *mut c_void;
    type Hdc = *mut c_void;
    type Hglrc = *mut c_void;
    type Hmodule = *mut c_void;
    type Hkey = *mut c_void;

    const HKEY_LOCAL_MACHINE: Hkey = 0x8000_0002usize as Hkey;
    const KEY_READ: u32 = 0x20019;
    const KEY_WOW64_64KEY: u32 = 0x0100;
    const KEY_WOW64_32KEY: u32 = 0x0200;

    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct DxgiAdapterDesc1 {
        description: [u16; 128],
        vendor_id: u32,
        device_id: u32,
        sub_sys_id: u32,
        revision: u32,
        dedicated_video_memory: usize,
        dedicated_system_memory: usize,
        shared_system_memory: usize,
        adapter_luid: [u32; 2],
        flags: u32,
    }

    #[repr(C)]
    struct PixelFormatDescriptor {
        n_size: u16,
        n_version: u16,
        dw_flags: u32,
        i_pixel_type: u8,
        c_color_bits: u8,
        c_red_bits: u8,
        c_red_shift: u8,
        c_green_bits: u8,
        c_green_shift: u8,
        c_blue_bits: u8,
        c_blue_shift: u8,
        c_alpha_bits: u8,
        c_alpha_shift: u8,
        c_accum_bits: u8,
        c_accum_red_bits: u8,
        c_accum_green_bits: u8,
        c_accum_blue_bits: u8,
        c_accum_alpha_bits: u8,
        c_depth_bits: u8,
        c_stencil_bits: u8,
        c_aux_buffers: u8,
        i_layer_type: u8,
        b_reserved: u8,
        dw_layer_mask: u32,
        dw_visible_mask: u32,
        dw_damage_mask: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> Hmodule;
        fn FreeLibrary(h_module: Hmodule) -> i32;
        fn GetProcAddress(h_module: Hmodule, lp_proc_name: *const c_char) -> *mut c_void;
        fn GetModuleHandleW(lp_module_name: *const u16) -> Hmodule;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            h_key: Hkey,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut Hkey,
        ) -> i32;
        fn RegQueryValueExW(
            h_key: Hkey,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegCloseKey(h_key: Hkey) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            h_wnd_parent: Hwnd,
            h_menu: *mut c_void,
            h_instance: Hmodule,
            lp_param: *mut c_void,
        ) -> Hwnd;
        fn DestroyWindow(h_wnd: Hwnd) -> i32;
        fn GetDC(h_wnd: Hwnd) -> Hdc;
        fn ReleaseDC(h_wnd: Hwnd, h_dc: Hdc) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn ChoosePixelFormat(hdc: Hdc, ppfd: *const PixelFormatDescriptor) -> i32;
        fn SetPixelFormat(hdc: Hdc, format: i32, ppfd: *const PixelFormatDescriptor) -> i32;
    }

    #[link(name = "opengl32")]
    unsafe extern "system" {
        fn wglCreateContext(hdc: Hdc) -> Hglrc;
        fn wglMakeCurrent(hdc: Hdc, hglrc: Hglrc) -> i32;
        fn wglDeleteContext(hglrc: Hglrc) -> i32;
        fn glGetString(name: u32) -> *const u8;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn read_reg_string(subkey: &str, value_name: &str, flags: u32) -> Option<String> {
        let sub_w = to_wide(subkey);
        let val_w = to_wide(value_name);
        let mut hkey: Hkey = null_mut();
        // SAFETY: Valid null-terminated wide string and output key pointer.
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                sub_w.as_ptr(),
                0,
                KEY_READ | flags,
                &mut hkey,
            )
        };
        if rc != 0 || hkey.is_null() {
            return None;
        }
        let mut buf = vec![0u8; 512];
        let mut size = buf.len() as u32;
        let mut ty = 0u32;
        // SAFETY: `hkey` is open and `buf` holds `size` bytes.
        let q = unsafe {
            RegQueryValueExW(
                hkey,
                val_w.as_ptr(),
                null_mut(),
                &mut ty,
                buf.as_mut_ptr(),
                &mut size,
            )
        };
        // SAFETY: `hkey` was successfully opened above.
        unsafe { RegCloseKey(hkey) };
        if q != 0 || size < 2 {
            return None;
        }
        let u16_len = (size as usize) / 2;
        let mut wide = Vec::with_capacity(u16_len);
        for chunk in buf[..u16_len * 2].as_chunks::<2>().0 {
            let c = u16::from_le_bytes([chunk[0], chunk[1]]);
            if c == 0 {
                break;
            }
            wide.push(c);
        }
        Some(String::from_utf16_lossy(&wide).trim().to_string())
    }

    fn read_reg_dword(subkey: &str, value_name: &str, flags: u32) -> Option<u32> {
        let sub_w = to_wide(subkey);
        let val_w = to_wide(value_name);
        let mut hkey: Hkey = null_mut();
        // SAFETY: Valid null-terminated wide string and output pointer.
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                sub_w.as_ptr(),
                0,
                KEY_READ | flags,
                &mut hkey,
            )
        };
        if rc != 0 || hkey.is_null() {
            return None;
        }
        let mut data = 0u32;
        let mut size = 4u32;
        let mut ty = 0u32;
        // SAFETY: `hkey` is valid and `data` holds 4 bytes.
        let q = unsafe {
            RegQueryValueExW(
                hkey,
                val_w.as_ptr(),
                null_mut(),
                &mut ty,
                (&mut data as *mut u32).cast::<u8>(),
                &mut size,
            )
        };
        // SAFETY: `hkey` was opened above.
        unsafe { RegCloseKey(hkey) };
        if q == 0 { Some(data) } else { None }
    }

    pub(super) fn probe_windows() -> PcCapabilities {
        let mut cap = PcCapabilities::default();

        // OS version
        let product = read_reg_string(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "ProductName",
            KEY_WOW64_64KEY,
        )
        .unwrap_or_else(|| "Windows".to_string());
        let build = read_reg_string(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "CurrentBuild",
            KEY_WOW64_64KEY,
        )
        .unwrap_or_default();
        let build_num: u32 = build.parse().unwrap_or(0);
        cap.os_name = if build_num >= 22000 && product.contains("Windows 10") {
            product.replace("Windows 10", "Windows 11")
        } else {
            product
        };
        cap.os_build = build;

        // CPU info
        cap.cpu_name = read_reg_string(
            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "ProcessorNameString",
            KEY_WOW64_64KEY,
        )
        .unwrap_or_else(|| "Unknown CPU".to_string());
        cap.logical_cores = std::thread::available_parallelism()
            .map(|n| n.get() as u32)
            .unwrap_or(1);
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        {
            cap.has_sse42 = std::is_x86_feature_detected!("sse4.2");
            cap.has_avx = std::is_x86_feature_detected!("avx");
            cap.has_avx2 = std::is_x86_feature_detected!("avx2");
        }

        // RAM
        let mut mem = MemoryStatusEx {
            dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
            dw_memory_load: 0,
            ull_total_phys: 0,
            ull_avail_phys: 0,
            ull_total_page_file: 0,
            ull_avail_page_file: 0,
            ull_total_virtual: 0,
            ull_avail_virtual: 0,
            ull_avail_extended_virtual: 0,
        };
        // SAFETY: `mem` is initialized with `dw_length` set to struct size.
        if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 {
            cap.total_ram_mb = mem.ull_total_phys / (1024 * 1024);
            cap.available_ram_mb = mem.ull_avail_phys / (1024 * 1024);
        }

        // DXGI GPUs
        cap.gpus = probe_dxgi_gpus();

        // Real OpenGL version from system WGL driver
        if let Some((vendor, renderer, ver)) = probe_wgl_opengl() {
            cap.opengl_major_minor = parse_gl_major_minor(&ver);
            cap.opengl_vendor = Some(vendor);
            cap.opengl_renderer = Some(renderer);
            cap.opengl_version = Some(ver);
        }

        // Real DirectX 11 feature level & DX12 support
        cap.dx11_feature_level = probe_dx11_feature_level();
        cap.dx12_supported = probe_dx12();

        // Real Vulkan loader + hardware ICD physical devices
        let (loader, ver, devs) = probe_vulkan();
        cap.vulkan_loader_present = loader;
        cap.vulkan_api_version = ver;
        cap.vulkan_hardware_devices = devs;

        // VC++ Redistributables & .NET
        let vc64_key = r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64";
        let vc86_key = r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x86";
        cap.vcredist_x64_installed =
            read_reg_dword(vc64_key, "Installed", KEY_WOW64_64KEY).unwrap_or(0) == 1
                || std::path::Path::new(r"C:\Windows\System32\vcruntime140.dll").exists();
        cap.vcredist_x64_version = read_reg_string(vc64_key, "Version", KEY_WOW64_64KEY);
        cap.vcredist_x86_installed =
            read_reg_dword(vc86_key, "Installed", KEY_WOW64_32KEY).unwrap_or(0) == 1
                || std::path::Path::new(r"C:\Windows\SysWOW64\vcruntime140.dll").exists();
        cap.dotnet_desktop_installed =
            std::path::Path::new(r"C:\Program Files\dotnet\shared\Microsoft.WindowsDesktop.App")
                .exists();

        cap
    }

    fn probe_dxgi_gpus() -> Vec<GpuInfo> {
        let mut gpus = Vec::new();
        let dll = to_wide("dxgi.dll");
        // SAFETY: Loading standard system DLL dynamically.
        let module = unsafe { LoadLibraryW(dll.as_ptr()) };
        if module.is_null() {
            return gpus;
        }
        // SAFETY: Looking up exported `CreateDXGIFactory1` symbol.
        let sym = unsafe { GetProcAddress(module, c"CreateDXGIFactory1".as_ptr()) };
        if sym.is_null() {
            // SAFETY: Module loaded above.
            unsafe { FreeLibrary(module) };
            return gpus;
        }
        type CreateFactoryFn = unsafe extern "system" fn(*const Guid, *mut *mut c_void) -> i32;
        // SAFETY: `CreateDXGIFactory1` matches this exact Win32 signature.
        let create_factory: CreateFactoryFn = unsafe { std::mem::transmute(sym) };
        let iid_factory1 = Guid {
            data1: 0x770aae78,
            data2: 0xf26f,
            data3: 0x4dba,
            data4: [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87],
        };
        let mut factory: *mut c_void = null_mut();
        // SAFETY: Valid GUID and output interface pointer.
        if unsafe { create_factory(&iid_factory1, &mut factory) } < 0 || factory.is_null() {
            // SAFETY: Module loaded above.
            unsafe { FreeLibrary(module) };
            return gpus;
        }

        // COM vtable: IDXGIFactory1 inherits IUnknown(3) + IDXGIObject(4) + IDXGIFactory(5) = EnumAdapters1 at slot 12, Release at slot 2.
        // SAFETY: Valid COM interface pointer returned by `CreateDXGIFactory1`.
        let vtbl = unsafe { *(factory.cast::<*const *const c_void>()) };
        type EnumAdapters1Fn = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
        type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
        // SAFETY: `EnumAdapters1` is vtable index 12 on `IDXGIFactory1`.
        let enum_adapters1: EnumAdapters1Fn = unsafe { std::mem::transmute(*vtbl.add(12)) };
        // SAFETY: `Release` is vtable index 2 on `IUnknown`.
        let factory_release: ReleaseFn = unsafe { std::mem::transmute(*vtbl.add(2)) };

        for idx in 0..8u32 {
            let mut adapter: *mut c_void = null_mut();
            // SAFETY: Valid factory pointer and output adapter pointer.
            if unsafe { enum_adapters1(factory, idx, &mut adapter) } < 0 || adapter.is_null() {
                break;
            }
            // SAFETY: Valid `IDXGIAdapter1` COM pointer.
            let avtbl = unsafe { *(adapter.cast::<*const *const c_void>()) };
            type GetDesc1Fn = unsafe extern "system" fn(*mut c_void, *mut DxgiAdapterDesc1) -> i32;
            // SAFETY: `GetDesc1` is vtable index 10 on `IDXGIAdapter1`.
            let get_desc1: GetDesc1Fn = unsafe { std::mem::transmute(*avtbl.add(10)) };
            // SAFETY: `Release` is vtable index 2 on `IUnknown`.
            let adapter_release: ReleaseFn = unsafe { std::mem::transmute(*avtbl.add(2)) };

            let mut desc = DxgiAdapterDesc1 {
                description: [0; 128],
                vendor_id: 0,
                device_id: 0,
                sub_sys_id: 0,
                revision: 0,
                dedicated_video_memory: 0,
                dedicated_system_memory: 0,
                shared_system_memory: 0,
                adapter_luid: [0; 2],
                flags: 0,
            };
            // SAFETY: Valid adapter and `desc` output buffer.
            if unsafe { get_desc1(adapter, &mut desc) } >= 0 {
                let end = desc.description.iter().position(|&c| c == 0).unwrap_or(128);
                let name = String::from_utf16_lossy(&desc.description[..end])
                    .trim()
                    .to_string();
                let is_software = (desc.flags & 2) != 0
                    || name.to_ascii_lowercase().contains("microsoft basic render");
                gpus.push(GpuInfo {
                    name,
                    dedicated_vram_mb: (desc.dedicated_video_memory as u64) / (1024 * 1024),
                    shared_vram_mb: (desc.shared_system_memory as u64) / (1024 * 1024),
                    vendor_id: desc.vendor_id,
                    device_id: desc.device_id,
                    is_software,
                });
            }
            // SAFETY: Release owned adapter COM ref.
            unsafe { adapter_release(adapter) };
        }
        // SAFETY: Release owned factory COM ref.
        unsafe { factory_release(factory) };
        // SAFETY: Free loaded module.
        unsafe { FreeLibrary(module) };
        gpus
    }

    fn probe_wgl_opengl() -> Option<(String, String, String)> {
        let class_w = to_wide("STATIC");
        let title_w = to_wide("sa_gl_probe");
        // SAFETY: Null module name returns current exe HINSTANCE.
        let hinst = unsafe { GetModuleHandleW(null()) };
        // SAFETY: Creating a tiny hidden STATIC control window for WGL query.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_w.as_ptr(),
                title_w.as_ptr(),
                0x00CF_0000, // WS_OVERLAPPEDWINDOW (hidden since WS_VISIBLE omitted)
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                hinst,
                null_mut(),
            )
        };
        if hwnd.is_null() {
            return None;
        }
        // SAFETY: `hwnd` is valid.
        let hdc = unsafe { GetDC(hwnd) };
        if hdc.is_null() {
            // SAFETY: `hwnd` is valid.
            unsafe { DestroyWindow(hwnd) };
            return None;
        }
        let pfd = PixelFormatDescriptor {
            n_size: std::mem::size_of::<PixelFormatDescriptor>() as u16,
            n_version: 1,
            dw_flags: 0x0000_0004 | 0x0000_0020 | 0x0000_0001, // DRAW_TO_WINDOW | SUPPORT_OPENGL | DOUBLEBUFFER
            i_pixel_type: 0,
            c_color_bits: 32,
            c_red_bits: 0,
            c_red_shift: 0,
            c_green_bits: 0,
            c_green_shift: 0,
            c_blue_bits: 0,
            c_blue_shift: 0,
            c_alpha_bits: 0,
            c_alpha_shift: 0,
            c_accum_bits: 0,
            c_accum_red_bits: 0,
            c_accum_green_bits: 0,
            c_accum_blue_bits: 0,
            c_accum_alpha_bits: 0,
            c_depth_bits: 24,
            c_stencil_bits: 8,
            c_aux_buffers: 0,
            i_layer_type: 0,
            b_reserved: 0,
            dw_layer_mask: 0,
            dw_visible_mask: 0,
            dw_damage_mask: 0,
        };
        // SAFETY: `hdc` and `pfd` are valid.
        let pf = unsafe { ChoosePixelFormat(hdc, &pfd) };
        if pf == 0 {
            // SAFETY: Cleanup owned DC and window.
            unsafe { ReleaseDC(hwnd, hdc) };
            // SAFETY: Cleanup owned window.
            unsafe { DestroyWindow(hwnd) };
            return None;
        }
        // SAFETY: `pf` returned by `ChoosePixelFormat`.
        if unsafe { SetPixelFormat(hdc, pf, &pfd) } == 0 {
            // SAFETY: Cleanup owned DC and window.
            unsafe { ReleaseDC(hwnd, hdc) };
            // SAFETY: Cleanup owned window.
            unsafe { DestroyWindow(hwnd) };
            return None;
        }
        // SAFETY: Pixel format is set on `hdc`.
        let hglrc = unsafe { wglCreateContext(hdc) };
        if hglrc.is_null() {
            // SAFETY: Cleanup owned DC and window.
            unsafe { ReleaseDC(hwnd, hdc) };
            // SAFETY: Cleanup owned window.
            unsafe { DestroyWindow(hwnd) };
            return None;
        }
        // SAFETY: Make temporary context current on this thread.
        let made = unsafe { wglMakeCurrent(hdc, hglrc) };
        let result = if made != 0 {
            let read_gl = |id: u32| -> String {
                // SAFETY: GL context is current on this thread.
                let ptr = unsafe { glGetString(id) };
                if ptr.is_null() {
                    "Unknown".to_string()
                } else {
                    // SAFETY: `glGetString` returns a static null-terminated ASCII/UTF-8 string.
                    unsafe { CStr::from_ptr(ptr.cast::<c_char>()) }
                        .to_string_lossy()
                        .into_owned()
                }
            };
            Some((read_gl(0x1F00), read_gl(0x1F01), read_gl(0x1F02))) // VENDOR, RENDERER, VERSION
        } else {
            None
        };
        // SAFETY: Detach context before deleting.
        unsafe { wglMakeCurrent(null_mut(), null_mut()) };
        // SAFETY: Delete owned GL context.
        unsafe { wglDeleteContext(hglrc) };
        // SAFETY: Release owned DC.
        unsafe { ReleaseDC(hwnd, hdc) };
        // SAFETY: Destroy owned window.
        unsafe { DestroyWindow(hwnd) };
        result
    }

    fn probe_dx11_feature_level() -> Option<String> {
        let dll = to_wide("d3d11.dll");
        // SAFETY: Dynamically loading system `d3d11.dll`.
        let module = unsafe { LoadLibraryW(dll.as_ptr()) };
        if module.is_null() {
            return None;
        }
        // SAFETY: Looking up `D3D11CreateDevice`.
        let sym = unsafe { GetProcAddress(module, c"D3D11CreateDevice".as_ptr()) };
        if sym.is_null() {
            // SAFETY: Free module.
            unsafe { FreeLibrary(module) };
            return None;
        }
        type D3d11CreateDeviceFn = unsafe extern "system" fn(
            *mut c_void,
            u32,
            Hmodule,
            u32,
            *const u32,
            u32,
            u32,
            *mut *mut c_void,
            *mut u32,
            *mut *mut c_void,
        ) -> i32;
        // SAFETY: Matches Microsoft `D3D11CreateDevice` signature.
        let create_dev: D3d11CreateDeviceFn = unsafe { std::mem::transmute(sym) };
        let levels: [u32; 6] = [0xC100, 0xC000, 0xB100, 0xB000, 0xA100, 0xA000];
        let mut out_level = 0u32;
        // SAFETY: Passing null device/context pointers queries max supported feature level cleanly.
        let hr = unsafe {
            create_dev(
                null_mut(),
                1, // D3D_DRIVER_TYPE_HARDWARE
                null_mut(),
                0,
                levels.as_ptr(),
                levels.len() as u32,
                7, // D3D11_SDK_VERSION
                null_mut(),
                &mut out_level,
                null_mut(),
            )
        };
        // SAFETY: Free module.
        unsafe { FreeLibrary(module) };
        if hr < 0 {
            return None;
        }
        Some(match out_level {
            0xC100 => "12_1".to_string(),
            0xC000 => "12_0".to_string(),
            0xB100 => "11_1".to_string(),
            0xB000 => "11_0".to_string(),
            0xA100 => "10_1".to_string(),
            0xA000 => "10_0".to_string(),
            other => format!("0x{other:X}"),
        })
    }

    fn probe_dx12() -> bool {
        let dll = to_wide("d3d12.dll");
        // SAFETY: Dynamically loading `d3d12.dll`.
        let module = unsafe { LoadLibraryW(dll.as_ptr()) };
        if module.is_null() {
            return false;
        }
        // SAFETY: Looking up `D3D12CreateDevice`.
        let sym = unsafe { GetProcAddress(module, c"D3D12CreateDevice".as_ptr()) };
        if sym.is_null() {
            // SAFETY: Free module.
            unsafe { FreeLibrary(module) };
            return false;
        }
        type D3d12CreateDeviceFn =
            unsafe extern "system" fn(*mut c_void, u32, *const Guid, *mut *mut c_void) -> i32;
        // SAFETY: Matches `D3D12CreateDevice` signature.
        let create_dev: D3d12CreateDeviceFn = unsafe { std::mem::transmute(sym) };
        let iid_id3d12device = Guid {
            data1: 0x1898_19f1,
            data2: 0x1db6,
            data3: 0x4b57,
            data4: [0xbe, 0x54, 0x18, 0x21, 0x33, 0x9b, 0x85, 0xf7],
        };
        // SAFETY: Passing null output pointer checks capability without creating a device.
        let hr = unsafe { create_dev(null_mut(), 0xB000, &iid_id3d12device, null_mut()) };
        // SAFETY: Free module.
        unsafe { FreeLibrary(module) };
        // S_OK (0) or S_FALSE (1) indicates D3D12 FL 11_0 is supported by hardware.
        hr >= 0
    }

    fn probe_vulkan() -> (bool, Option<String>, u32) {
        let dll = to_wide("vulkan-1.dll");
        // SAFETY: Dynamically loading Vulkan loader.
        let module = unsafe { LoadLibraryW(dll.as_ptr()) };
        if module.is_null() {
            return (false, None, 0);
        }

        // SAFETY: Look up `vkEnumerateInstanceVersion`.
        let ver_sym = unsafe { GetProcAddress(module, c"vkEnumerateInstanceVersion".as_ptr()) };
        let api_version = if !ver_sym.is_null() {
            type EnumVerFn = unsafe extern "system" fn(*mut u32) -> i32;
            // SAFETY: Exact Vulkan function signature.
            let enum_ver: EnumVerFn = unsafe { std::mem::transmute(ver_sym) };
            let mut v = 0u32;
            // SAFETY: `v` is a valid output u32.
            if unsafe { enum_ver(&mut v) } == 0 && v != 0 {
                let maj = (v >> 22) & 0x7F;
                let min = (v >> 12) & 0x3FF;
                let pat = v & 0xFFF;
                Some(format!("{maj}.{min}.{pat}"))
            } else {
                Some("1.0".to_string())
            }
        } else {
            Some("1.0".to_string())
        };

        // Check actual physical devices (prevents false positives when loader exists without ICD!).
        let mut dev_count = 0u32;
        #[repr(C)]
        struct VkAppInfo {
            s_type: u32,
            p_next: *const c_void,
            p_app_name: *const c_char,
            app_version: u32,
            p_engine_name: *const c_char,
            engine_version: u32,
            api_version: u32,
        }
        #[repr(C)]
        struct VkInstanceCreateInfo {
            s_type: u32,
            p_next: *const c_void,
            flags: u32,
            p_app_info: *const VkAppInfo,
            enabled_layer_count: u32,
            pp_enabled_layer_names: *const *const c_char,
            enabled_ext_count: u32,
            pp_enabled_ext_names: *const *const c_char,
        }

        // SAFETY: Lookup Vulkan instance entry points.
        let ci_sym = unsafe { GetProcAddress(module, c"vkCreateInstance".as_ptr()) };
        // SAFETY: Lookup Vulkan physical device enumerator.
        let epd_sym = unsafe { GetProcAddress(module, c"vkEnumeratePhysicalDevices".as_ptr()) };
        // SAFETY: Lookup Vulkan instance destroyer.
        let di_sym = unsafe { GetProcAddress(module, c"vkDestroyInstance".as_ptr()) };

        if !ci_sym.is_null() && !epd_sym.is_null() && !di_sym.is_null() {
            type CreateInstFn = unsafe extern "system" fn(
                *const VkInstanceCreateInfo,
                *const c_void,
                *mut *mut c_void,
            ) -> i32;
            type EnumPhysFn =
                unsafe extern "system" fn(*mut c_void, *mut u32, *mut *mut c_void) -> i32;
            type DestroyInstFn = unsafe extern "system" fn(*mut c_void, *const c_void);

            // SAFETY: Exact Vulkan loader ABI signatures.
            let create_inst: CreateInstFn = unsafe { std::mem::transmute(ci_sym) };
            // SAFETY: Exact Vulkan loader ABI signature.
            let enum_phys: EnumPhysFn = unsafe { std::mem::transmute(epd_sym) };
            // SAFETY: Exact Vulkan loader ABI signature.
            let destroy_inst: DestroyInstFn = unsafe { std::mem::transmute(di_sym) };

            let app_info = VkAppInfo {
                s_type: 0, // VK_STRUCTURE_TYPE_APPLICATION_INFO
                p_next: null(),
                p_app_name: c"SupportAnything".as_ptr(),
                app_version: 1,
                p_engine_name: c"SupportAnything".as_ptr(),
                engine_version: 1,
                api_version: 1 << 22, // 1.0 baseline probe
            };
            let inst_info = VkInstanceCreateInfo {
                s_type: 1, // VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO
                p_next: null(),
                flags: 0,
                p_app_info: &app_info,
                enabled_layer_count: 0,
                pp_enabled_layer_names: null(),
                enabled_ext_count: 0,
                pp_enabled_ext_names: null(),
            };
            let mut instance: *mut c_void = null_mut();
            // SAFETY: Valid instance descriptor & output pointer.
            if unsafe { create_inst(&inst_info, null(), &mut instance) } == 0 && !instance.is_null()
            {
                // SAFETY: Valid Vulkan instance & output count pointer.
                let rc = unsafe { enum_phys(instance, &mut dev_count, null_mut()) };
                if rc != 0 && rc != 5 {
                    dev_count = 0;
                }
                // SAFETY: Destroy temporary probe instance.
                unsafe { destroy_inst(instance, null()) };
            }
        }

        // SAFETY: Free Vulkan loader DLL handle.
        unsafe { FreeLibrary(module) };
        (true, api_version, dev_count)
    }
}

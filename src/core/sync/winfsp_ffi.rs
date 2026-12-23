#![cfg(windows)]
#![allow(dead_code, non_snake_case, clippy::type_complexity)]

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Mutex;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
};

pub type NtStatus = i32;

// Standard NTSTATUS codes
pub const STATUS_SUCCESS: NtStatus = 0x0000_0000;
pub const STATUS_END_OF_FILE: NtStatus = 0xC000_0011u32 as i32;
pub const STATUS_INVALID_PARAMETER: NtStatus = 0xC000_000Du32 as i32;
pub const STATUS_ACCESS_DENIED: NtStatus = 0xC000_0022u32 as i32;
pub const STATUS_OBJECT_NAME_NOT_FOUND: NtStatus = 0xC000_0034u32 as i32;
pub const STATUS_OBJECT_NAME_COLLISION: NtStatus = 0xC000_0035u32 as i32;
pub const STATUS_OBJECT_PATH_NOT_FOUND: NtStatus = 0xC000_003Au32 as i32;
pub const STATUS_MEDIA_WRITE_PROTECTED: NtStatus = 0xC000_00A2u32 as i32;
pub const STATUS_FILE_IS_A_DIRECTORY: NtStatus = 0xC000_00BAu32 as i32;
pub const STATUS_DIRECTORY_NOT_EMPTY: NtStatus = 0xC000_0101u32 as i32;
pub const STATUS_NOT_A_DIRECTORY: NtStatus = 0xC000_0103u32 as i32;
pub const STATUS_IO_DEVICE_ERROR: NtStatus = 0xC000_0185u32 as i32;

// Windows FILE_ATTRIBUTE_* flags
pub const FILE_ATTRIBUTE_READONLY: u32 = 0x0000_0001;
pub const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x0000_0010;
pub const FILE_ATTRIBUTE_ARCHIVE: u32 = 0x0000_0020;
pub const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
pub const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;

// WinFsp Cleanup flags
pub const FSP_CLEANUP_DELETE: u32 = 0x01;

// WinFsp CreateOptions flags
pub const FILE_DIRECTORY_FILE: u32 = 0x0000_0001;
pub const FILE_NON_DIRECTORY_FILE: u32 = 0x0000_0040;

// VolumeParams Flags0 bit masks
pub const VP_CASE_PRESERVED_NAMES: u32 = 1 << 1;
pub const VP_UNICODE_ON_DISK: u32 = 1 << 2;
pub const VP_READ_ONLY_VOLUME: u32 = 1 << 9;
pub const VP_POST_CLEANUP_WHEN_MODIFIED_ONLY: u32 = 1 << 10;
pub const VP_FLUSH_AND_PURGE_ON_CLEANUP: u32 = 1 << 14;
pub const VP_SUPPORTS_POSIX_UNLINK_RENAME: u32 = 1 << 29;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FspFsctlVolumeParams {
    pub version: u16,
    pub sector_size: u16,
    pub sectors_per_allocation_unit: u16,
    pub max_component_length: u16,
    pub volume_creation_time: u64,
    pub volume_serial_number: u32,
    pub transact_timeout: u32,
    pub irp_timeout: u32,
    pub irp_capacity: u32,
    pub file_info_timeout: u32,
    pub flags0: u32,
    pub prefix: [u16; 192],
    pub file_system_name: [u16; 16],
    pub flags1: u32,
    pub volume_info_timeout: u32,
    pub dir_info_timeout: u32,
    pub security_timeout: u32,
    pub stream_info_timeout: u32,
    pub ea_timeout: u32,
    pub fsext_control_code: u32,
    pub reserved32: [u32; 1],
    pub reserved64: [u64; 2],
}

const _: () = assert!(std::mem::size_of::<FspFsctlVolumeParams>() == 504);

impl Default for FspFsctlVolumeParams {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FspFsctlVolumeInfo {
    pub total_size: u64,
    pub free_size: u64,
    pub volume_label_length: u16,
    pub volume_label: [u16; 32],
}

const _: () = assert!(std::mem::size_of::<FspFsctlVolumeInfo>() == 88);

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FspFsctlFileInfo {
    pub file_attributes: u32,
    pub reparse_tag: u32,
    pub allocation_size: u64,
    pub file_size: u64,
    pub creation_time: u64,
    pub last_access_time: u64,
    pub last_write_time: u64,
    pub change_time: u64,
    pub index_number: u64,
    pub hard_links: u32,
    pub ea_size: u32,
}

const _: () = assert!(std::mem::size_of::<FspFsctlFileInfo>() == 72);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FspFsctlDirInfoHeader {
    pub size: u16,
    pub file_info: FspFsctlFileInfo,
    pub padding: [u8; 24],
}

const _: () = assert!(std::mem::size_of::<FspFsctlDirInfoHeader>() == 104);

/// Prefix of `FSP_FILE_SYSTEM` containing `Version` and `UserContext`.
#[repr(C)]
pub struct FspFileSystem {
    pub version: u16,
    pub user_context: *mut c_void,
}

#[repr(C)]
pub struct FspFileSystemInterface {
    pub get_volume_info: Option<
        unsafe extern "system" fn(*mut FspFileSystem, *mut FspFsctlVolumeInfo) -> NtStatus,
    >,
    pub set_volume_label: Option<
        unsafe extern "system" fn(*mut FspFileSystem, *mut u16, *mut FspFsctlVolumeInfo) -> NtStatus,
    >,
    pub get_security_by_name: Option<
        unsafe extern "system" fn(
            *mut FspFileSystem,
            *mut u16,
            *mut u32,
            *mut c_void,
            *mut usize,
        ) -> NtStatus,
    >,
    pub create: Option<
        unsafe extern "system" fn(
            *mut FspFileSystem,
            *mut u16,
            u32,
            u32,
            u32,
            *mut c_void,
            u64,
            *mut *mut c_void,
            *mut FspFsctlFileInfo,
        ) -> NtStatus,
    >,
    pub open: Option<
        unsafe extern "system" fn(
            *mut FspFileSystem,
            *mut u16,
            u32,
            u32,
            *mut *mut c_void,
            *mut FspFsctlFileInfo,
        ) -> NtStatus,
    >,
    pub overwrite: Option<
        unsafe extern "system" fn(
            *mut FspFileSystem,
            *mut c_void,
            u32,
            u8,
            u64,
            *mut FspFsctlFileInfo,
        ) -> NtStatus,
    >,
    pub cleanup: Option<unsafe extern "system" fn(*mut FspFileSystem, *mut c_void, *mut u16, u32)>,
    pub close: Option<unsafe extern "system" fn(*mut FspFileSystem, *mut c_void)>,
    pub read: Option<
        unsafe extern "system" fn(
            *mut FspFileSystem,
            *mut c_void,
            *mut c_void,
            u64,
            u32,
            *mut u32,
        ) -> NtStatus,
    >,
    pub write: Option<
        unsafe extern "system" fn(
            *mut FspFileSystem,
            *mut c_void,
            *mut c_void,
            u64,
            u32,
            u8,
            u8,
            *mut u32,
            *mut FspFsctlFileInfo,
        ) -> NtStatus,
    >,
    pub flush: Option<
        unsafe extern "system" fn(
            *mut FspFileSystem,
            *mut c_void,
            *mut FspFsctlFileInfo,
        ) -> NtStatus,
    >,
    pub get_file_info: Option<
        unsafe extern "system" fn(
            *mut FspFileSystem,
            *mut c_void,
            *mut FspFsctlFileInfo,
        ) -> NtStatus,
    >,
    pub set_basic_info: Option<
        unsafe extern "system" fn(
            *mut FspFileSystem,
            *mut c_void,
            u32,
            u64,
            u64,
            u64,
            u64,
            *mut FspFsctlFileInfo,
        ) -> NtStatus,
    >,
    pub set_file_size: Option<
        unsafe extern "system" fn(
            *mut FspFileSystem,
            *mut c_void,
            u64,
            u8,
            *mut FspFsctlFileInfo,
        ) -> NtStatus,
    >,
    pub can_delete: Option<
        unsafe extern "system" fn(*mut FspFileSystem, *mut c_void, *mut u16) -> NtStatus,
    >,
    pub rename: Option<
        unsafe extern "system" fn(
            *mut FspFileSystem,
            *mut c_void,
            *mut u16,
            *mut u16,
            u8,
        ) -> NtStatus,
    >,
    pub get_security: Option<
        unsafe extern "system" fn(
            *mut FspFileSystem,
            *mut c_void,
            *mut c_void,
            *mut usize,
        ) -> NtStatus,
    >,
    pub set_security: Option<
        unsafe extern "system" fn(*mut FspFileSystem, *mut c_void, u32, *mut c_void) -> NtStatus,
    >,
    pub read_directory: Option<
        unsafe extern "system" fn(
            *mut FspFileSystem,
            *mut c_void,
            *mut u16,
            *mut u16,
            *mut c_void,
            u32,
            *mut u32,
        ) -> NtStatus,
    >,
    pub resolve_reparse_points: *const c_void,
    pub get_reparse_point: *const c_void,
    pub set_reparse_point: *const c_void,
    pub delete_reparse_point: *const c_void,
    pub get_stream_info: *const c_void,
    pub get_dir_info_by_name: *const c_void,
    pub control: *const c_void,
    pub set_delete: Option<
        unsafe extern "system" fn(*mut FspFileSystem, *mut c_void, *mut u16, u8) -> NtStatus,
    >,
    pub create_ex: *const c_void,
    pub overwrite_ex: *const c_void,
    pub get_ea: *const c_void,
    pub set_ea: *const c_void,
    pub obsolete0: *const c_void,
    pub dispatcher_stopped: Option<unsafe extern "system" fn(*mut FspFileSystem, u8)>,
    pub reserved: [*const c_void; 31],
}

const _: () = assert!(
    std::mem::size_of::<FspFileSystemInterface>() == 64 * std::mem::size_of::<usize>()
);

unsafe impl Sync for FspFileSystemInterface {}
unsafe impl Send for FspFileSystemInterface {}

impl Default for FspFileSystemInterface {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

pub struct WinFspApi {
    pub preflight: unsafe extern "system" fn(*const u16, *const u16) -> NtStatus,
    pub create: unsafe extern "system" fn(
        *const u16,
        *const FspFsctlVolumeParams,
        *const FspFileSystemInterface,
        *mut *mut FspFileSystem,
    ) -> NtStatus,
    pub delete: unsafe extern "system" fn(*mut FspFileSystem),
    pub set_mount_point: unsafe extern "system" fn(*mut FspFileSystem, *const u16) -> NtStatus,
    pub start_dispatcher: unsafe extern "system" fn(*mut FspFileSystem, u32) -> NtStatus,
    pub stop_dispatcher: unsafe extern "system" fn(*mut FspFileSystem),
    pub add_dir_info:
        unsafe extern "system" fn(*const FspFsctlDirInfoHeader, *mut c_void, u32, *mut u32) -> u8,
}

unsafe impl Sync for WinFspApi {}
unsafe impl Send for WinFspApi {}

static WINFSP_CACHE: Mutex<Option<&'static WinFspApi>> = Mutex::new(None);

fn winfsp_dll_name() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "winfsp-a64.dll"
    } else if cfg!(target_arch = "x86") {
        "winfsp-x86.dll"
    } else {
        "winfsp-x64.dll"
    }
}

fn read_winfsp_install_dir_from_registry() -> Option<PathBuf> {
    let subkeys = ["SOFTWARE\\WOW6432Node\\WinFsp", "SOFTWARE\\WinFsp"];
    let val_name: Vec<u16> = "InstallDir".encode_utf16().chain(std::iter::once(0)).collect();

    for subkey in subkeys {
        let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let mut hkey: HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                subkey_w.as_ptr(),
                0,
                KEY_READ,
                &mut hkey,
            ) == 0
                && !hkey.is_null()
            {
                let mut buf = [0u16; 512];
                let mut buf_bytes = (buf.len() * 2) as u32;
                let mut reg_type = 0u32;
                let rc = RegQueryValueExW(
                    hkey,
                    val_name.as_ptr(),
                    std::ptr::null(),
                    &mut reg_type,
                    buf.as_mut_ptr() as *mut u8,
                    &mut buf_bytes,
                );
                RegCloseKey(hkey);
                if rc == 0 && reg_type == REG_SZ && buf_bytes >= 2 {
                    let wchar_len = (buf_bytes as usize) / 2;
                    let end = buf[..wchar_len]
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(wchar_len);
                    let s = String::from_utf16_lossy(&buf[..end]);
                    if !s.trim().is_empty() {
                        return Some(PathBuf::from(s));
                    }
                }
            }
        }
    }
    None
}

fn candidate_dll_paths() -> Vec<String> {
    let dll = winfsp_dll_name();
    let mut out = Vec::new();
    if let Some(install_dir) = read_winfsp_install_dir_from_registry() {
        out.push(install_dir.join("bin").join(dll).to_string_lossy().to_string());
    }
    out.push(format!("C:\\Program Files (x86)\\WinFsp\\bin\\{dll}"));
    out.push(format!("C:\\Program Files\\WinFsp\\bin\\{dll}"));
    out.push(dll.to_string());
    out
}

pub fn is_winfsp_installed() -> bool {
    if let Ok(g) = WINFSP_CACHE.lock()
        && g.is_some() {
            return true;
        }
    for path in candidate_dll_paths() {
        if path.contains('\\') && std::path::Path::new(&path).exists() {
            return true;
        }
    }
    WinFspApi::load().is_ok()
}

impl WinFspApi {
    pub fn load() -> Result<&'static WinFspApi, String> {
        if let Ok(g) = WINFSP_CACHE.lock()
            && let Some(api) = *g {
                return Ok(api);
            }

        let mut hmod = std::ptr::null_mut();
        for cand in candidate_dll_paths() {
            let wide: Vec<u16> = cand.encode_utf16().chain(std::iter::once(0)).collect();
            let h = unsafe { LoadLibraryW(wide.as_ptr()) };
            if !h.is_null() {
                hmod = h;
                break;
            }
        }

        if hmod.is_null() {
            return Err(
                "Driver WinFsp no instalado. Instala WinFsp (incluido en el instalador de SharedxAI) para montar discos virtuales bajo demanda."
                    .to_string(),
            );
        }

        unsafe {
            macro_rules! load_sym {
                ($name:literal, $ty:ty) => {{
                    let ptr = GetProcAddress(hmod, concat!($name, "\0").as_ptr());
                    if ptr.is_none() {
                        return Err(format!("WinFsp DLL inválida: falta símbolo {}", $name));
                    }
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(ptr.unwrap())
                }};
            }

            let api = Box::leak(Box::new(WinFspApi {
                preflight: load_sym!(
                    "FspFileSystemPreflight",
                    unsafe extern "system" fn(*const u16, *const u16) -> NtStatus
                ),
                create: load_sym!(
                    "FspFileSystemCreate",
                    unsafe extern "system" fn(
                        *const u16,
                        *const FspFsctlVolumeParams,
                        *const FspFileSystemInterface,
                        *mut *mut FspFileSystem,
                    ) -> NtStatus
                ),
                delete: load_sym!(
                    "FspFileSystemDelete",
                    unsafe extern "system" fn(*mut FspFileSystem)
                ),
                set_mount_point: load_sym!(
                    "FspFileSystemSetMountPoint",
                    unsafe extern "system" fn(*mut FspFileSystem, *const u16) -> NtStatus
                ),
                start_dispatcher: load_sym!(
                    "FspFileSystemStartDispatcher",
                    unsafe extern "system" fn(*mut FspFileSystem, u32) -> NtStatus
                ),
                stop_dispatcher: load_sym!(
                    "FspFileSystemStopDispatcher",
                    unsafe extern "system" fn(*mut FspFileSystem)
                ),
                add_dir_info: load_sym!(
                    "FspFileSystemAddDirInfo",
                    unsafe extern "system" fn(
                        *const FspFsctlDirInfoHeader,
                        *mut c_void,
                        u32,
                        *mut u32,
                    ) -> u8
                ),
            }));

            if let Ok(mut g) = WINFSP_CACHE.lock() {
                *g = Some(api);
            }
            Ok(api)
        }
    }
}

pub fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub unsafe fn wide_ptr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe {
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        String::from_utf16_lossy(slice)
    }
}

/// Converts Unix epoch milliseconds to Windows FILETIME (100-ns intervals since 1601-01-01).
pub fn unix_ms_to_filetime(ms: u64) -> u64 {
    const EPOCH_DIFF_SECS: u64 = 11_644_473_600;
    if ms == 0 {
        return EPOCH_DIFF_SECS * 10_000_000;
    }
    (ms / 1000 + EPOCH_DIFF_SECS) * 10_000_000 + (ms % 1000) * 10_000
}

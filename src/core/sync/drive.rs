use std::path::Path;

/// Devuelve las letras de unidad libres en Windows (en orden preferido S..Z, luego G..R).
#[cfg(windows)]
pub fn available_drive_letters() -> Vec<char> {
    use windows_sys::Win32::Storage::FileSystem::GetLogicalDrives;
    let mask = unsafe { GetLogicalDrives() };
    let mut preferred: Vec<char> = ('S'..='Z').collect();
    preferred.extend('G'..='R');
    preferred.extend('D'..='F');
    preferred
        .into_iter()
        .filter(|&ch| {
            let bit = (ch as u32) - ('A' as u32);
            (mask & (1u32 << bit)) == 0
        })
        .collect()
}

#[cfg(not(windows))]
pub fn available_drive_letters() -> Vec<char> {
    vec!['S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z']
}

pub fn pick_free_drive_letter() -> Option<char> {
    available_drive_letters().into_iter().next()
}

/// Monta `target_dir` como una unidad de disco virtual en Windows (p. ej. `S:`) usando `DefineDosDeviceW`.
#[cfg(windows)]
pub fn mount_virtual_drive(letter: char, target_dir: &Path, label: &str) -> Result<(), String> {
    use windows_sys::Win32::Storage::FileSystem::DefineDosDeviceW;

    let _ = std::fs::create_dir_all(target_dir);
    let drive_name = format!("{}:", letter.to_ascii_uppercase());
    let target_str = target_dir.to_string_lossy().to_string();

    // Limpiar posible mapeo previo de la misma letra
    let _ = unmount_virtual_drive(letter);

    let dev_wide: Vec<u16> = drive_name.encode_utf16().chain(std::iter::once(0)).collect();
    let tgt_wide: Vec<u16> = target_str.encode_utf16().chain(std::iter::once(0)).collect();

    let ok = unsafe { DefineDosDeviceW(0, dev_wide.as_ptr(), tgt_wide.as_ptr()) };
    if ok == 0 {
        return Err(format!(
            "No se pudo montar la unidad {drive_name} (error Win32)."
        ));
    }

    set_drive_explorer_label(letter, label);
    Ok(())
}

#[cfg(not(windows))]
pub fn mount_virtual_drive(_letter: char, target_dir: &Path, _label: &str) -> Result<(), String> {
    std::fs::create_dir_all(target_dir).map_err(|e| format!("Error creando caché: {e}"))
}

/// Desmonta la unidad virtual creada con `DefineDosDeviceW`.
#[cfg(windows)]
pub fn unmount_virtual_drive(letter: char) -> Result<(), String> {
    use windows_sys::Win32::Storage::FileSystem::{
        DefineDosDeviceW, DDD_REMOVE_DEFINITION,
    };

    let drive_name = format!("{}:", letter.to_ascii_uppercase());
    let dev_wide: Vec<u16> = drive_name.encode_utf16().chain(std::iter::once(0)).collect();
    let _ = unsafe { DefineDosDeviceW(DDD_REMOVE_DEFINITION, dev_wide.as_ptr(), std::ptr::null()) };
    Ok(())
}

#[cfg(not(windows))]
pub fn unmount_virtual_drive(_letter: char) -> Result<(), String> {
    Ok(())
}

/// Asigna el nombre visible (etiqueta) de la unidad en el Explorador de Windows.
#[cfg(windows)]
pub fn set_drive_explorer_label(letter: char, label: &str) {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_SZ,
    };

    let upper = letter.to_ascii_uppercase();
    let clean_label = label.trim();
    if clean_label.is_empty() {
        return;
    }

    // 1) Explorer\DriveIcons\<X>\DefaultLabel
    let subkey = format!(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\DriveIcons\\{upper}\\DefaultLabel"
    );
    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let val_w: Vec<u16> = clean_label.encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey_w.as_ptr(),
            0,
            std::ptr::null_mut(),
            0,
            KEY_WRITE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        );
        if rc == 0 && !hkey.is_null() {
            let empty_name: [u16; 1] = [0];
            let _ = RegSetValueExW(
                hkey,
                empty_name.as_ptr(),
                0,
                REG_SZ,
                val_w.as_ptr() as *const u8,
                (val_w.len() * 2) as u32,
            );
            RegCloseKey(hkey);
        }
    }
}

#[cfg(not(windows))]
pub fn set_drive_explorer_label(_letter: char, _label: &str) {}

/// Abre la unidad virtual (o la carpeta de caché como respaldo) en el explorador del sistema.
pub fn open_sync_drive(letter: Option<char>, cache_dir: &Path) {
    if let Some(ch) = letter {
        let root = format!("{}:\\", ch.to_ascii_uppercase());
        if Path::new(&root).exists() {
            let _ = open::that(&root);
            return;
        }
    }
    let _ = open::that(cache_dir);
}

/// Detecta el nombre de esta computadora y su sistema operativo.
pub fn local_computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "PC-Local".to_string())
}

pub fn local_os_label() -> String {
    if cfg!(target_os = "windows") {
        "Windows".to_string()
    } else if cfg!(target_os = "macos") {
        "macOS".to_string()
    } else {
        "Linux".to_string()
    }
}

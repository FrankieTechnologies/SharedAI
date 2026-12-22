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
#[allow(dead_code)]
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

#[cfg(windows)]
pub fn is_winfsp_installed() -> bool {
    crate::core::sync::winfsp_ffi::is_winfsp_installed()
}

#[cfg(not(windows))]
pub fn is_winfsp_installed() -> bool {
    false
}

pub const WINFSP_VERSION: &str = "2.2.26323";
pub const WINFSP_MSI_URL: &str =
    "https://github.com/winfsp/winfsp/releases/download/v2.2/winfsp-2.2.26323.msi";
pub const WINFSP_MSI_SHA256: &str =
    "36ce01f9eedbbe6842b7fb4bedc79d7d4f71983e8aceb6877b46a07b331c7e19";

#[cfg(windows)]
fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in hash {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Descarga (si hace falta) el MSI oficial de WinFsp, verifica su SHA-256 y lo instala
/// mediante `msiexec` solicitando elevación UAC una sola vez.
#[cfg(windows)]
pub async fn download_and_install_winfsp() -> Result<String, String> {
    use std::path::PathBuf;
    use std::time::Duration;

    if is_winfsp_installed() {
        return Ok("WinFsp ya está instalado.".to_string());
    }

    // 1. Buscar un MSI local junto al ejecutable (útil si el usuario distribuye el MSI junto al portable)
    let local_msi: Option<PathBuf> = std::env::current_exe().ok().and_then(|exe| {
        let dir = exe.parent()?;
        for name in [format!("winfsp-{WINFSP_VERSION}.msi"), "winfsp.msi".to_string()] {
            let cand = dir.join(name);
            if cand.is_file() {
                if let Ok(bytes) = std::fs::read(&cand) {
                    if sha256_hex(&bytes) == WINFSP_MSI_SHA256 {
                        return Some(cand);
                    }
                }
            }
        }
        None
    });

    let (msi_path, cleanup_temp) = if let Some(p) = local_msi {
        (p, false)
    } else {
        let temp_path = std::env::temp_dir().join(format!("sharedxai-winfsp-{WINFSP_VERSION}.msi"));
        let already_valid = std::fs::read(&temp_path)
            .map(|b| sha256_hex(&b) == WINFSP_MSI_SHA256)
            .unwrap_or(false);

        if !already_valid {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(120))
                .user_agent("SharedxAI")
                .build()
                .map_err(|e| format!("Error iniciando cliente HTTP: {e}"))?;

            let resp = client
                .get(WINFSP_MSI_URL)
                .send()
                .await
                .map_err(|e| format!("No se pudo descargar WinFsp: {e}"))?;

            if !resp.status().is_success() {
                return Err(format!(
                    "Descarga de WinFsp falló (HTTP {}).",
                    resp.status().as_u16()
                ));
            }

            let bytes = resp
                .bytes()
                .await
                .map_err(|e| format!("Error leyendo descarga de WinFsp: {e}"))?;

            let actual = sha256_hex(&bytes);
            if actual != WINFSP_MSI_SHA256 {
                return Err(format!(
                    "Verificación SHA-256 inválida para WinFsp (obtenido {actual})."
                ));
            }

            std::fs::write(&temp_path, &bytes)
                .map_err(|e| format!("No se pudo guardar el instalador temporal: {e}"))?;
        }
        (temp_path, true)
    };

    // 2. Ejecutar msiexec con barra de progreso básica (/qb!) para que Windows muestre UAC una sola vez
    let msi_for_run = msi_path.clone();
    let status_res = tokio::task::spawn_blocking(move || {
        std::process::Command::new("msiexec.exe")
            .arg("/i")
            .arg(&msi_for_run)
            .arg("/qb!")
            .arg("/norestart")
            .arg("ADDLOCAL=Core")
            .status()
    })
    .await
    .map_err(|e| format!("Error esperando a msiexec: {e}"))?;

    if cleanup_temp {
        let _ = std::fs::remove_file(&msi_path);
    }

    let status = status_res.map_err(|e| format!("No se pudo lanzar msiexec: {e}"))?;
    let code = status.code().unwrap_or(-1);
    match code {
        0 | 3010 => {
            if is_winfsp_installed() {
                Ok("WinFsp instalado correctamente.".to_string())
            } else {
                Ok("WinFsp instalado. Si la unidad no aparece aún, reinicia Windows.".to_string())
            }
        }
        1602 => Err("Instalación cancelada por el usuario.".to_string()),
        _ => Err(format!(
            "El instalador de WinFsp terminó con código {code}."
        )),
    }
}

#[cfg(not(windows))]
pub async fn download_and_install_winfsp() -> Result<String, String> {
    Err("WinFsp solo aplica en Windows.".to_string())
}

/// Registra en HKCU las opciones del menú contextual del Explorador de Windows:
/// - "Mantener en offline (SharedxAI)"
/// - "Liberar espacio (SharedxAI)"
///
/// No requiere permisos de administrador.
#[cfg(windows)]
pub fn register_explorer_context_menu() {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_SZ,
    };

    let Ok(exe_path) = std::env::current_exe() else {
        return;
    };
    let exe_str = exe_path.to_string_lossy().to_string();
    let icon_val = format!("\"{exe_str}\",0");

    let entries = [
        (
            "SharedxAISyncPin",
            "Mantener en offline (SharedxAI)",
            format!("\"{exe_str}\" --sync-pin \"%1\""),
        ),
        (
            "SharedxAISyncUnpin",
            "Liberar espacio (SharedxAI)",
            format!("\"{exe_str}\" --sync-unpin \"%1\""),
        ),
    ];

    let targets = [
        "Software\\Classes\\*\\shell",
        "Software\\Classes\\Directory\\shell",
    ];

    let set_reg_sz = |subkey: &str, name: &str, value: &str| {
        let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
        let name_w: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let val_w: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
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
                let _ = RegSetValueExW(
                    hkey,
                    name_w.as_ptr(),
                    0,
                    REG_SZ,
                    val_w.as_ptr() as *const u8,
                    (val_w.len() * 2) as u32,
                );
                RegCloseKey(hkey);
            }
        }
    };

    for base in targets {
        for (key_name, label, cmd) in &entries {
            let verb_key = format!("{base}\\{key_name}");
            let cmd_key = format!("{verb_key}\\command");
            set_reg_sz(&verb_key, "", label);
            set_reg_sz(&verb_key, "Icon", &icon_val);
            set_reg_sz(&cmd_key, "", cmd);
        }
    }
}

#[cfg(not(windows))]
pub fn register_explorer_context_menu() {}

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

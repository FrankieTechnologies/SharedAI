#[cfg(windows)]
pub fn detect_windows_dark_mode() -> bool {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, KEY_READ,
    };
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let valname: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    unsafe {
        let mut hkey = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return true;
        }
        let mut data: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let rc = RegQueryValueExW(
            hkey,
            valname.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut u8,
            &mut size,
        );
        RegCloseKey(hkey);
        if rc == 0 {
            data == 0
        } else {
            true
        }
    }
}

#[cfg(not(windows))]
pub fn detect_windows_dark_mode() -> bool {
    true
}

#[cfg(windows)]
pub fn apply_win32_dwm_to_title(title: &str, border_rgb: (u8, u8, u8), is_dark: bool) {
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;

    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
        if hwnd.is_null() {
            return;
        }
        let dark_val: i32 = if is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let colorref: u32 =
            (border_rgb.0 as u32) | ((border_rgb.1 as u32) << 8) | ((border_rgb.2 as u32) << 16);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            &colorref as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn apply_win32_dwm_to_title(_title: &str, _border_rgb: (u8, u8, u8), _is_dark: bool) {}

#[cfg(windows)]
pub fn read_windows_accent_hex() -> String {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, KEY_READ,
    };

    static CACHE: OnceLock<Mutex<Option<(Instant, String)>>> = OnceLock::new();
    let lock = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        let now = Instant::now();
        if let Some((ts, ref cached)) = *guard {
            if now.duration_since(ts) < Duration::from_secs(2) {
                return cached.clone();
            }
        }
        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\DWM\0"
            .encode_utf16()
            .collect();
        let valname: Vec<u16> = "AccentColor\0".encode_utf16().collect();
        let mut hex = "#3B82F6".to_string();
        unsafe {
            let mut hkey = std::ptr::null_mut();
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) == 0 {
                let mut abgr: u32 = 0;
                let mut size: u32 = std::mem::size_of::<u32>() as u32;
                let rc = RegQueryValueExW(
                    hkey,
                    valname.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    &mut abgr as *mut u32 as *mut u8,
                    &mut size,
                );
                RegCloseKey(hkey);
                if rc == 0 {
                    let r = (abgr & 0xFF) as u8;
                    let g = ((abgr >> 8) & 0xFF) as u8;
                    let b = ((abgr >> 16) & 0xFF) as u8;
                    hex = format!("#{:02X}{:02X}{:02X}", r, g, b);
                }
            }
        }
        *guard = Some((now, hex.clone()));
        return hex;
    }
    "#3B82F6".to_string()
}

#[cfg(not(windows))]
pub fn read_windows_accent_hex() -> String {
    "#3B82F6".to_string()
}

#[cfg(windows)]
pub fn hide_window_win32(title: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, ShowWindow, SW_HIDE};
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

#[cfg(not(windows))]
pub fn hide_window_win32(_title: &str) {}

#[cfg(windows)]
pub fn restore_main_window_win32(title: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_SHOW);
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(windows))]
pub fn restore_main_window_win32(_title: &str) {}

#[cfg(windows)]
fn find_hwnd_by_title(title: &str) -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) }
}

#[cfg(windows)]
unsafe fn set_dwm_bool_attr(hwnd: windows_sys::Win32::Foundation::HWND, attr: u32, val: bool) {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    let flag: i32 = if val { 1 } else { 0 };
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            attr,
            &flag as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        )
    };
}

/// Configura el popup del tray con `WS_EX_NOACTIVATE` y `WS_EX_TOOLWINDOW` para que nunca
/// robe el foco de la bandeja de Windows (`^`) al abrirse o recibir clics.
#[cfg(windows)]
pub fn configure_tray_popup_win32(title: &str) {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DWMWA_TRANSITIONS_FORCEDISABLED};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, IsWindowVisible, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_APPWINDOW,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    };
    let hwnd = find_hwnd_by_title(title);
    if hwnd.is_null() {
        return;
    }
    unsafe {
        set_dwm_bool_attr(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED as u32, true);
        if IsWindowVisible(hwnd) == 0 {
            set_dwm_bool_attr(hwnd, DWMWA_CLOAK as u32, true);
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let desired = (ex & !(WS_EX_APPWINDOW as isize))
            | (WS_EX_NOACTIVATE as isize)
            | (WS_EX_TOOLWINDOW as isize)
            | (WS_EX_TOPMOST as isize);
        if desired != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
        }
    }
}

#[cfg(not(windows))]
pub fn configure_tray_popup_win32(_title: &str) {}

/// Quita `DWMWA_CLOAK` una vez completado el primer `swap_buffers` y opcionalmente enfoca la ventana.
#[cfg(windows)]
pub fn uncloak_window_win32(title: &str, focus: bool) {
    use windows_sys::Win32::Graphics::Dwm::DWMWA_CLOAK;
    use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    let hwnd = find_hwnd_by_title(title);
    if hwnd.is_null() {
        return;
    }
    unsafe {
        set_dwm_bool_attr(hwnd, DWMWA_CLOAK as u32, false);
        if focus {
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(windows))]
pub fn uncloak_window_win32(_title: &str, _focus: bool) {}

/// Muestra y posiciona el popup del tray sin activar ventana (`SWP_NOACTIVATE`).
/// Cuando `cloak_before_show` es `true`, permanece invisible mediante `DWMWA_CLOAK` hasta el
/// primer `swap_buffers` para evitar cualquier destello al abrir.
#[cfg(windows)]
pub fn show_tray_popup_at_win32(
    title: &str,
    click_x_px: i32,
    click_y_px: i32,
    w_logical: f32,
    h_logical: f32,
    ppp: f32,
    cloak_before_show: bool,
) -> Option<(f32, f32)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Dwm::DWMWA_CLOAK;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_SHOWWINDOW,
    };
    let ppp = ppp.max(1.0);
    let w_px = (w_logical * ppp).round().max(100.0) as i32;
    let h_px = (h_logical * ppp).round().max(100.0) as i32;

    let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let pt = POINT {
        x: click_x_px,
        y: click_y_px,
    };
    let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    let (wl, wt, wr, wb) = if !hmon.is_null() && unsafe { GetMonitorInfoW(hmon, &mut mi) } != 0 {
        (
            mi.rcWork.left,
            mi.rcWork.top,
            mi.rcWork.right,
            mi.rcWork.bottom,
        )
    } else {
        (0, 0, 1920, 1040)
    };

    let pad = (8.0 * ppp).round() as i32;
    let gap = (10.0 * ppp).round() as i32;
    let x_px = (click_x_px - w_px + (18.0 * ppp).round() as i32)
        .clamp(wl + pad, (wr - w_px - pad).max(wl + pad));
    let mid_y = wt + (wb - wt) / 2;
    let raw_y = if click_y_px >= mid_y {
        click_y_px - h_px - gap
    } else {
        click_y_px + gap
    };
    let y_px = raw_y.clamp(wt + pad, (wb - h_px - pad).max(wt + pad));

    let hwnd = find_hwnd_by_title(title);
    if !hwnd.is_null() {
        configure_tray_popup_win32(title);
        unsafe {
            if cloak_before_show {
                set_dwm_bool_attr(hwnd, DWMWA_CLOAK as u32, true);
            }
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                x_px,
                y_px,
                w_px,
                h_px,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            );
        }
    }

    Some((x_px as f32 / ppp, y_px as f32 / ppp))
}

#[cfg(not(windows))]
#[allow(clippy::too_many_arguments)]
pub fn show_tray_popup_at_win32(
    _title: &str,
    _click_x_px: i32,
    _click_y_px: i32,
    _w_logical: f32,
    _h_logical: f32,
    _ppp: f32,
    _cloak_before_show: bool,
) -> Option<(f32, f32)> {
    None
}

#[cfg(windows)]
pub fn hide_tray_popup_win32(title: &str) {
    use windows_sys::Win32::Graphics::Dwm::DWMWA_CLOAK;
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    let hwnd = find_hwnd_by_title(title);
    if !hwnd.is_null() {
        unsafe {
            set_dwm_bool_attr(hwnd, DWMWA_CLOAK as u32, true);
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

#[cfg(not(windows))]
pub fn hide_tray_popup_win32(_title: &str) {}

#[cfg(windows)]
pub fn is_cursor_in_window_win32(title: &str) -> bool {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetWindowRect, IsWindowVisible,
    };
    let hwnd = find_hwnd_by_title(title);
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        if IsWindowVisible(hwnd) == 0 {
            return false;
        }
        let mut pt: POINT = std::mem::zeroed();
        let mut rect: RECT = std::mem::zeroed();
        if GetCursorPos(&mut pt) == 0 || GetWindowRect(hwnd, &mut rect) == 0 {
            return false;
        }
        pt.x >= rect.left && pt.x <= rect.right && pt.y >= rect.top && pt.y <= rect.bottom
    }
}

#[cfg(not(windows))]
pub fn is_cursor_in_window_win32(_title: &str) -> bool {
    false
}

#[cfg(windows)]
pub fn current_tray_input_mask_win32() -> u8 {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
    };
    unsafe {
        let mut mask = 0u8;
        if (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000) != 0 {
            mask |= 0b0001;
        }
        if (GetAsyncKeyState(VK_RBUTTON as i32) as u16 & 0x8000) != 0 {
            mask |= 0b0010;
        }
        if (GetAsyncKeyState(VK_MBUTTON as i32) as u16 & 0x8000) != 0 {
            mask |= 0b0100;
        }
        if (GetAsyncKeyState(VK_ESCAPE as i32) as u16 & 0x8000) != 0 {
            mask |= 0b1000;
        }
        mask
    }
}

#[cfg(not(windows))]
pub fn current_tray_input_mask_win32() -> u8 {
    0
}

#[cfg(windows)]
pub fn poll_tray_input_edges_win32(prev_mask: &mut u8) -> (bool, bool) {
    let cur = current_tray_input_mask_win32();
    let rising = cur & !*prev_mask;
    *prev_mask = cur;
    let mouse_down = (rising & 0b0111) != 0;
    let esc_down = (rising & 0b1000) != 0;
    (mouse_down, esc_down)
}

#[cfg(not(windows))]
pub fn poll_tray_input_edges_win32(_prev_mask: &mut u8) -> (bool, bool) {
    (false, false)
}

#[cfg(windows)]
pub fn is_windows_autostart_enabled(value_name: &str) -> bool {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, KEY_READ,
    };
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let valname: Vec<u16> = value_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut hkey = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let mut size: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            valname.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        );
        RegCloseKey(hkey);
        rc == 0 && size > 0
    }
}

#[cfg(not(windows))]
pub fn is_windows_autostart_enabled(_value_name: &str) -> bool {
    false
}

#[cfg(windows)]
pub fn set_windows_autostart(value_name: &str, enabled: bool) -> bool {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let valname: Vec<u16> = value_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut hkey = std::ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        ) != 0
        {
            return false;
        }
        let ok = if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\" --background", exe.display());
                let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
                RegSetValueExW(
                    hkey,
                    valname.as_ptr(),
                    0,
                    REG_SZ,
                    wide.as_ptr() as *const u8,
                    (wide.len() * 2) as u32,
                ) == 0
            } else {
                false
            }
        } else {
            let rc = RegDeleteValueW(hkey, valname.as_ptr());
            rc == 0 || rc == 2 // ERROR_FILE_NOT_FOUND
        };
        RegCloseKey(hkey);
        ok
    }
}

#[cfg(not(windows))]
pub fn set_windows_autostart(_value_name: &str, _enabled: bool) -> bool {
    false
}

/// Genera un icono RGBA 32×32 temporal (cuadrado redondeado azul con símbolo de nodos)
/// para la ventana y la bandeja del sistema mientras se empaqueta un `.ico` definitivo.
pub fn build_placeholder_icon_rgba() -> Vec<u8> {
    let w = 32usize;
    let h = 32usize;
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = (fx - 16.0).abs() - 10.0;
            let dy = (fy - 16.0).abs() - 10.0;
            let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - 5.0;
            if dist <= 0.0 {
                // Fondo azul acento (#3B82F6)
                let idx = (y * w + x) * 4;
                rgba[idx] = 59;
                rgba[idx + 1] = 130;
                rgba[idx + 2] = 246;
                rgba[idx + 3] = 255;

                // Tres nodos de compartir en blanco
                let d1 = (fx - 11.0).hypot(fy - 16.0);
                let d2 = (fx - 21.0).hypot(fy - 10.5);
                let d3 = (fx - 21.0).hypot(fy - 21.5);
                if d1 <= 2.6 || d2 <= 2.6 || d3 <= 2.6 {
                    rgba[idx] = 255;
                    rgba[idx + 1] = 255;
                    rgba[idx + 2] = 255;
                }
            }
        }
    }
    rgba
}

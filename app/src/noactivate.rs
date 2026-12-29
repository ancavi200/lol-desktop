//! Evita que el overlay le quite el foco al juego. Solo cambia nuestra propia
//! ventana: no toca el proceso del juego.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, MA_NOACTIVATE, SetWindowLongPtrW, WM_MOUSEACTIVATE,
            WS_EX_NOACTIVATE,
        },
    },
};

/// GPUI pide activarse en cada clic; aquí se responde que no.
unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if message == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as LRESULT;
    }
    // SAFETY: se reenvían los mismos argumentos que entregó Windows.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

/// Hay que llamarla desde el hilo que creó la ventana.
pub fn apply(window: &impl HasWindowHandle) -> anyhow::Result<()> {
    let handle = window
        .window_handle()
        .map_err(|error| anyhow::anyhow!("sin acceso a la ventana: {error}"))?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        anyhow::bail!("la ventana no es de Windows");
    };
    let hwnd = handle.hwnd.get() as HWND;
    // SAFETY: `hwnd` es una ventana nuestra, viva mientras dura la llamada.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_NOACTIVATE as isize);
        anyhow::ensure!(
            SetWindowSubclass(hwnd, Some(procedure), 1, 0) != 0,
            "Windows no permitió ajustar la ventana"
        );
    }
    Ok(())
}

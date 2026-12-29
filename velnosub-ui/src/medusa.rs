//! Aegisub "Medusa kipi" (genel kısayolları aç/kapat): kip açıkken sayı tuş
//! takımı, metin yazılırken de zamanlama komutlarını çalıştırır. egui tuş
//! takımını üst sıradaki rakamlardan ayırmadığından Windows iletisi dinlenir.

use std::sync::Mutex;

/// Basılan tuş takımı tuşları: `(sanal tuş, genişletilmiş mi)`.
static BASILANLAR: Mutex<Vec<(u16, bool)>> = Mutex::new(Vec::new());

/// Aegisub `default_hotkey.json` "Always" bölümü.
pub(crate) fn komut(tus: u16, genisletilmis: bool) -> Option<&'static str> {
	Some(match (tus, genisletilmis) {
		(0x0D, true) => "audio/commit",
		(0x60, _) => "grid/line/prev",
		(0x61, _) => "audio/play/selection/before",
		(0x62, _) => "grid/line/next",
		(0x63, _) => "audio/play/selection/after",
		(0x64, _) => "time/start/decrease",
		(0x65, _) => "audio/play/selection",
		(0x66, _) => "time/start/increase",
		(0x67, _) => "time/length/decrease",
		(0x68, _) => "audio/stop",
		(0x69, _) => "time/length/increase",
		_ => return None,
	})
}

/// Son kareden beri basılan tuş takımı tuşları.
pub(crate) fn al() -> Vec<(u16, bool)> {
	BASILANLAR.lock().map(|mut liste| std::mem::take(&mut *liste)).unwrap_or_default()
}

/// Olay döngüsüne tuş dinleyicisini ekler; iletiyi tüketmez.
#[cfg(windows)]
pub(crate) fn dinle(secenekler: &mut eframe::NativeOptions) {
	secenekler.event_loop_builder = Some(Box::new(|kurucu| {
		use winit::platform::windows::EventLoopBuilderExtWindows;
		kurucu.with_msg_hook(|ileti| {
			use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, WM_KEYDOWN};
			// SAFETY: winit kancaya geçerli bir `MSG` adresi verir.
			let ileti = unsafe { &*ileti.cast::<MSG>() };
			if ileti.message == WM_KEYDOWN {
				let tus = ileti.wParam as u16;
				let genisletilmis = ileti.lParam & (1 << 24) != 0;
				if komut(tus, genisletilmis).is_some() {
					if let Ok(mut liste) = BASILANLAR.lock() { liste.push((tus, genisletilmis)); }
				}
			}
			false
		});
	}));
}

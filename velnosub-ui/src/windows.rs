use std::{ffi::CString, io, path::{Path, PathBuf}};
use windows_sys::Win32::{
	UI::Controls::Dialogs::{
		CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OPENFILENAMEW,
		OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST,
	},
	UI::Input::KeyboardAndMouse::GetActiveWindow,
	UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR},
};

/// Birincil ekranın çalışma alanı (görev çubuğu hariç), mantıksal noktalar.
/// Pencerenin ilk boyutunu ekrana sığdırmak için kullanılır; alınamazsa `None`.
pub(crate) fn calisma_alani() -> Option<[f32; 2]> {
	use windows_sys::Win32::{Foundation::RECT, UI::HiDpi::GetDpiForSystem, UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA}};
	let mut alan = RECT { left: 0, top: 0, right: 0, bottom: 0 };
	let tamam = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut alan as *mut RECT).cast(), 0) };
	if tamam == 0 {
		return None;
	}
	// DPI'a duyarsız süreçte hem alan hem DPI sanallaşır; ikisi tutarlı kaldığından oran doğrudur.
	let olcek = (unsafe { GetDpiForSystem() } as f32 / 96.0).max(1.0);
	Some([(alan.right - alan.left) as f32 / olcek, (alan.bottom - alan.top) as f32 / olcek])
}

extern "C" {
	fn velnosub_abi_set_environment(name: *const std::ffi::c_char, value: *const std::ffi::c_char) -> i32;
}

pub(crate) fn prepare() -> io::Result<()> {
	let exe = std::env::current_exe()?;
	let bundle = exe.parent().ok_or_else(|| io::Error::other("Velnosub dizini bulunamadı"))?;
	let state = if bundle.join("portable.flag").exists() {
		bundle.to_path_buf()
	} else {
		PathBuf::from(std::env::var_os("APPDATA")
			.ok_or_else(|| io::Error::other("APPDATA bulunamadı"))?).join("Velnosub")
	};
	let cache = state.join("cache");
	let modules = state.join("automation/include");
	let scripts = state.join("automation/autoload");
	for path in [&cache, &modules, &scripts] { std::fs::create_dir_all(path)?; }
	for (name, path) in [
		("VELNOSUB_CONFIG_JSON", bundle.join("default_config.json")),
		("VELNOSUB_UI_JSON", state.join("velnosub-ui.json")),
		("VELNOSUB_USER_DIR", state),
		("VELNOSUB_CACHE", cache),
		("VELNOSUB_MODULE_DIR", modules),
		("VELNOSUB_SCRIPT_DIR", scripts),
		("VELNOSUB_DATA_DIR", bundle.to_path_buf()),
		("VELNOSUB_AEGIINC", bundle.join("automation/include")),
		("VELNOSUB_FONT", bundle.join("DejaVuSans.ttf")),
	] {
		if std::env::var_os(name).is_none() {
			let native_name = CString::new(name).unwrap();
			let native_path = CString::new(path.to_string_lossy().as_bytes())?;
			if unsafe { velnosub_abi_set_environment(native_name.as_ptr(), native_path.as_ptr()) } != 0 {
				return Err(io::Error::other(format!("Ortam değişkeni ayarlanamadı ({name})")));
			}
			std::env::set_var(name, path);
		}
	}
	Ok(())
}

pub(crate) fn error(message: &str) {
	let text: Vec<_> = message.encode_utf16().chain([0]).collect();
	let title: Vec<_> = "Velnosub".encode_utf16().chain([0]).collect();
	unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONERROR) };
}

pub(crate) fn file_dialog(
	title: &str, filter: &str, save: Option<(&str, &str)>, directory: Option<&Path>,
) -> Result<Option<String>, String> {
	let title: Vec<_> = title.encode_utf16().chain([0]).collect();
	let filters: Vec<_> = filter.encode_utf16().chain([0, 0]).collect();
	let directory: Vec<_> = directory.map_or_else(Vec::new, |dir| {
		dir.to_string_lossy().encode_utf16().chain([0]).collect()
	});
	let mut name = vec![0; 32_768];
	let extension: Vec<_> = save.map_or("", |(_, extension)| extension).encode_utf16().chain([0]).collect();
	if let Some((suggestion, _)) = save {
		for (slot, value) in name.iter_mut().take(32_767).zip(suggestion.encode_utf16()) {
			*slot = value;
		}
	}
	let mut dialog = OPENFILENAMEW {
		lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
		hwndOwner: unsafe { GetActiveWindow() },
		lpstrFilter: filters.as_ptr(),
		nFilterIndex: 1,
		lpstrFile: name.as_mut_ptr(),
		nMaxFile: name.len() as u32,
		lpstrInitialDir: if directory.is_empty() { std::ptr::null() } else { directory.as_ptr() },
		lpstrTitle: title.as_ptr(),
		Flags: OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST |
			if save.is_some() { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST },
		lpstrDefExt: extension.as_ptr(),
		..unsafe { std::mem::zeroed() }
	};
	let selected = unsafe {
		if save.is_some() { GetSaveFileNameW(&mut dialog) } else { GetOpenFileNameW(&mut dialog) }
	};
	if selected != 0 {
		let end = name.iter().position(|&unit| unit == 0).unwrap_or(name.len());
		return String::from_utf16(&name[..end]).map(Some).map_err(|error| error.to_string());
	}
	let error = unsafe { CommDlgExtendedError() };
	if error == 0 { Ok(None) } else { Err(format!("Windows dosya seçicisi açılamadı ({error:#x})")) }
}

/// Klasör seçici. İptalde ya da dosya sistemi dışı bir seçimde `None`.
pub(crate) fn folder_dialog(title: &str) -> Option<String> {
	use windows_sys::Win32::{
		System::Com::CoTaskMemFree,
		UI::Shell::{SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW},
	};
	let title: Vec<_> = title.encode_utf16().chain([0]).collect();
	let info = BROWSEINFOW {
		hwndOwner: unsafe { GetActiveWindow() },
		lpszTitle: title.as_ptr(),
		ulFlags: BIF_NEWDIALOGSTYLE | BIF_RETURNONLYFSDIRS,
		..unsafe { std::mem::zeroed() }
	};
	let item = unsafe { SHBrowseForFolderW(&info) };
	if item.is_null() { return None; }
	let mut path = [0u16; 32_768];
	let found = unsafe { SHGetPathFromIDListW(item, path.as_mut_ptr()) };
	unsafe { CoTaskMemFree(item.cast()) };
	let end = path.iter().position(|&unit| unit == 0)?;
	if found == 0 { None } else { String::from_utf16(&path[..end]).ok() }
}

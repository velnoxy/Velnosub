use eframe::egui::{Key, KeyboardShortcut, Modifiers};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) enum Action {
	Palette, Save, SaveAs, Open, New, Find, ShiftTimes, Redo, Undo, SelectAll, Duplicate, Delete, PlayPause,
	/// `abi::komutlar` tablosundaki komut.
	Komut(&'static str),
}

const SHIFT_COMMAND: Modifiers = Modifiers { shift: true, ..Modifiers::COMMAND };
pub(crate) const ACTIONS: &[(Action, &str, &str, &[(Modifiers, Key)])] = &[
	(Action::Palette, "palette", "Komut paleti", &[(Modifiers::COMMAND, Key::K)]),
	(Action::SaveAs, "save-as", "Farklı kaydet", &[(SHIFT_COMMAND, Key::S)]),
	(Action::Save, "save", "Kaydet", &[(Modifiers::COMMAND, Key::S)]),
	(Action::Open, "open", "Altyazı aç", &[(Modifiers::COMMAND, Key::O)]),
	(Action::New, "new", "Yeni altyazı", &[(Modifiers::COMMAND, Key::N)]),
	(Action::Find, "find", "Ara ve değiştir", &[(Modifiers::COMMAND, Key::H)]),
	(Action::ShiftTimes, "shift", "Zaman kaydır", &[(Modifiers::COMMAND, Key::I)]),
	(Action::Redo, "redo", "İleri al", &[(SHIFT_COMMAND, Key::Z), (Modifiers::COMMAND, Key::Y)]),
	(Action::Undo, "undo", "Geri al", &[(Modifiers::COMMAND, Key::Z)]),
	(Action::SelectAll, "select-all", "Tüm satırları seç", &[(Modifiers::COMMAND, Key::A)]),
	(Action::Duplicate, "duplicate", "Satırları çoğalt", &[(Modifiers::ALT, Key::D)]),
	(Action::Delete, "delete", "Satırları sil", &[(Modifiers::NONE, Key::Delete), (Modifiers::COMMAND, Key::Delete)]),
	(Action::PlayPause, "play-pause", "Oynat / Duraklat", &[(Modifiers::NONE, Key::Space)]),
];

/// Yerleşik eylemler ve komut tablosu, tek liste hâlinde.
pub(crate) fn tumu() -> impl Iterator<Item = (Action, &'static str, &'static str, &'static [(Modifiers, Key)])> {
	ACTIONS.iter().copied().chain(crate::abi::komutlar::KOMUTLAR.iter()
		.filter(|komut| komut.yerlesik.is_none())
		.map(|komut| (Action::Komut(komut.kimlik), komut.kimlik, komut.etiket, komut.tuslar)))
}

#[derive(Default)]
pub(crate) struct Hotkeys {
	/// `None`: kullanıcı kısayolu kaldırdı.
	custom: BTreeMap<Action, Option<KeyboardShortcut>>,
}

pub(crate) fn normal_modifiers(modifiers: Modifiers) -> Modifiers {
	Modifiers {
		shift: modifiers.shift,
		alt: modifiers.alt,
		command: modifiers.command || modifiers.ctrl || modifiers.mac_cmd,
		..Modifiers::NONE
	}
}

impl Hotkeys {
	pub fn load(path: &Path) -> Self {
		let mut settings = Self::default();
		if let Ok(content) = std::fs::read_to_string(path) {
			for line in content.lines() {
				let Some((id, value)) = line.split_once('=') else { continue };
				let Some((action, _, _, _)) = tumu().find(|(_, name, _, _)| *name == id) else { continue };
				if value == "-" { settings.custom.insert(action, None); continue; }
				let Some((mods, key)) = value.split_once(':') else { continue };
				let Some(key) = Key::from_name(key) else { continue };
				let Ok(mods) = mods.parse::<u8>() else { continue };
				if mods > 7 { continue; }
				let modifiers = Modifiers {
					shift: mods & 1 != 0,
					alt: mods & 2 != 0,
					command: mods & 4 != 0,
					..Modifiers::NONE
				};
				let _ = settings.set(action, KeyboardShortcut::new(modifiers, key));
			}
		}
		settings
	}

	pub fn save(&self, path: &Path) -> std::io::Result<()> {
		use std::fmt::Write;
		let mut content = String::new();
		for (action, id, _, _) in tumu() {
			if let Some(None) = self.custom.get(&action) { writeln!(&mut content, "{id}=-").unwrap(); }
			if let Some(Some(shortcut)) = self.custom.get(&action) {
				let m = shortcut.modifiers;
				let bits = u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.command);
				writeln!(&mut content, "{id}={bits}:{}", shortcut.logical_key.name()).unwrap();
			}
		}
		let temporary = path.with_extension("keys-tmp");
		std::fs::write(&temporary, content)?;
		std::fs::rename(temporary, path)
	}

	pub fn shortcuts(&self, action: Action) -> Vec<KeyboardShortcut> {
		if let Some(shortcut) = self.custom.get(&action) { return shortcut.iter().copied().collect(); }
		tumu().find(|(candidate, ..)| *candidate == action).unwrap().3.iter()
			.map(|&(modifiers, key)| KeyboardShortcut::new(modifiers, key)).collect()
	}

	/// Bu karede basılan ve `izin` verilen ilk kısayolu tüketir.
	pub fn eslesen(&self, ui: &eframe::egui::Ui, izin: impl Fn(Action, Modifiers, Key) -> bool) -> Option<Action> {
		ui.input_mut(|input| {
			let (index, action) = input.events.iter().enumerate().find_map(|(index, event)| {
				let eframe::egui::Event::Key { key, modifiers, pressed: true, .. } = event else { return None };
				let modifiers = normal_modifiers(*modifiers);
				tumu().find(|&(action, _, _, keys)| {
					let uyar = match self.custom.get(&action) {
						Some(custom) => custom.is_some_and(|shortcut| {
							shortcut.logical_key == *key && shortcut.modifiers == modifiers
						}),
						None => keys.contains(&(modifiers, *key)),
					};
					uyar && izin(action, modifiers, *key)
				}).map(|(action, ..)| (index, action))
			})?;
			let tekrar = matches!(input.events.remove(index), eframe::egui::Event::Key { repeat: true, .. });
			// Tuş basılı tutulunca yalnız gezinme komutları yinelenir.
			(!tekrar || matches!(action, Action::Komut(id) if crate::abi::komutlar::tekrarlanir(id))).then_some(action)
		})
	}

	pub fn set(&mut self, action: Action, shortcut: KeyboardShortcut) -> Result<(), &'static str> {
		for (other, _, label, _) in tumu() {
			if other != action && self.shortcuts(other).contains(&shortcut) && !ayri_baglam(action, other, shortcut.modifiers) {
				return Err(label);
			}
		}
		self.custom.insert(action, Some(shortcut));
		Ok(())
	}

	pub fn kaldir(&mut self, action: Action) { self.custom.insert(action, None); }

	pub fn reset(&mut self) { self.custom.clear(); }
}

/// Yalın tuşta biri yalnız video üstünde çalışan iki komut çakışmaz.
fn ayri_baglam(bir: Action, iki: Action, degistirici: Modifiers) -> bool {
	let video = |eylem| matches!(eylem, Action::Komut(kimlik) if crate::abi::komutlar::video_baglami(kimlik));
	!degistirici.command && !degistirici.alt && video(bir) != video(iki)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn custom_shortcut_survives_reload_and_rejects_conflicts() {
		let path = std::env::temp_dir().join(format!("velnosub-hotkey-test-{}.keys", std::process::id()));
		let mut settings = Hotkeys::default();
		let existing = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
		assert!(settings.set(Action::Open, existing).is_err());
		let replacement = KeyboardShortcut::new(Modifiers::ALT, Key::F3);
		settings.set(Action::Open, replacement).unwrap();
		settings.save(&path).unwrap();
		let mut restored = Hotkeys::load(&path);
		assert_eq!(restored.shortcuts(Action::Open), [replacement]);
		restored.reset();
		assert_eq!(restored.shortcuts(Action::Open), [KeyboardShortcut::new(Modifiers::COMMAND, Key::O)]);
		std::fs::remove_file(path).unwrap();
	}

	#[test]
	fn varsayilan_kisayollar_ve_kimlikler_cakismaz() {
		let mut kimlikler = std::collections::BTreeSet::new();
		let mut tuslar = std::collections::BTreeMap::new();
		for (_, id, _, keys) in tumu() {
			assert!(kimlikler.insert(id), "yinelenen kimlik: {id}");
			for (mods, key) in keys {
				let anahtar = (mods.shift, mods.alt, mods.command, key.name());
				// Video araç harfi, aynı harfli bir ses komutuyla birlikte durabilir.
				if let Some(onceki) = tuslar.insert(anahtar, id) {
					let video = |kimlik: &str| crate::abi::komutlar::video_baglami(kimlik);
					assert!(mods.is_none() && video(onceki) != video(id), "{onceki} ve {id} aynı tuşta");
				}
			}
		}
	}
}

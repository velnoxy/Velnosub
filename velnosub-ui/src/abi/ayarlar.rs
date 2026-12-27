//! Aegisub ayar deposu (çekirdekteki `config.json`) ve Tercihler penceresi.
//! Ayar adları Aegisub ile aynıdır; burada yalnız gerçekten bir etkisi olan
//! ayarlar listelenir.

use super::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

pub(super) type MetinAl = unsafe extern "C" fn(*mut std::ffi::c_void, *const c_char);

extern "C" {
	fn velnosub_abi_option_get(ad: *const c_char, varsayilan: c_int, veri: *mut std::ffi::c_void, al: MetinAl) -> c_int;
	fn velnosub_abi_option_set(ad: *const c_char, deger: *const c_char) -> c_int;
	fn velnosub_abi_options_flush() -> c_int;
}

/// ABI'nin metin geri çağrısı: `veri` bir `String` göstericisidir.
pub(super) unsafe extern "C" fn metin_al(veri: *mut std::ffi::c_void, metin: *const c_char) {
	*veri.cast::<String>() = CStr::from_ptr(metin).to_string_lossy().into_owned();
}

thread_local! {
	// Ayarlar her karede okunur; FFI çağrısı yalnız ilk okumada yapılır.
	static ONBELLEK: RefCell<HashMap<(String, bool), String>> = RefCell::default();
}

fn oku(ad: &str, varsayilan: bool) -> String {
	let anahtar = (ad.to_owned(), varsayilan);
	if let Some(deger) = ONBELLEK.with(|bellek| bellek.borrow().get(&anahtar).cloned()) {
		return deger;
	}
	let mut deger = String::new();
	if let Ok(ad) = CString::new(ad) {
		unsafe {
			velnosub_abi_option_get(ad.as_ptr(), varsayilan.into(), (&mut deger as *mut String).cast(), metin_al)
		};
	}
	ONBELLEK.with(|bellek| bellek.borrow_mut().insert(anahtar, deger.clone()));
	deger
}

pub(super) fn metin(ad: &str) -> String { oku(ad, false) }
pub(super) fn acik(ad: &str) -> bool { oku(ad, false) == "1" }
pub(super) fn sayi(ad: &str) -> i64 { oku(ad, false).parse().unwrap_or(0) }

/// Kullanıcı ayarı varsayılandan farklı mı?
pub(super) fn degismis(ad: &str) -> bool { oku(ad, false) != oku(ad, true) }

fn renk_coz(metin: &str) -> Option<Color32> {
	let kod = u32::from_str_radix(metin.trim_start_matches('#').get(..6)?, 16).ok()?;
	Some(Color32::from_rgb((kod >> 16) as u8, (kod >> 8) as u8, kod as u8))
}

/// Kullanıcının değiştirdiği renk; varsayılanda bırakılmışsa `None` döner ve
/// çağıran kendi tema rengini kullanır (Aegisub varsayılanları açık temaya göredir).
pub(super) fn renk(ad: &str) -> Option<Color32> {
	let deger = oku(ad, false);
	(deger != oku(ad, true)).then(|| renk_coz(&deger)).flatten()
}

/// Kullanıcının rengi ya da Aegisub varsayılanı; arka planı da Aegisub'dan gelen yerler için.
pub(super) fn asil_renk(ad: &str) -> Color32 { renk_coz(&oku(ad, false)).unwrap_or(Color32::GRAY) }

pub(super) fn yaz(ad: &str, deger: &str) -> Result<(), String> {
	ONBELLEK.with(|bellek| bellek.borrow_mut().clear());
	let ad = CString::new(ad).map_err(|hata| hata.to_string())?;
	let deger = CString::new(deger).map_err(|hata| hata.to_string())?;
	if unsafe { velnosub_abi_option_set(ad.as_ptr(), deger.as_ptr()) } == 0 { Ok(()) } else { Err(last_error()) }
}

pub(super) fn kaydet() -> Result<(), String> {
	if unsafe { velnosub_abi_options_flush() } == 0 { Ok(()) } else { Err(last_error()) }
}

/// Tek ayarı hemen değiştirip diske yazar (menü anahtarları).
pub(super) fn cevir(ad: &str) -> Result<bool, String> {
	let yeni = !acik(ad);
	yaz(ad, if yeni { "1" } else { "0" })?;
	kaydet().map(|()| yeni)
}

pub(super) fn kullanici_klasoru() -> Option<PathBuf> {
	std::env::var_os("VELNOSUB_USER_DIR").map(PathBuf::from)
}

// ---- Tercihler penceresi ---------------------------------------------------

#[derive(Clone, Copy)]
enum Tur {
	Mantik,
	Tam(i64, i64, &'static str),
	Metin,
	Klasor,
	Renk,
	Secim(&'static [(&'static str, &'static str)]),
}

struct Alan { ad: &'static str, etiket: &'static str, tur: Tur }

const fn alan(ad: &'static str, etiket: &'static str, tur: Tur) -> Alan { Alan { ad, etiket, tur } }

use Tur::{Klasor, Mantik, Metin, Renk, Secim, Tam};

const KODLAMALAR: &[(&str, &str)] = &[
	("UTF-8", "UTF-8"), ("UTF-16LE", "UTF-16LE"), ("UTF-16BE", "UTF-16BE"),
	("Windows-1254", "Windows-1254 (Türkçe)"), ("Windows-1252", "Windows-1252"), ("Shift_JIS", "Shift_JIS"),
];

const YAKINLIKLAR: &[(&str, &str)] = &[
	("1", "%25"), ("3", "%50"), ("5", "%75"), ("7", "Sığdır"), ("9", "%125"), ("11", "%150"), ("15", "%200"),
];

const SES_RENKLERI: &[(&str, &str)] = &[("Green", "Yeşil"), ("Icy Blue", "Buz mavisi")];

type Bolum = (&'static str, &'static [Alan]);

const SAYFALAR: &[(&str, &[Bolum])] = &[
	("Genel", &[
		("Dosyalar", &[
			alan("App/Auto/Load Linked Files", "Bağlı video, ses ve zaman dosyaları",
				Secim(&[("0", "Hiç açma"), ("1", "Her zaman aç"), ("2", "Sor")])),
			alan("App/Save UI State", "Bağlı dosyaları ve çalışma durumunu altyazıya kaydet", Mantik),
			alan("App/Save Charset", "Kayıt kodlaması", Secim(KODLAMALAR)),
			alan("Limits/MRU", "Son kullanılanlar listesi", Tam(0, 16, " dosya")),
		]),
		("Düzenleme", &[
			alan("Limits/Undo Levels", "Geri alma adımı", Tam(2, 200, "")),
			alan("Timing/Default Duration", "Yeni satır süresi", Tam(100, 36_000_000, " ms")),
		]),
	]),
	("Varsayılan stiller", &[
		("Yeni dosyalarda kullanılacak stil deposu", &[
			alan("Subtitle Format/ASS/Default Style Catalog", "Yeni altyazı (ASS)", Metin),
			alan("Subtitle Format/SRT/Default Style Catalog", "SRT", Metin),
			alan("Subtitle Format/TXT/Default Style Catalog", "Düz metin", Metin),
			alan("Subtitle Format/MicroDVD/Default Style Catalog", "MicroDVD", Metin),
		]),
		("Yeni altyazının çözünürlüğü", &[
			alan("Subtitle/Default Resolution/Auto", "Açılan ilk videonun çözünürlüğünü kullan", Mantik),
			alan("Subtitle/Default Resolution/Width", "Genişlik", Tam(1, 16_384, " px")),
			alan("Subtitle/Default Resolution/Height", "Yükseklik", Tam(1, 16_384, " px")),
		]),
		("Düz metin içe aktarma", &[
			alan("Tool/Import/Text/Actor Separator", "Oyuncu ayracı", Metin),
			alan("Tool/Import/Text/Comment Starter", "Yorum başlangıcı", Metin),
			alan("Tool/Import/Text/Include Blank", "Boş satırları da al", Mantik),
		]),
	]),
	("Ses", &[
		("Davranış", &[
			alan("Audio/Wheel Default to Zoom", "Tekerlek varsayılan olarak yakınlaştırsın", Mantik),
			alan("Audio/Auto/Scroll", "Seçilen satıra otomatik kaydır", Mantik),
			alan("Audio/Snap/Enable", "Sınırları ana karelere yapıştır", Mantik),
			alan("Audio/Snap/Distance", "Yapışma uzaklığı", Tam(0, 25, " px")),
			alan("Audio/Lock Scroll on Cursor", "Çalarken görünüm imleci izlesin", Mantik),
			alan("Audio/Auto/Focus", "Fare üstüne gelince odaklan", Mantik),
			alan("Audio/Drag Timing", "Boş yerden sürükleyerek zamanla", Mantik),
			alan("Audio/Start Drag Sensitivity", "Sınırı tutma uzaklığı", Tam(1, 15, " px")),
			alan("Audio/Auto/Commit", "Zaman değişikliğini hemen işle", Mantik),
			alan("Audio/Next Line on Commit", "İşledikten sonra sonraki satıra geç", Mantik),
			alan("Audio/Plays When Stepping Video", "Kare ilerletirken sesi çal", Mantik),
			alan("Audio/Lead/IN", "Öne pay", Tam(0, 60_000, " ms")),
			alan("Audio/Lead/OUT", "Sona pay", Tam(0, 60_000, " ms")),
		]),
		("Görünüm", &[
			alan("Audio/Spectrum", "Sesi spektrum olarak aç", Mantik),
			alan("Audio/Display/Draw/Keyframes in Dialogue Mode", "Ana kareleri göster", Mantik),
			alan("Audio/Display/Draw/Video Position", "Video konumunu göster", Mantik),
			alan("Audio/Display/Draw/Cursor Time", "İmlecin zamanını göster", Mantik),
			alan("Audio/Display/Draw/Seconds", "Saniye çizgilerini göster", Mantik),
			alan("Audio/Display/Draw/Inactive Comments", "Yorum satırlarını da göster", Mantik),
			alan("Audio/Line Boundaries Thickness", "Satır sınırı kalınlığı", Tam(1, 5, " px")),
			alan("Audio/Inactive Lines Display Mode", "Diğer satırların sınırları",
				Secim(&[("0", "Gösterme"), ("1", "Önceki satır"), ("2", "Önceki ve sonraki"), ("3", "Tüm satırlar")])),
		]),
	]),
	("Video", &[
		("Davranış", &[
			alan("Video/Subtitle Sync", "Seçilen satırın başına git", Mantik),
			alan("Video/Open Audio", "Videonun sesini de aç", Mantik),
			alan("Video/Default Zoom", "Varsayılan ölçek", Secim(YAKINLIKLAR)),
			alan("Video/Slider/Fast Jump Step", "Büyük adım", Tam(1, 10_000, " kare")),
			alan("Video/Disable Scroll Zoom", "Tekerlekle yakınlaştırmayı kapat", Mantik),
			alan("Video/Reverse Zoom", "Tekerlek yönünü ters çevir", Mantik),
			alan("Path/Screenshot", "Ekran görüntüsü klasörü", Klasor),
		]),
		("Görünüm", &[
			alan("Video/Slider/Show Keyframes", "Arama çubuğunda ana kareleri göster", Mantik),
			alan("Video/Overscan Mask", "Güvenli alan maskesini göster", Mantik),
		]),
		("Çözünürlük", &[
			alan("Video/Script Resolution Mismatch", "Altyazı ve video çözünürlüğü farklıysa",
				Secim(&[("0", "Dokunma"), ("1", "Sor"), ("2", "Altyazıyı videoya uyarla")])),
		]),
	]),
	("Düzenleyici", &[
		("Metin kutusu", &[
			alan("Subtitle/Highlight/Syntax", "Etiketleri renklendir", Mantik),
			alan("Subtitle/Edit Box/Soft Line Break", "Shift+Enter \\n eklesin (kapalıysa \\N)", Mantik),
			alan("Subtitle/Show Original", "Özgün metni göster", Mantik),
			alan("App/Call Tips", "Etiket yazarken parametrelerini göster", Mantik),
		]),
		("Karakter sayacı", &[
			alan("Subtitle/Character Limit", "Satır başına en çok karakter", Tam(0, 1000, "")),
			alan("Subtitle/Character Counter/CPS Warning Threshold", "CPS uyarı eşiği", Tam(0, 1000, "")),
			alan("Subtitle/Character Counter/CPS Error Threshold", "CPS hata eşiği", Tam(0, 1000, "")),
			alan("Subtitle/Character Counter/Ignore Whitespace", "Boşlukları sayma", Mantik),
			alan("Subtitle/Character Counter/Ignore Punctuation", "Noktalamayı sayma", Mantik),
		]),
		("Satır listesi", &[
			alan("Subtitle/Grid/Highlight Subtitles in Frame", "Videoda görünen satırları vurgula", Mantik),
			alan("Subtitle/Grid/Hide Overrides", "Etiketler",
				Secim(&[("0", "Göster"), ("1", "Simgeyle göster"), ("2", "Gizle")])),
			alan("Subtitle/Grid/Hide Overrides Char", "Etiket simgesi", Metin),
		]),
	]),
	("Renkler", &[
		("Satır listesi", &[
			alan("Colour/Subtitle Grid/Standard", "Metin", Renk),
			alan("Colour/Subtitle Grid/Selection", "Seçili metin", Renk),
			alan("Colour/Subtitle Grid/Collision", "Çakışan satır", Renk),
			alan("Colour/Subtitle Grid/CPS Error", "CPS hatası", Renk),
			alan("Colour/Subtitle Grid/Background/Background", "Arka plan", Renk),
			alan("Colour/Subtitle Grid/Background/Comment", "Yorum arka planı", Renk),
			alan("Colour/Subtitle Grid/Background/Inframe", "Videoda görünen", Renk),
			alan("Colour/Subtitle Grid/Background/Selection", "Seçim arka planı", Renk),
			alan("Colour/Subtitle Grid/Background/Selected Comment", "Seçili yorum arka planı", Renk),
			alan("Colour/Subtitle Grid/Background/Open Fold", "Açık grup", Renk),
			alan("Colour/Subtitle Grid/Background/Closed Fold", "Kapalı grup", Renk),
			alan("Colour/Subtitle Grid/Header", "Başlık", Renk),
		]),
		("Metin renklendirme", &[
			alan("Colour/Subtitle/Syntax/Normal", "Metin", Renk),
			alan("Colour/Subtitle/Syntax/Brackets", "Ayraçlar", Renk),
			alan("Colour/Subtitle/Syntax/Slashes", "Ters bölü", Renk),
			alan("Colour/Subtitle/Syntax/Tags", "Etiketler", Renk),
			alan("Colour/Subtitle/Syntax/Parameters", "Değerler", Renk),
			alan("Colour/Subtitle/Syntax/Line Break", "Satır sonu", Renk),
			alan("Colour/Subtitle/Syntax/Comment", "Açıklama", Renk),
			alan("Colour/Subtitle/Syntax/Error", "Hata", Renk),
		]),
		("Ses", &[
			alan("Colour/Audio Display/Spectrum", "Spektrum renkleri", Secim(SES_RENKLERI)),
			alan("Colour/Audio Display/Waveform", "Dalga renkleri", Secim(SES_RENKLERI)),
			alan("Colour/Audio Display/Seconds Line", "Saniye çizgileri", Renk),
			alan("Colour/Audio Display/Line boundary Start", "Satır başı", Renk),
			alan("Colour/Audio Display/Line boundary End", "Satır sonu", Renk),
			alan("Colour/Audio Display/Line Boundary Inactive Line", "Diğer satırlar", Renk),
			alan("Colour/Audio Display/Play Cursor", "Oynatma imleci", Renk),
			alan("Colour/Audio Display/Keyframe", "Ana kare", Renk),
		]),
	]),
	("Yedekleme", &[
		("Otomatik kayıt", &[
			alan("App/Auto/Save", "Belirli aralıklarla kurtarma kopyası al", Mantik),
			alan("App/Auto/Save Every Seconds", "Aralık", Tam(10, 86_400, " sn")),
			alan("Path/Auto/Save", "Klasör", Klasor),
			alan("App/Auto/Save on Every Change", "Her değişiklikte dosyanın kendisini kaydet", Mantik),
		]),
		("Yedek", &[
			alan("App/Auto/Backup", "Dosya açılırken özgün hâlini yedekle", Mantik),
			alan("Path/Auto/Backup", "Klasör", Klasor),
		]),
	]),
	("Yollar", &[
		("Klasörler", &[
			alan("Path/Fonts Collector Destination", "Yazı tipi toplayıcı", Klasor),
			alan("Path/Dictionary", "Sözlükler (.aff ve .dic)", Klasor),
			alan("Tool/Spell Checker/Language", "Sözlük dili", Metin),
		]),
	]),
];

#[derive(Default)]
pub(super) struct Tercihler {
	pub acik: bool,
	sayfa: usize,
	ara: String,
	// Uygulanana kadar bekleyen değerler; İptal bunları atar.
	bekleyen: BTreeMap<&'static str, String>,
}

impl GridApp {
	pub(super) fn tercihleri_ac(&mut self) {
		self.ek.tercih = Tercihler { acik: true, ..Default::default() };
	}

	fn tercih_uygula(&mut self) -> bool {
		let bekleyen = std::mem::take(&mut self.ek.tercih.bekleyen);
		let sonuc = bekleyen.iter().try_for_each(|(ad, deger)| yaz(ad, deger)).and_then(|()| kaydet());
		match sonuc {
			Ok(()) => { self.note = "Tercihler kaydedildi".into(); true }
			Err(hata) => {
				self.note = format!("Tercihler kaydedilemedi: {hata}");
				self.ek.tercih.bekleyen = bekleyen;
				false
			}
		}
	}

	pub(super) fn tercihler_penceresi(&mut self, ctx: &egui::Context) {
		if !self.ek.tercih.acik { return; }
		let mut acik = true;
		let mut kapat = false;
		let ekran = ctx.content_rect().size();
		super::pencereler::pencere(ctx, "Tercihler", &mut acik).collapsible(false).resizable([true, false])
			.default_width((ekran.x - 48.0).min(720.0))
			.show(ctx, |ui| {
				let dar = ui.available_width() < 520.0;
				ui.add(TextEdit::singleline(&mut self.ek.tercih.ara).hint_text("Ayarlarda ara").desired_width(f32::INFINITY));
				let terim = crate::islemler::ara_sade(self.ek.tercih.ara.trim());
				let (sayfa, secilen) = (self.ek.tercih.sayfa, std::cell::Cell::new(None));
				let sayfalar = |ui: &mut egui::Ui| {
					for (i, ad) in std::iter::once("Görünüm").chain(SAYFALAR.iter().map(|(ad, _)| *ad)).enumerate() {
						if ui.selectable_label(terim.is_empty() && sayfa == i, ad).clicked() { secilen.set(Some(i)); }
					}
				};
				// Kalan yükseklikten hesaplamak pencereyi her karede biraz daha uzatırdı.
				let yuk = (ekran.y - 260.0).clamp(160.0, 440.0);
				if dar {
					ui.horizontal_wrapped(sayfalar);
					ui.separator();
					self.tercih_sayfasi(ui, &terim, yuk - 60.0);
				} else {
					// Dikey ayraç kalan yüksekliğin tamamını kaplar; satır sınırlanmazsa
					// alttaki düğmeler ekranın dışına itilir.
					let boyut = egui::vec2(ui.available_width(), yuk);
					ui.allocate_ui_with_layout(boyut, egui::Layout::left_to_right(egui::Align::Min), |ui| {
						ui.vertical(|ui| {
							ui.set_width(150.0);
							sayfalar(ui);
						});
						ui.separator();
						ui.vertical(|ui| self.tercih_sayfasi(ui, &terim, yuk));
					});
				}
				if let Some(i) = secilen.get() {
					self.ek.tercih.sayfa = i;
					self.ek.tercih.ara.clear();
				}
				ui.separator();
				ui.horizontal(|ui| {
					let var = !self.ek.tercih.bekleyen.is_empty();
					if ui.button("Tamam").clicked() { kapat = !var || self.tercih_uygula(); }
					if ui.add_enabled(var, egui::Button::new("Uygula")).clicked() { self.tercih_uygula(); }
					if ui.button("İptal").clicked() { kapat = true; }
					if ui.button("Varsayılanları getir").on_hover_text("Uygula ya da Tamam denene kadar kaydedilmez").clicked() {
						for (_, bolumler) in SAYFALAR {
							for alan in bolumler.iter().flat_map(|(_, alanlar)| alanlar.iter()) {
								let deger = oku(alan.ad, true);
								if deger == oku(alan.ad, false) {
									self.ek.tercih.bekleyen.remove(alan.ad);
								} else {
									self.ek.tercih.bekleyen.insert(alan.ad, deger);
								}
							}
						}
					}
				});
			});
		self.ek.tercih.acik = acik && !kapat;
		if !self.ek.tercih.acik { self.ek.tercih.bekleyen.clear(); }
	}

	fn tercih_sayfasi(&mut self, ui: &mut egui::Ui, terim: &str, yukseklik: f32) {
		ScrollArea::vertical().id_salt(("tercih", self.ek.tercih.sayfa)).max_height(yukseklik).auto_shrink(false).show(ui, |ui| {
			if terim.is_empty() && self.ek.tercih.sayfa == 0 {
				self.ayarlar_icerik(ui);
				return;
			}
			let mut bulundu = false;
			for (i, (_, bolumler)) in SAYFALAR.iter().enumerate() {
				if terim.is_empty() && i + 1 != self.ek.tercih.sayfa { continue; }
				for (baslik, alanlar) in *bolumler {
					let uyanlar: Vec<&Alan> = alanlar.iter()
						.filter(|alan| terim.is_empty() || crate::islemler::ara_sade(alan.etiket).contains(terim)).collect();
					if uyanlar.is_empty() { continue; }
					bulundu = true;
					ui.label(RichText::new(*baslik).strong());
					for alan in uyanlar { self.tercih_alani(ui, alan); }
					ui.add_space(10.0);
				}
			}
			if !bulundu { ui.label("Bu aramaya uyan ayar yok."); }
		});
	}

	fn tercih_alani(&mut self, ui: &mut egui::Ui, alan: &Alan) {
		let eski = oku(alan.ad, false);
		let simdiki = self.ek.tercih.bekleyen.get(alan.ad).cloned().unwrap_or_else(|| eski.clone());
		let mut yeni = simdiki.clone();
		if matches!(alan.tur, Mantik) {
			let mut secili = simdiki == "1";
			if ui.checkbox(&mut secili, alan.etiket).changed() { yeni = u8::from(secili).to_string(); }
		} else {
			ui.horizontal_wrapped(|ui| {
				ui.label(alan.etiket);
				match alan.tur {
					Mantik => {}
					Tam(en_az, en_cok, birim) => {
						let mut sayi: i64 = simdiki.parse().unwrap_or(en_az);
						if ui.add(egui::DragValue::new(&mut sayi).range(en_az..=en_cok).suffix(birim)).changed() {
							yeni = sayi.to_string();
						}
					}
					Metin => { ui.add(TextEdit::singleline(&mut yeni).desired_width(180.0)); }
					Klasor => {
						ui.add(TextEdit::singleline(&mut yeni).desired_width(260.0))
							.on_hover_text("?user, ?data, ?script, ?video, ?audio ve ?temp kısaltmaları kullanılabilir");
						#[cfg(windows)]
						if ui.button("Seç…").clicked() {
							if let Some(klasor) = crate::windows::folder_dialog(alan.etiket) { yeni = klasor; }
						}
					}
					Renk => {
						let mut renk = renk_coz(&simdiki).unwrap_or(Color32::GRAY);
						if ui.color_edit_button_srgba(&mut renk).changed() {
							yeni = format!("#{:02X}{:02X}{:02X}", renk.r(), renk.g(), renk.b());
						}
						let varsayilan = oku(alan.ad, true);
						if simdiki == varsayilan {
							ui.label(RichText::new("tema rengi").weak());
						} else if ui.small_button("Tema rengini kullan").clicked() {
							yeni = varsayilan;
						}
					}
					Secim(secenekler) => {
						let ad = secenekler.iter().find(|(deger, _)| *deger == simdiki)
							.map_or(simdiki.as_str(), |(_, ad)| ad);
						egui::ComboBox::from_id_salt(alan.ad).selected_text(ad).show_ui(ui, |ui| {
							for (deger, ad) in secenekler {
								ui.selectable_value(&mut yeni, (*deger).to_owned(), *ad);
							}
						});
					}
				}
			});
		}
		if yeni == eski {
			self.ek.tercih.bekleyen.remove(alan.ad);
		} else if yeni != simdiki {
			self.ek.tercih.bekleyen.insert(alan.ad, yeni);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Tablodaki her ad çekirdeğin varsayılan ayarlarında bulunmalı; yanlış
	/// yazılmış bir ad sessizce etkisiz kalırdı.
	#[test]
	fn tercih_adlari_cekirdekte_var() {
		let kaynak = include_str!("../../../src/libresrc/default_config.json");
		for (_, bolumler) in SAYFALAR {
			for alan in bolumler.iter().flat_map(|(_, alanlar)| alanlar.iter()) {
				let mut at = 0;
				for parca in alan.ad.split('/') {
					let anahtar = format!("\"{parca}\"");
					let bulunan = kaynak[at..].find(&anahtar);
					assert!(bulunan.is_some(), "{}", alan.ad);
					at += bulunan.unwrap();
				}
			}
		}
	}
}

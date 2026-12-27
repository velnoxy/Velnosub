//! MKV gibi kapsayıcılardan altyazı açma: akış seçimi, arka planda çıkarma ve
//! ardından aynı dosyanın videosunu yükleme.

use super::*;
use std::sync::mpsc;

/// Kapsayıcıdaki bir metin altyazı akışı.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Akis { no: i64, kodek: String, dil: String, ad: String }

pub(super) enum Kapsayici {
	/// Boş liste: dosyada metin altyazı yok.
	Sec { yol: String, akislar: Vec<Akis> },
	Cikar { yol: String, sonuc: mpsc::Receiver<Result<String, String>> },
}

impl Akis {
	fn coz(satir: &str) -> Option<Self> {
		let mut alan = satir.splitn(4, '\t');
		Some(Self {
			no: alan.next()?.parse().ok()?,
			kodek: alan.next()?.trim().into(),
			dil: alan.next().unwrap_or_default().trim().trim_matches('-').into(),
			// Eski çekirdek akış adını yazmaz.
			ad: alan.next().unwrap_or_default().trim().into(),
		})
	}

	fn etiket(&self, sira: usize) -> String {
		let dil = match self.dil.as_str() {
			"tur" | "tr" => "Türkçe", "eng" | "en" => "İngilizce", "jpn" | "ja" => "Japonca",
			"ger" | "deu" | "de" => "Almanca", "fre" | "fra" | "fr" => "Fransızca", "spa" | "es" => "İspanyolca",
			"ita" | "it" => "İtalyanca", "por" | "pt" => "Portekizce", "rus" | "ru" => "Rusça", "ara" | "ar" => "Arapça",
			"kor" | "ko" => "Korece", "chi" | "zho" | "zh" => "Çince",
			"" | "und" => "dil belirtilmemiş", diger => diger,
		};
		let kodek = match self.kodek.as_str() { "ass" | "ssa" => "ASS", "subrip" => "SRT", "webvtt" => "WebVTT", "mov_text" => "MP4 metni", diger => diger };
		let ad = if self.ad.is_empty() { String::new() } else { format!("{} — ", self.ad) };
		format!("{}. {ad}{dil} · {kodek}", sira + 1)
	}
}

fn uzanti(yol: &str) -> String {
	std::path::Path::new(yol).extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase()
}

/// Dosyadaki metin altyazı akışları; çekirdek listeyi önbellek dosyasına yazar.
pub(super) fn akislari_oku(yol: &str) -> Vec<Akis> {
	let Ok(c_yol) = CString::new(yol) else { return Vec::new() };
	if unsafe { velnosub_abi_subtitle_examine(c_yol.as_ptr()) } <= 0 { return Vec::new(); }
	let veri = std::fs::read(std::path::Path::new(&alt_onbellek_ana()).join("vs-subtracks.tsv")).unwrap_or_default();
	String::from_utf8_lossy(&veri).lines().filter_map(Akis::coz).collect()
}

impl GridApp {
	pub(super) fn kapsayici_mi(&self, yol: &str) -> bool {
		matches!(uzanti(yol).as_str(), "mkv" | "mka" | "mks" | "mp4" | "m4v" | "mov" | "webm")
			|| self.video.as_ref().is_some_and(|video| video.yol == yol)
	}

	/// Tek akış doğrudan açılır; birden çoksa ya da hiç yoksa sorulur.
	pub(super) fn kapsayicidan_ac(&mut self, yol: &str) {
		let akislar = akislari_oku(yol);
		match akislar.as_slice() {
			[akis] => self.akisi_cikar(yol.to_owned(), akis.clone()),
			_ => self.ek.kapsayici = Some(Kapsayici::Sec { yol: yol.to_owned(), akislar }),
		}
	}

	pub(super) fn videodan_altyazi_ac(&mut self) {
		let Some(yol) = self.video.as_ref().map(|video| video.yol.clone()) else { return };
		if let Err(hata) = self.belge_ac(&yol) { self.note = format!("Açılamadı: {hata}"); }
	}

	/// Çıkarma bütün dosyayı okur; büyük MKV'lerde arayüzü bekletmemeli.
	fn akisi_cikar(&mut self, yol: String, akis: Akis) {
		static SIRA: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
		let sira = SIRA.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
		let bicim = if akis.kodek == "ass" { "ass" } else { "srt" };
		let hedef = std::path::Path::new(&alt_onbellek_ana()).join(format!("altyazi-{}-{sira}.{bicim}", std::process::id())).to_string_lossy().into_owned();
		let (gonder, sonuc) = mpsc::channel();
		let kaynak = yol.clone();
		std::thread::spawn(move || {
			let cikan = (|| {
				let (c_yol, c_hedef) = (pencereler::c_metin(&kaynak)?, pencereler::c_metin(&hedef)?);
				let olay = unsafe { velnosub_abi_subtitle_extract(c_yol.as_ptr(), akis.no as c_int, c_hedef.as_ptr()) };
				if olay < 0 { Err(last_error()) } else { Ok(hedef.clone()) }
			})();
			// Vazgeçildiyse çıkan dosyayı kimse almaz.
			if gonder.send(cikan).is_err() { let _ = std::fs::remove_file(hedef); }
		});
		self.ek.kapsayici = Some(Kapsayici::Cikar { yol, sonuc });
	}

	fn cikan_altyaziyi_ac(&mut self, yol: &str, dosya: &str) {
		let sonuc = self.load_adiyla(dosya, yol);
		let _ = std::fs::remove_file(dosya);
		if let Err(hata) = sonuc { self.note = format!("Altyazı açılamadı: {hata}"); return; }
		self.kapsayici_videosu(yol);
	}

	fn kapsayici_videosu(&mut self, yol: &str) {
		if !cfg!(target_os = "android") && !matches!(uzanti(yol).as_str(), "mka" | "mks")
			&& self.video.as_ref().is_none_or(|video| video.yol != yol) {
			self.video_ac(yol);
		}
	}

	pub(super) fn kapsayici_penceresi(&mut self, ctx: &egui::Context) {
		match self.ek.kapsayici.take() {
			Some(Kapsayici::Cikar { yol, sonuc }) => match sonuc.try_recv() {
				Ok(Ok(dosya)) => self.cikan_altyaziyi_ac(&yol, &dosya),
				Ok(Err(hata)) => self.note = format!("Altyazı çıkarılamadı: {hata}"),
				Err(mpsc::TryRecvError::Disconnected) => self.note = "Altyazı çıkarma işi yarıda kaldı".into(),
				Err(mpsc::TryRecvError::Empty) => {
					if video_loading_dialog(ctx, "Altyazı çıkarılıyor", true) { self.note = "Altyazı açma iptal edildi".into(); }
					else { self.ek.kapsayici = Some(Kapsayici::Cikar { yol, sonuc }); }
				}
			},
			Some(Kapsayici::Sec { yol, akislar }) => {
				let video_acik = self.video.as_ref().is_some_and(|video| video.yol == yol) || matches!(uzanti(&yol).as_str(), "mka" | "mks");
				let (mut secilen, mut yalniz_video, mut vazgec) = (None, false, false);
				let yanit = egui::Modal::new(egui::Id::unique("kapsayici")).show(ctx, |ui| {
					ui.set_max_width(460.0);
					ui.heading(if akislar.is_empty() { "Açılabilecek altyazı yok" } else { "Hangi altyazı açılsın?" });
					ui.label(RichText::new(std::path::Path::new(&yol).file_name().unwrap_or_default().to_string_lossy()).weak());
					if akislar.is_empty() { ui.label("Dosyada metin altyazı bulunamadı. Resim tabanlı altyazılar (PGS, VobSub) açılamaz."); }
					ui.add_space(6.0);
					ScrollArea::vertical().max_height(320.0).show(ui, |ui| for (i, akis) in akislar.iter().enumerate() {
						let dugme = ui.add(egui::Button::new(akis.etiket(i)).min_size(egui::vec2(ui.available_width(), 30.0)));
						if i == 0 { pencereler::ilk_odak(ui, &dugme); }
						if dugme.clicked() { secilen = Some(akis.clone()); }
					});
					ui.add_space(6.0);
					ui.horizontal(|ui| {
						if !video_acik && ui.button("Yalnız videoyu aç").clicked() { yalniz_video = true; }
						if ui.button("Vazgeç").clicked() { vazgec = true; }
					});
				});
				if let Some(akis) = secilen { self.akisi_cikar(yol, akis); }
				else if yalniz_video { self.kapsayici_videosu(&yol); }
				else if !vazgec && !yanit.should_close() { self.ek.kapsayici = Some(Kapsayici::Sec { yol, akislar }); }
			}
			None => {}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;


	#[test]
	fn akis_satiri_eski_ve_yeni_cekirdekte_okunur() {
		assert_eq!(Akis::coz("2\tass\teng").unwrap().etiket(0), "1. İngilizce · ASS");
		assert_eq!(Akis::coz("3\tsubrip\ttur\tTam çeviri").unwrap().etiket(1), "2. Tam çeviri — Türkçe · SRT");
		assert_eq!(Akis::coz("4\tass\t-\t").unwrap().etiket(2), "3. dil belirtilmemiş · ASS");
		assert_eq!(Akis::coz("bozuk"), None);
	}

	/// Gerçek kapsayıcı ister: `VELNOSUB_KAPSAYICI` iki ASS ve bir SRT akışlı MKV.
	#[test]
	#[ignore = "örnek MKV ister"]
	fn mkv_secilen_akisi_ve_videoyu_acar() {
		let _sira = belge_sirasi();
		std::env::set_var("VELNOSUB_CONFIG_JSON", std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/libresrc/default_config.json"));
		let yol = std::env::var("VELNOSUB_KAPSAYICI").unwrap();
		let ctx = egui::Context::default();
		let mut app = GridApp::new(None, None);
		let bekle = |app: &mut GridApp, bitti: &dyn Fn(&GridApp) -> bool| {
			let bas = std::time::Instant::now();
			while !bitti(app) {
				assert!(bas.elapsed().as_secs() < 40, "{}", app.note);
				let mut cikti = ctx.run_ui(egui::RawInput::default(), |ui| { app.kapsayici_penceresi(ui.ctx()); app.video_yukleme_sonucu(ui.ctx()); });
				cikti.textures_delta.clear();
				std::thread::sleep(std::time::Duration::from_millis(5));
			}
		};
		for (sira, metin) in [(0, "Birinci"), (1, "İkinci"), (2, "Üçüncü")] {
			app.belge_ac(&yol).unwrap();
			let Some(Kapsayici::Sec { akislar, .. }) = app.ek.kapsayici.take() else { panic!("seçim sorulmalı") };
			assert_eq!(akislar.len(), 3);
			println!("AKIS {}", akislar[sira].etiket(sira));
			app.akisi_cikar(yol.clone(), akislar[sira].clone());
			bekle(&mut app, &|app| app.ek.kapsayici.is_none());
			assert!(app.rows[0].text.contains(metin), "{sira}: {} / {}", app.rows[0].text, app.note);
			// Belge MKV'nin adını taşır; Kaydet MKV'nin üzerine yazmamalı.
			assert_eq!((app.path.as_deref(), app.save_path.as_deref()), (Some(yol.as_str()), None));
			assert_eq!(app.pending_video.is_some(), sira == 0, "video yalnız ilkinde yüklenmeli");
			bekle(&mut app, &|app| app.pending_video.is_none());
			assert_eq!(app.video.as_ref().map(|video| video.yol.as_str()), Some(yol.as_str()), "{}", app.note);
		}
	}
}

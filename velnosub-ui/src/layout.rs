//! Aegisub yerleşim matematiği (P9.1).
//!
//! Çerçeve seçimi ve üst çalışma alanının bölmeleri burada saf fonksiyon
//! olarak durur; `abi.rs` yalnız sonucu çizer. Böylece ekran boyutu / video
//! oranı kuralları GUI açmadan test edilir.

/// Etkin çerçeve: yatay ve en az 800 pt genişlik Aegisub geometrisi,
/// kalan her durum (portre/dar yatay) mobil sekmeler.
#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Yerlesim {
	Aegisub,
	Mobil,
}

/// Üst çalışma alanının bölmeleri (menü + araç çubuğu hariç).
#[derive(PartialEq, Clone, Copy, Debug)]
pub struct Bolmeler {
	pub ust_yuk: f32,
	pub video_gen: f32,
	pub sag_gen: f32,
	pub ses_yuk: f32,
	pub duzen_yuk: f32,
}

/// Ekran oranına göre çerçeve seçimi: `gen > yuk && gen >= 800`.
pub fn sec(gen: f32, yuk: f32) -> Yerlesim {
	if gen > yuk && gen >= 800.0 {
		Yerlesim::Aegisub
	} else {
		Yerlesim::Mobil
	}
}

/// Zoom'lu egui noktalarını yerel (taban ppp) boyuta indirger.
/// `taban` geçersizse oran uygulanmaz.
pub fn taban_boyut(gen: f32, yuk: f32, ppp: f32, taban: f32) -> (f32, f32) {
	let oran = if taban > 0.0 { ppp / taban } else { 1.0 };
	(gen * oran, yuk * oran)
}

/// Yön kararını iki eksende de zoom'dan bağımsız verir; yalnız genişliği
/// normalize etmek 1280×1024 gibi ekranlarda yatay/dikey oranı bozuyordu.
pub fn sec_taban(gen: f32, yuk: f32, ppp: f32, taban: f32) -> Yerlesim {
	let (gen, yuk) = taban_boyut(gen, yuk, ppp, taban);
	sec(gen, yuk)
}

/// Aegisub üst çalışma alanı: yüksekliğin %55'i; solda video, sağda ses
/// (%32) + düzen kutusu. Video genişliği video oranından türetilir
/// (oran yoksa 16:9) ve ekran genişliğinin %32–%52 aralığına kırpılır.
pub fn bolmeler(gen: f32, yuk: f32, video_oran: Option<f32>) -> Bolmeler {
	bolmeler_ust(gen, yuk * 0.55, video_oran)
}

/// Keep part of the editor viewport available for the subtitle grid.
pub(crate) fn workbench_max_height(height: f32) -> f32 {
	let height = height.max(0.0);
	let grid_height = (height * 0.25).clamp(64.0, 140.0).min(height);
	height - grid_height
}

/// Üst çalışma alanı yüksekliği zaten biliniyorsa (yeniden
/// boyutlandırılabilir panel) aynı bölmeleri doğrudan üretir.
pub(crate) fn bolmeler_ust(
	gen: f32,
	ust_yuk: f32,
	video_oran: Option<f32>,
) -> Bolmeler {
	let oran = video_oran.unwrap_or(16.0 / 9.0);
	let video_gen = (ust_yuk * oran).clamp(gen * 0.32, gen * 0.52);
	let sag_gen = gen - video_gen;
	let ses_yuk = ust_yuk * 0.42;
	let duzen_yuk = ust_yuk - ses_yuk;
	Bolmeler {
		ust_yuk,
		video_gen,
		sag_gen,
		ses_yuk,
		duzen_yuk,
	}
}

/// Yüzdeyle ölçeklenen videoda bölme görüntüye göre boyutlanır (Aegisub
/// `VideoDisplay::UpdateSize`): (video bölmesi genişliği, üst alan yüksekliği).
/// `pay`: görüntünün yanında, üstünde ve altında kalan denetimler. Sığmayan
/// görüntü bölmenin içinde kaydırılır; düzen kutusu ve ızgara hep görünür.
pub(crate) fn videoya_gore(gen: f32, en_cok_yuk: f32, kare: [f32; 2], pay: [f32; 3], sesli: bool) -> (f32, f32) {
	let en_cok_gen = (gen - 380.0).max(gen * 0.52);
	let en_az_gen = (gen * 0.4).min(400.0);
	let en_az_yuk = if sesli { 330.0 } else { 220.0 };
	((kare[0] + pay[0]).clamp(en_az_gen, en_cok_gen), (kare[1] + pay[1] + pay[2]).max(en_az_yuk).min(en_cok_yuk))
}

/// Size of the frame in UI points. A fixed percentage uses video pixels per screen pixel.
pub(crate) fn video_frame_size(
	video: [f32; 2], panel: [f32; 2], percentage: Option<u16>, pixels_per_point: f32,
) -> [f32; 2] {
	let scale = match percentage {
		None => (panel[0] / video[0]).min(panel[1] / video[1]),
		Some(percent) => f32::from(percent) / 100.0 / pixels_per_point,
	};
	video.map(|axis| axis * scale)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Kayan nokta karşılaştırması: bölme sonuçları 0.5 pt'den yakın olmalı.
	fn yakin(a: f32, b: f32, ne: &str) {
		assert!(
			(a - b).abs() < 0.5,
			"{ne}: beklenen {b}, gelen {a}"
		);
	}

	#[test]
	fn video_fit_uses_both_panel_dimensions_without_stretching() {
		assert_eq!(video_frame_size([1920.0, 1080.0], [960.0, 800.0], None, 1.0), [960.0, 540.0]);
		assert_eq!(video_frame_size([1080.0, 1920.0], [640.0, 480.0], None, 1.0), [270.0, 480.0]);
	}

	#[test]
	fn fixed_video_zoom_is_independent_of_ui_scale_and_panel_size() {
		for pixels_per_point in [0.8, 1.0, 2.0] {
			let size = video_frame_size([640.0, 360.0], [300.0, 200.0], Some(150), pixels_per_point);
			yakin(size[0] * pixels_per_point, 960.0, "video width in pixels");
			yakin(size[1] * pixels_per_point, 540.0, "video height in pixels");
		}
	}

	#[test]
	fn subtitle_grid_keeps_space_after_workbench_resize() {
		assert_eq!(workbench_max_height(900.0), 760.0);
		assert_eq!(workbench_max_height(300.0), 225.0);
		assert_eq!(workbench_max_height(40.0), 0.0);
		assert_eq!(workbench_max_height(-1.0), 0.0);
	}

	#[test]
	fn secim_portre_mobil() {
		assert_eq!(sec(1080.0, 2400.0), Yerlesim::Mobil);
	}

	#[test]
	fn secim_kare_mobil() {
		// genişlik yükseklikten büyük değil → mobil
		assert_eq!(sec(800.0, 800.0), Yerlesim::Mobil);
	}

	#[test]
	fn secim_dar_yatay_mobil() {
		// yatay ama 800 pt eşiğinin altında → mobil
		assert_eq!(sec(700.0, 400.0), Yerlesim::Mobil);
	}

	#[test]
	fn secim_2400x1080_aegisub() {
		assert_eq!(sec(2400.0, 1080.0), Yerlesim::Aegisub);
	}

	#[test]
	fn secim_2560x1600_aegisub() {
		assert_eq!(sec(2560.0, 1600.0), Yerlesim::Aegisub);
	}

	#[test]
	fn bolmeler_2400x1080_varsayilan_16_9() {
		let b = bolmeler(2400.0, 1080.0, None);
		yakin(b.ust_yuk, 594.0, "ust_yuk");
		yakin(b.video_gen, 1056.0, "video_gen");
		yakin(b.sag_gen, 1344.0, "sag_gen");
		yakin(b.ses_yuk, 249.48, "ses_yuk");
		yakin(b.duzen_yuk, 344.52, "duzen_yuk");
	}

	#[test]
	fn bolmeler_2560x1600_ust_sinir() {
		let b = bolmeler(2560.0, 1600.0, None);
		yakin(b.ust_yuk, 880.0, "ust_yuk");
		// 16:9 adayı 1564.4; genişliğin %52 üst sınırı 1331.2'ye kırpılır
		yakin(b.video_gen, 1331.2, "video_gen");
		yakin(b.sag_gen, 1228.8, "sag_gen");
		yakin(b.ses_yuk, 369.6, "ses_yuk");
		yakin(b.duzen_yuk, 510.4, "duzen_yuk");
	}

	#[test]
	fn bolmeler_alt_sinir() {
		let b = bolmeler(2400.0, 1080.0, Some(0.1));
		yakin(b.ust_yuk, 594.0, "ust_yuk");
		// 594 × 0.1 = 59.4; genişliğin %32 alt sınırı 768'e kırpılır
		yakin(b.video_gen, 768.0, "video_gen");
		yakin(b.sag_gen, 1632.0, "sag_gen");
	}

	#[test]
	fn bolmeler_ust_dogrudan_esit() {
		// `bolmeler(gen, 800)` üst yüksekliği 440 üretir; panel yeniden
		// boyutlandırıldığında kullanılan doğrudan yol aynı sonucu vermeli.
		let gen = 1280.0;
		let dolayli = bolmeler(gen, 800.0, Some(2.0));
		let dogrudan = bolmeler_ust(gen, 440.0, Some(2.0));
		yakin(dogrudan.ust_yuk, dolayli.ust_yuk, "ust_yuk");
		yakin(dogrudan.video_gen, dolayli.video_gen, "video_gen");
		yakin(dogrudan.sag_gen, dolayli.sag_gen, "sag_gen");
		yakin(dogrudan.ses_yuk, dolayli.ses_yuk, "ses_yuk");
		yakin(dogrudan.duzen_yuk, dolayli.duzen_yuk, "duzen_yuk");
	}

	#[test]
	fn bolmeler_4_3_video() {
		let b = bolmeler(2560.0, 1600.0, Some(4.0 / 3.0));
		yakin(b.ust_yuk, 880.0, "ust_yuk");
		// 880 × 4/3 = 1173.33; alt/üst sınırların arasında kalır
		yakin(b.video_gen, 1173.333, "video_gen");
		yakin(b.sag_gen, 1386.667, "sag_gen");
		yakin(b.ses_yuk, 369.6, "ses_yuk");
		yakin(b.duzen_yuk, 510.4, "duzen_yuk");
	}

	#[test]
	fn bolmeler_none_16_9_ile_ayni() {
		let yok = bolmeler(2400.0, 1080.0, None);
		let onalti = bolmeler(2400.0, 1080.0, Some(16.0 / 9.0));
		yakin(yok.video_gen, onalti.video_gen, "video_gen");
		yakin(yok.sag_gen, onalti.sag_gen, "sag_gen");
	}

	#[test]
	fn bolmeler_toplam_korunur() {
		let b = bolmeler(1280.0, 800.0, Some(2.0));
		yakin(b.video_gen + b.sag_gen, 1280.0, "genişlik toplamı");
		yakin(b.ses_yuk + b.duzen_yuk, b.ust_yuk, "yükseklik toplamı");
	}

	#[test]
	fn sec_taban_zoomdan_bagimsiz() {
		// 1280×1024 yerel ekran, 0.8× zoom: egui noktaları 1600×1280.
		// İki eksen de taban ppp'ye indirgenince yatay oran korunur.
		let (gen, yuk) = taban_boyut(1600.0, 1280.0, 0.8, 1.0);
		yakin(gen, 1280.0, "taban genişlik");
		yakin(yuk, 1024.0, "taban yükseklik");
		assert_eq!(
			sec_taban(1600.0, 1280.0, 0.8, 1.0),
			Yerlesim::Aegisub
		);
	}

	#[test]
	fn taban_boyut_sifir_taban_korur() {
		// Savunma: taban ppp 0/negatifse oran uygulanmaz.
		assert_eq!(taban_boyut(100.0, 50.0, 2.0, 0.0), (100.0, 50.0));
	}
}

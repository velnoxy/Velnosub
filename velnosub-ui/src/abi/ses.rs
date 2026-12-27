//! Masaüstü ses görüntüsü: Aegisub'ın `AudioDisplay` davranışı. Sınır
//! değişiklikleri işlenene kadar `AudioSection::zaman` içinde bekler.

use super::*;
use crate::audio_timing::{aralik_gorunume, cetvel_bolmesi, saniye_pikseli, Bicem, Gorunum as SesGorunumu, Tik};
use egui::Modifiers;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::{atomic::{AtomicU64, Ordering}, mpsc, Arc};
use std::time::Duration;

const CETVEL: f32 = 17.0;
const CUBUK: f32 = 15.0;
const AYAK: f32 = 6.0;
/// Spektrum bu genişlikte (piksel) parçalar halinde önbelleğe alınır.
const PARCA: i64 = 128;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tutma { #[default] Yok, Cetvel, Cubuk, Sinir(egui::PointerButton) }

/// `Colour/Schemes/…` renk şeması.
struct Sema { ad: String, palet: [Vec<Color32>; 4], acik: [Color32; 2], koyu: [Color32; 2], secim: [Color32; 2] }

/// Spektrum parçasını arka planda hesaplatır; diskten soğuk okuma yüzlerce ms sürebilir.
struct Hesapci {
	istek: mpsc::Sender<ParcaIstegi>,
	sonuc: mpsc::Receiver<(u64, i64, Result<Vec<u8>, String>)>,
	bekleyen: HashSet<i64>,
	/// Yakınlaştırma ya da yükseklik değişince artar; eski istekler atlanır.
	nesil: Arc<AtomicU64>,
}

struct ParcaIstegi { nesil: u64, no: i64, ilk: i64, adet: i64, sutun: i32, satir: i32 }

impl Hesapci {
	fn yeni(kol: c_int, ctx: egui::Context) -> Self {
		let (istek, gelen) = mpsc::channel::<ParcaIstegi>();
		let (giden, sonuc) = mpsc::channel();
		let nesil = Arc::new(AtomicU64::new(0));
		let gecerli = nesil.clone();
		// Kol kapanırsa ABI hata döndürür; `Hesapci` düşünce kanal kapanır ve iş biter.
		std::thread::spawn(move || for istek in gelen {
			if istek.nesil != gecerli.load(Ordering::Relaxed) { continue; }
			let mut ham = vec![0u8; (istek.sutun * istek.satir) as usize];
			let kod = unsafe { velnosub_abi_audio_spectrum(kol, istek.ilk, istek.adet, istek.sutun, istek.satir, ham.as_mut_ptr()) };
			let sonuc = if kod == 0 { Ok(ham) } else { Err(last_error()) };
			if giden.send((istek.nesil, istek.no, sonuc)).is_err() { break; }
			ctx.request_repaint();
		});
		Self { istek, sonuc, bekleyen: HashSet::new(), nesil }
	}
}

struct Parca { ham: Vec<u8>, doku: [Option<egui::TextureHandle>; 4] }

/// Ses görüntüsünün kareler arasında yaşayan durumu.
#[derive(Default)]
pub(super) struct Gosterge {
	/// Piksel başına örnek; yakınlaştırma düzeyi değişince güncellenir.
	ornek_px: f64,
	/// Etkin satır bir sonraki çizimde görünüme alınsın.
	pub kaydir: bool,
	/// Son fare tuşu ses görüntüsüne mi basıldı?
	pub odak: bool,
	/// Seçim çalınırken izlenen bitiş (örnek); sınır taşınınca oynatma ona uyar.
	pub calinan_son: Option<i64>,
	tutma: Tutma,
	son_yer: egui::Pos2,
	son_kaydirma: f64,
	tekerlek: f32,
	ustunde: bool,
	anahtar: u64,
	sema: Option<Sema>,
	dalga: Option<((i64, i64, i32), Vec<i16>, Vec<i16>)>,
	parca_anahtari: Option<(u64, i32, u32, String)>,
	parcalar: HashMap<i64, Parca>,
	hesapci: Option<Hesapci>,
}

impl Gosterge {
	/// Yeni açılan ses etkin satırı göstererek başlar.
	pub fn yeni() -> Self { Self { kaydir: true, ..Default::default() } }
}

fn hsl(h: f32, s: f32, l: f32) -> Color32 {
	let ust = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
	let alt = 2.0 * l - ust;
	let kanal = |kayma: f32| {
		let t = (h + kayma).rem_euclid(1.0);
		let deger = if 6.0 * t < 1.0 { alt + (ust - alt) * 6.0 * t }
			else if 2.0 * t < 1.0 { ust }
			else if 3.0 * t < 2.0 { alt + (ust - alt) * (2.0 / 3.0 - t) * 6.0 }
			else { alt };
		(deger * 255.0) as u8
	};
	Color32::from_rgb(kanal(1.0 / 3.0), kanal(0.0), kanal(-1.0 / 3.0))
}

impl Sema {
	fn oku(ad: &str) -> Self {
		let palet = ["Normal", "Inactive", "Selection", "Primary"].map(|bicem| {
			let deger = |alan: &str| ayarlar::metin(&format!("Colour/Schemes/{ad}/{bicem}/{alan}")).parse::<f32>().unwrap_or(0.0);
			let [h, s, l] = ["Hue", "Saturation", "Lightness"].map(|k| (deger(&format!("{k} Offset")), deger(&format!("{k} Scale"))));
			(0..=255).map(|i| {
				let al = |(taban, olcek): (f32, f32)| (taban + i as f32 / 255.0 * olcek).clamp(0.0, 255.0).trunc() / 255.0;
				hsl(al(h), al(s), al(l))
			}).collect()
		});
		let renk = |alan: &str| ["UI", "UI Focused"].map(|kip| ayarlar::asil_renk(&format!("Colour/Schemes/{ad}/{kip}/{alan}")));
		Self { ad: ad.into(), palet, acik: renk("Light"), koyu: renk("Dark"), secim: renk("Selection") }
	}
	fn renk(&self, bicem: Bicem, deger: f32) -> Color32 { self.palet[bicem as usize][(deger * 255.0) as usize] }
}

/// ABI'nin desibel değerini (0..255 = -80..0 dB) Aegisub'ın spektrum değerine çevirir.
fn spektrum_degeri(ham: u8) -> f32 {
	let genlik = 10f32.powf((f32::from(ham) / 255.0 - 1.0) * 4.0) * 128.0;
	if ham == 0 { 0.0 } else { (genlik * 0.65 + 1.0).log10() }
}

/// Ardışık eşit biçemli sütunları `(ilk, son, biçem)` olarak verir.
fn obekle(bicemler: &[Bicem]) -> impl Iterator<Item = (usize, usize, Bicem)> + '_ {
	let mut ilk = 0;
	bicemler.chunk_by(|a, b| a == b).map(move |obek| {
		let bas = ilk;
		ilk += obek.len();
		(bas, ilk, obek[0])
	})
}

impl GridApp {
	/// Etkin, seçili ve diğer satırların zamanlarını belgeyle eşitler.
	pub(super) fn ses_zamanini_tazele(&mut self, ses: &mut AudioSection) {
		let kip = ayarlar::sayi("Audio/Inactive Lines Display Mode");
		let yorumlar = ayarlar::acik("Audio/Display/Draw/Inactive Comments");
		let secili = self.selected_rows();
		let mut ozet = std::hash::DefaultHasher::new();
		(kip, yorumlar, self.secili, &secili, self.rows.len()).hash(&mut ozet);
		for satir in &self.rows { (satir.id, &satir.bas, &satir.son, satir.yorum).hash(&mut ozet); }
		let anahtar = ozet.finish();
		if ses.gosterge.anahtar == anahtar { return; }
		ses.gosterge.anahtar = anahtar;
		let mut liste = Vec::new();
		let al = |i: usize, bicem| {
			let satir = &self.rows[i];
			(bicem, satir.id, ass_ms(&satir.bas).unwrap_or(0), ass_ms(&satir.son).unwrap_or(0))
		};
		if let Some(etkin) = self.secili.filter(|&i| i < self.rows.len()) {
			liste.push(al(etkin, Bicem::Etkin));
			liste.extend(secili.iter().filter(|&&i| i != etkin).map(|&i| al(i, Bicem::Secili)));
			let uygun = |i: &usize| yorumlar || !self.rows[*i].yorum;
			let diger: Vec<usize> = match kip {
				1 | 2 => (0..etkin).rev().find(uygun).into_iter()
					.chain((etkin + 1..self.rows.len()).find(uygun).filter(|_| kip == 2)).collect(),
				3 => (0..self.rows.len()).filter(uygun).collect(),
				_ => Vec::new(),
			};
			liste.extend(diger.into_iter().filter(|i| *i != etkin && secili.binary_search(i).is_err()).map(|i| al(i, Bicem::Diger)));
		}
		if ses.zaman.yenile(liste) && ayarlar::acik("Audio/Auto/Scroll") { ses.gosterge.kaydir = true; }
	}

	/// Bekleyen sınır değişikliklerini satırlara yazar.
	pub(super) fn ses_zamanini_isle(&mut self, ses: &mut AudioSection) {
		let yeni: HashMap<c_int, (i64, i64)> = ses.zaman.degisenler().map(|satir| (satir.kimlik, satir.aralik())).collect();
		if yeni.is_empty() { return; }
		let satirlar = (0..self.rows.len()).filter(|&i| yeni.contains_key(&self.rows[i].id)).collect();
		let kimlikler: Vec<c_int> = self.rows.iter().map(|satir| satir.id).collect();
		self.satirlari_duzenle(satirlar, "Zaman işlendi", |i, satir| (satir.bas, satir.son) = yeni[&kimlikler[i]]);
		ses.zaman.islendi();
		self.ses_zamanini_tazele(ses);
	}

	/// Etkin satırın bekleyen aralığını değiştirir. Ses kapalıysa `false` döner.
	pub(super) fn ses_zamanini_degistir(&mut self, degistir: impl FnOnce(i64, i64) -> (i64, i64)) -> bool {
		if !self.ek.masaustu { return false; }
		self.sesle(|app, ses| {
			app.ses_zamanini_tazele(ses);
			let Some((bas, son)) = ses.zaman.aralik() else { return false };
			let (bas, son) = degistir(bas, son);
			ses.zaman.ayarla(bas, son);
			ses.gosterge.kaydir |= ayarlar::acik("Audio/Auto/Scroll");
			if ayarlar::acik("Audio/Auto/Commit") { app.ses_zamanini_isle(ses); }
			app.ses_bitisini_izle(ses);
			true
		}).unwrap_or(false)
	}

	/// Seçim çalınırken bitiş taşındıysa oynatma yeni bitişte durur.
	fn ses_bitisini_izle(&mut self, ses: &mut AudioSection) {
		let (Some(eski), Some((_, son))) = (ses.gosterge.calinan_son.filter(|_| ses.oynatma_denendi), ses.zaman.aralik()) else { return };
		let yeni = ms_ornek(son, ses.rate);
		if yeni == eski { return; }
		if yeni <= ses.konum { self.ses_durdur(ses); return; }
		self.ses_oynat(ses, ses.konum, yeni - ses.konum);
		ses.gosterge.calinan_son = Some(yeni);
	}

	/// Cetvel, dalga ya da spektrum ve kaydırma çubuğu; `ui` alanının tamamını kaplar.
	pub(super) fn ses_gostergesi(&mut self, ui: &mut egui::Ui, ses: &mut AudioSection) {
		self.ses_oynatma_yokla(ses);
		self.ses_zamanini_tazele(ses);
		if ses.oynatma_denendi { ui.ctx().request_repaint_after(Duration::from_millis(20)); }

		let alan = ui.max_rect();
		let yanit = ui.interact(alan, ui.scope_id().with("ses-gostergesi"), egui::Sense::click_and_drag());
		let cetvel = egui::Rect::from_min_size(alan.min, egui::vec2(alan.width(), CETVEL));
		let cubuk = egui::Rect::from_min_max(egui::pos2(alan.left(), alan.bottom() - CUBUK), alan.max);
		let dik = egui::Rect::from_min_max(cetvel.left_bottom(), cubuk.right_top());
		let gen = f64::from(alan.width().max(1.0));
		let hiz = f64::from(ses.rate);

		let (fare, basilan, degistirici, simdi) = ui.input(|girdi| (
			girdi.pointer.latest_pos(),
			[egui::PointerButton::Primary, egui::PointerButton::Secondary, egui::PointerButton::Middle]
				.into_iter().find(|&tus| girdi.pointer.button_pressed(tus)),
			girdi.modifiers, girdi.time,
		));
		let ustunde = yanit.contains_pointer() && fare.is_some_and(|fare| alan.contains(fare));
		let mut alindi = false;
		if ustunde && !ses.gosterge.ustunde && ayarlar::acik("Audio/Auto/Focus") { ses.gosterge.odak = true; alindi = true; }
		ses.gosterge.ustunde = ustunde;
		if basilan.is_some() { ses.gosterge.odak = ustunde; alindi = ustunde; }
		if alindi {
			// Tek harfli ses kısayolları metin alanında odak kalırsa çalışmaz.
			ui.memory_mut(|bellek| if let Some(odak) = bellek.focused() { bellek.surrender_focus(odak); });
		} else if ui.memory(|bellek| bellek.focused().is_some()) {
			// Odağı sonradan bir yazı alanı aldı (ör. yeni açılan pencere).
			ses.gosterge.odak = false;
		}

		if ustunde { self.ses_tekerlegi(ui, ses); }

		// --- yakınlaştırma: farenin (yoksa ortanın) altındaki zaman yerinde kalır ---
		let ornek_px = hiz / saniye_pikseli(ayarlar::sayi("Audio/Zoom/Horizontal"));
		let eski = ses.gosterge.ornek_px;
		let capa = fare.filter(|fare| ustunde && dik.contains(*fare)).map_or(gen / 2.0, |fare| f64::from(fare.x - dik.left()));
		let mut sol = ses.d0 as f64 / if eski > 0.0 { eski } else { ornek_px };
		if eski > 0.0 && eski != ornek_px { sol = (sol + capa) * eski / ornek_px - capa; }
		ses.gosterge.ornek_px = ornek_px;
		let toplam_px = ses.toplam as f64 / ornek_px;
		let ms_px = move |ms: i64| ms as f64 * hiz / 1000.0 / ornek_px;
		if std::mem::take(&mut ses.gosterge.kaydir) {
			if let Some((bas, son)) = ses.zaman.aralik().filter(|&(_, son)| son != 0) { sol = aralik_gorunume(sol, gen, ms_px(bas), ms_px(son)); }
		}
		if ses.oynatma_denendi && ses.konum >= 0 && ayarlar::acik("Audio/Lock Scroll on Cursor") {
			let (yer, kenar) = (ses.konum as f64 / ornek_px, gen / 20.0);
			if sol > 0.0 && yer < sol + kenar { sol = yer - kenar; }
			else if sol + gen < (yer + kenar).min(toplam_px - 1.0) { sol = yer - gen + kenar; }
		}

		// --- fare ---
		if let (Some(tus), Some(yer), true) = (basilan, fare, ustunde && ses.gosterge.tutma == Tutma::Yok) {
			ses.gosterge.son_yer = yer;
			ses.gosterge.tutma = match tus {
				_ if tus != egui::PointerButton::Primary && !dik.contains(yer) => Tutma::Yok,
				_ if cetvel.contains(yer) => Tutma::Cetvel,
				_ if cubuk.contains(yer) => Tutma::Cubuk,
				// Karaoke kipinde sınırlar hecelerindir.
				egui::PointerButton::Middle => Tutma::Yok,
				_ if self.ek.karaoke_acik => Tutma::Yok,
				_ => {
					let ms = ((sol + f64::from(yer.x - dik.left())) * ornek_px * 1000.0 / hiz) as i64;
					let tik = Self::ses_tiki(degistirici, 1000.0 / hiz * ornek_px);
					let sabit = self.ses_yapisma_noktalari(tik.yapis);
					if tus == egui::PointerButton::Primary { ses.zaman.sol_tik(ms, tik, &sabit); } else { ses.zaman.sag_tik(ms, tik.yapis, &sabit); }
					if ses.zaman.tutuluyor() { Tutma::Sinir(tus) } else { Tutma::Yok }
				}
			};
		}
		if let Some(yer) = fare {
			let oynadi = std::mem::replace(&mut ses.gosterge.son_yer, yer);
			let kayma = f64::from(yer.x - oynadi.x);
			match ses.gosterge.tutma {
				Tutma::Cetvel => sol -= kayma,
				Tutma::Cubuk => {
					let tutamac = Self::ses_tutamaci(gen, toplam_px);
					let bos = (gen - tutamac).max(1.0);
					sol = (toplam_px - gen) * (f64::from(yer.x - cubuk.left()) - tutamac / 2.0) / bos;
				}
				Tutma::Sinir(_) if yer != oynadi => {
					let ms = ((sol + f64::from(yer.x - dik.left())) * ornek_px * 1000.0 / hiz) as i64;
					let tik = Self::ses_tiki(degistirici, 1000.0 / hiz * ornek_px);
					let sabit = self.ses_yapisma_noktalari(tik.yapis);
					ses.zaman.tasi(ms, tik.yapis, &sabit);
					// Görünümden çıkan sınırın ardından kay.
					let uc = ses.zaman.tutulan_yer().map_or(0.0, |ms| ms_px(ms) - sol);
					if !(0.0..gen).contains(&uc) && simdi - ses.gosterge.son_kaydirma >= 0.05 {
						ses.gosterge.son_kaydirma = simdi;
						sol += if uc < 0.0 { uc - gen / 20.0 } else { uc - gen + gen / 20.0 };
					}
				}
				_ => {}
			}
			let basili = |tus| ui.input(|girdi| girdi.pointer.button_down(tus));
			match ses.gosterge.tutma {
				Tutma::Cetvel | Tutma::Cubuk if !basili(egui::PointerButton::Primary) => ses.gosterge.tutma = Tutma::Yok,
				Tutma::Sinir(tus) if !basili(tus) => {
					ses.gosterge.tutma = Tutma::Yok;
					ses.zaman.birak();
					if ayarlar::acik("Audio/Auto/Scroll") {
						let x = f64::from(yer.x - dik.left());
						if x < gen / 20.0 { sol -= gen / 3.0; } else if gen - x < gen / 20.0 { sol += gen / 3.0; }
					}
					if ayarlar::acik("Audio/Auto/Commit") {
						self.ses_zamanini_isle(ses);
						ses.gosterge.kaydir = false;
					}
					self.ses_bitisini_izle(ses);
				}
				_ => {}
			}
			if ustunde && dik.contains(yer) && basili(egui::PointerButton::Middle) {
				let ms = ((sol + f64::from(yer.x - dik.left())) * ornek_px * 1000.0 / hiz) as i64;
				if let Some(kare) = self.video.as_ref().map(|video| video.zamandaki_kare(ms)) { self.video_git(ui.ctx(), kare); }
			}
		}

		// Tam piksele oturan görünüm kayarken titremez, spektrum parçaları yeniden kullanılır.
		let sol = sol.min(toplam_px - gen).max(0.0).round();
		ses.d0 = ((sol * ornek_px).round() as i64).min(ses.toplam);
		ses.adet = ((gen * ornek_px).round() as i64).max(1);

		// --- çizim ---
		let ad = ayarlar::metin(if ses.mod_ == SesMod::Spektrum { "Colour/Audio Display/Spectrum" } else { "Colour/Audio Display/Waveform" });
		if ses.gosterge.sema.as_ref().is_none_or(|sema| sema.ad != ad) { ses.gosterge.sema = Some(Sema::oku(&ad)); }
		let sema = ses.gosterge.sema.take().unwrap();
		let x_px = |ms: i64| ms_px(ms) - sol;
		let mut bicemler = vec![Bicem::Normal; gen.ceil() as usize];
		for satir in &ses.zaman.satirlar {
			let (bas, son) = satir.aralik();
			let sutun = |ms| x_px(ms).round().clamp(0.0, gen.ceil()) as usize;
			for bicem in &mut bicemler[sutun(bas)..sutun(son).max(sutun(bas))] { *bicem = satir.bicem.max(*bicem); }
		}
		let boya = ui.painter_at(alan);
		for (ilk, son, bicem) in obekle(&bicemler) {
			boya.rect_filled(egui::Rect::from_x_y_ranges(dik.left() + ilk as f32..=dik.left() + son as f32, dik.y_range()), 0.0, sema.renk(bicem, 0.0));
		}
		let sutun = (gen.ceil() as usize).min((toplam_px - sol).max(0.0) as usize);
		if ses.mod_ == SesMod::Spektrum {
			Self::ses_spektrumu(ui, &boya, ses, &sema, dik, sol as i64, &bicemler[..sutun]);
		} else {
			Self::ses_dalgasi(&boya, ses, &sema, dik, &bicemler[..sutun]);
		}
		self.ses_sinirlari(&boya.with_clip_rect(dik.intersect(boya.clip_rect())), ses, dik, &x_px);

		// --- imleç: çalarken oynatma yeri, değilken fare ---
		let beyaz = egui::Stroke::new(1.0, Color32::WHITE);
		if ses.oynatma_denendi {
			if ses.konum >= 0 {
				let x = ses.konum as f64 / ornek_px - sol;
				if (0.0..=gen).contains(&x) { boya.vline(dik.left() + x as f32, dik.y_range(), beyaz); }
			}
		} else if let Some(yer) = fare.filter(|yer| ustunde && dik.contains(*yer) && ses.gosterge.tutma == Tutma::Yok) {
			boya.vline(yer.x, dik.y_range(), beyaz);
			if ayarlar::acik("Audio/Display/Draw/Cursor Time") {
				let ms = ((sol + f64::from(yer.x - dik.left())) * ornek_px * 1000.0 / hiz) as i64;
				let yazi = boya.layout_no_wrap(ms_ass(ms), egui::FontId::proportional(12.0), Color32::WHITE);
				let x = (yer.x - yazi.size().x / 2.0).clamp(dik.left() + 2.0, (dik.right() - yazi.size().x - 2.0).max(dik.left() + 2.0));
				for kayma in [egui::vec2(1.0, 1.0), egui::vec2(1.0, -1.0), egui::vec2(-1.0, 1.0), egui::vec2(-1.0, -1.0)] {
					boya.galley_with_override_text_color(egui::pos2(x, dik.top() + 2.0) + kayma, yazi.clone(), Color32::from_gray(64));
				}
				boya.galley(egui::pos2(x, dik.top() + 2.0), yazi, Color32::WHITE);
			}
		}
		if let Some(yer) = fare.filter(|_| ustunde || ses.gosterge.tutma != Tutma::Yok) {
			let ms = ((sol + f64::from(yer.x - dik.left())) * ornek_px * 1000.0 / hiz) as i64;
			let tik = Self::ses_tiki(degistirici, 1000.0 / hiz * ornek_px);
			let sinirda = dik.contains(yer) && !self.ek.karaoke_acik && (tik.alt || ses.zaman.sinira_yakin(ms, tik.duyarlik));
			if sinirda || cetvel.contains(yer) || matches!(ses.gosterge.tutma, Tutma::Sinir(_) | Tutma::Cetvel) {
				ui.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
			}
		}

		self.karaoke_sinirlari(ui, ses.rate, dik, &SesGorunumu { d0: ses.d0, adet: ses.adet, gen: alan.width() });
		let odak = usize::from(ses.gosterge.odak);
		Self::ses_cetveli(&boya, &sema, cetvel, sol, hiz / ornek_px, ses.toplam as f64 / hiz >= 3600.0, odak);
		let oran = gen / toplam_px.max(gen);
		boya.rect(cubuk, 0.0, sema.koyu[odak], egui::Stroke::new(1.0, sema.acik[odak]), egui::StrokeKind::Inside);
		let parca = |bas: f64, boy: f64| egui::Rect::from_min_size(cubuk.min + egui::vec2(bas as f32, 0.0), egui::vec2(boy as f32, CUBUK));
		if let Some((bas, son)) = ses.zaman.aralik().filter(|(bas, son)| son > bas) {
			boya.rect_filled(parca(ms_px(bas) * oran, (ms_px(son - bas) * oran).max(1.0)).intersect(cubuk), 0.0, sema.secim[odak]);
		}
		let tutamac = Self::ses_tutamaci(gen, toplam_px);
		boya.rect_filled(parca((sol * oran).min(gen - tutamac), tutamac), 0.0, sema.acik[odak]);
		ses.gosterge.sema = Some(sema);

		let hata = ses.spek_hata.clone().filter(|_| ses.mod_ == SesMod::Spektrum).or_else(|| ses.ses_durum.starts_with("oynatma olmadı").then(|| ses.ses_durum.clone()));
		if let Some(hata) = hata { boya.text(dik.center(), egui::Align2::CENTER_CENTER, hata, egui::FontId::proportional(12.0), ui.visuals().error_fg_color); }
	}

	fn ses_tutamaci(gen: f64, toplam: f64) -> f64 { (gen * gen / toplam.max(gen)).max(10.0) }

	fn ses_tiki(tuslar: Modifiers, ms_px: f64) -> Tik {
		let yapis = ayarlar::acik("Audio/Snap/Enable") != tuslar.shift;
		Tik {
			ctrl: tuslar.command, alt: tuslar.alt,
			duyarlik: (ayarlar::sayi("Audio/Start Drag Sensitivity") as f64 * ms_px) as i64,
			yapis: if yapis { (ayarlar::sayi("Audio/Snap/Distance") as f64 * ms_px) as i64 } else { 0 },
			surukle_zamanla: ayarlar::acik("Audio/Drag Timing"),
		}
	}

	/// Sınırların yapışabileceği ana kareler ve video konumu. Alt ile taşınan
	/// uçlar fareden uzak olabileceği için bütün ana kareler verilir.
	fn ses_yapisma_noktalari(&self, yapis: i64) -> Vec<i64> {
		let Some(video) = self.video.as_ref().filter(|_| yapis > 0) else { return Vec::new() };
		let mut yerler = Vec::new();
		if ayarlar::acik("Audio/Display/Draw/Keyframes in Dialogue Mode") { yerler.extend(video.keyframes().iter().map(|&kare| video.bas_zamani(kare))); }
		if ayarlar::acik("Audio/Display/Draw/Video Position") { yerler.push(video.kare_zamani(video.frame).into()); }
		yerler
	}

	/// Tekerlek kaydırır; Ctrl yatay, Shift dikey yakınlaştırır.
	fn ses_tekerlegi(&mut self, ui: &egui::Ui, ses: &mut AudioSection) {
		let olaylar: Vec<_> = ui.input(|girdi| girdi.events.iter().filter_map(|olay| match olay {
			egui::Event::MouseWheel { unit, delta, modifiers, .. } => Some((*unit, *delta, *modifiers)),
			_ => None,
		}).collect());
		for (birim, delta, tuslar) in olaylar {
			let cent = match birim { egui::MouseWheelUnit::Point => delta / 120.0, _ => delta };
			let yakinlastir = tuslar.command != ayarlar::acik("Audio/Wheel Default to Zoom") || tuslar.shift;
			if !yakinlastir {
				ses.gosterge.tekerlek = 0.0;
				let piksel = -120.0 * f64::from(if cent.y != 0.0 { cent.y } else { cent.x });
				ses.d0 = (ses.d0 as f64 + piksel * ses.gosterge.ornek_px) as i64;
				continue;
			}
			ses.gosterge.tekerlek += cent.y;
			let adim = ses.gosterge.tekerlek.trunc();
			ses.gosterge.tekerlek -= adim;
			if adim == 0.0 { continue; }
			if tuslar.shift { paneller::dikey_yakinligi_yaz(ayarlar::sayi("Audio/Zoom/Vertical") + 3 * adim as i64); }
			else { paneller::ayar_yaz("Audio/Zoom/Horizontal", (ayarlar::sayi("Audio/Zoom/Horizontal") + adim as i64).clamp(-50, 30)); }
		}
		ui.input_mut(|girdi| girdi.smooth_scroll_delta = egui::Vec2::ZERO);
	}

	fn ses_dalgasi(boya: &egui::Painter, ses: &mut AudioSection, sema: &Sema, dik: egui::Rect, bicemler: &[Bicem]) {
		if bicemler.is_empty() { return; }
		let adet = (bicemler.len() as f64 * ses.gosterge.ornek_px).round() as i64;
		let anahtar = (ses.d0, adet, bicemler.len() as i32);
		if ses.gosterge.dalga.as_ref().is_none_or(|(eski, ..)| *eski != anahtar) {
			let Ok((alt, ust)) = audio_peaks_cek(ses.handle, ses.d0, adet, anahtar.2) else { return };
			ses.gosterge.dalga = Some((anahtar, alt, ust));
		}
		let Some((_, alt, ust)) = &ses.gosterge.dalga else { return };
		let (orta, yarim, buyut) = (dik.center().y, dik.height() * 0.5, paneller::dikey_oran());
		let boy = |deger: i16| yarim * (f32::from(deger) / 32768.0 * buyut).clamp(-1.0, 1.0);
		let mut orgu = egui::Mesh::default();
		// ABI bir çağrıda en çok 2048 sütun verir; daha geniş panelde sütunlar kalınlaşır.
		let kalinlik = bicemler.len() as f32 / alt.len() as f32;
		for (i, (&alt, &ust)) in alt.iter().zip(ust).enumerate() {
			let x = dik.left() + i as f32 * kalinlik;
			let bicem = bicemler[((i as f32 * kalinlik) as usize).min(bicemler.len() - 1)];
			let (y1, y2) = (orta - boy(ust.max(0)), orta - boy(alt.min(0)));
			orgu.add_colored_rect(egui::Rect::from_x_y_ranges(x..=x + kalinlik, y1..=y2.max(y1 + 1.0)), sema.renk(bicem, 0.4));
		}
		boya.add(orgu);
	}

	fn ses_spektrumu(ui: &egui::Ui, boya: &egui::Painter, ses: &mut AudioSection, sema: &Sema, dik: egui::Rect, sol: i64, bicemler: &[Bicem]) {
		let satir = (dik.height().round() as i32).clamp(1, 256);
		let buyut = paneller::dikey_oran();
		let ornek_px = ses.gosterge.ornek_px;
		let anahtar = (ornek_px.to_bits(), satir, buyut.to_bits(), sema.ad.clone());
		let kol = ses.handle;
		let hesapci = ses.gosterge.hesapci.get_or_insert_with(|| Hesapci::yeni(kol, ui.ctx().clone()));
		if ses.gosterge.parca_anahtari.as_ref() != Some(&anahtar) {
			hesapci.nesil.fetch_add(1, Ordering::Relaxed);
			hesapci.bekleyen.clear();
			ses.gosterge.parcalar.clear();
			ses.gosterge.parca_anahtari = Some(anahtar);
			ses.spek_hata = None;
		}
		let son = sol + bicemler.len() as i64;
		if ses.gosterge.parcalar.len() > 200 {
			ses.gosterge.parcalar.retain(|&no, _| (no * PARCA - sol).abs() < 6000);
		}
		let nesil = hesapci.nesil.load(Ordering::Relaxed);
		for (_, no, sonuc) in hesapci.sonuc.try_iter().filter(|(gelen, ..)| *gelen == nesil) {
			hesapci.bekleyen.remove(&no);
			match sonuc {
				Ok(ham) => { ses.gosterge.parcalar.insert(no, Parca { ham, doku: Default::default() }); }
				Err(hata) => ses.spek_hata = Some(format!("Spektrum okunamadı: {hata}")),
			}
		}
		for no in sol / PARCA..=(son - 1).max(sol) / PARCA {
			let ilk = (no * PARCA) as f64 * ornek_px;
			let sutun = (((ses.toplam as f64 - ilk) / ornek_px) as i64).min(PARCA);
			if sutun <= 0 { break; }
			let Some(parca) = ses.gosterge.parcalar.get_mut(&no) else {
				if ses.spek_hata.is_none() && hesapci.bekleyen.insert(no) {
					let adet = ((sutun as f64 * ornek_px) as i64).max(1);
					let _ = hesapci.istek.send(ParcaIstegi { nesil, no, ilk: ilk as i64, adet, sutun: sutun as i32, satir });
				}
				continue;
			};
			let (gor_bas, gor_son) = ((no * PARCA).max(sol), (no * PARCA + sutun).min(son));
			if gor_son <= gor_bas { continue; }
			for (a, b, bicem) in obekle(&bicemler[(gor_bas - sol) as usize..(gor_son - sol) as usize]) {
				let doku = parca.doku[bicem as usize].get_or_insert_with(|| {
					let tablo: Vec<Color32> = (0..=255).map(|ham| sema.renk(bicem, (spektrum_degeri(ham) * buyut).clamp(0.0, 1.0))).collect();
					let mut pikseller = vec![Color32::BLACK; parca.ham.len()];
					for (i, &ham) in parca.ham.iter().enumerate() {
						let (x, y) = (i / satir as usize, i % satir as usize);
						pikseller[(satir as usize - 1 - y) * sutun as usize + x] = tablo[usize::from(ham)];
					}
					ui.ctx().load_texture("ses-spektrum", egui::ColorImage::new([sutun as usize, satir as usize], pikseller), egui::TextureOptions::LINEAR)
				});
				let (x1, x2) = (gor_bas + a as i64, gor_bas + b as i64);
				let u = |x: i64| (x - no * PARCA) as f32 / sutun as f32;
				let ekran = |x: i64| dik.left() + (x - sol) as f32;
				boya.image(doku.id(), egui::Rect::from_x_y_ranges(ekran(x1)..=ekran(x2), dik.y_range()),
					egui::Rect::from_min_max(egui::pos2(u(x1), 0.0), egui::pos2(u(x2), 1.0)), Color32::WHITE);
			}
		}
	}

	/// Saniye çizgileri, satır sınırları, ana kareler ve video konumu (altta kalandan üste).
	fn ses_sinirlari(&self, boya: &egui::Painter, ses: &AudioSection, dik: egui::Rect, x_px: &dyn Fn(i64) -> f64) {
		let gen = f64::from(dik.width());
		let yer = |ms: i64| Some(x_px(ms)).filter(|x| (-10.0..=gen + 10.0).contains(x)).map(|x| dik.left() + x.round() as f32);
		let bas_ms = ornek_ms(ses.d0, ses.rate);
		let son_ms = ornek_ms(ses.d0 + ses.adet, ses.rate);
		if ayarlar::acik("Audio/Display/Draw/Seconds") && x_px(1000) - x_px(0) >= 4.0 {
			let kalem = egui::Stroke::new(1.0, ayarlar::asil_renk("Colour/Audio Display/Seconds Line"));
			for x in (bas_ms / 1000..=son_ms / 1000).filter_map(|saniye| yer(saniye * 1000)) {
				boya.extend(egui::Shape::dotted_line(&[egui::pos2(x, dik.top()), egui::pos2(x, dik.bottom())], kalem.color, 3.0, 0.6));
			}
		}
		let kalinlik = ayarlar::sayi("Audio/Line Boundaries Thickness").max(1) as f32;
		let [bas_renk, son_renk, diger] = ["Colour/Audio Display/Line boundary Start", "Colour/Audio Display/Line boundary End",
			"Colour/Audio Display/Line Boundary Inactive Line"].map(ayarlar::asil_renk);
		for satir in ses.zaman.satirlar.iter().rev() {
			let etkin = satir.bicem == Bicem::Etkin;
			let (bas, son) = satir.aralik();
			for (ms, yon, renk) in [(bas, 1.0, if etkin { bas_renk } else { diger }), (son, -1.0, if etkin { son_renk } else { diger })] {
				let Some(x) = yer(ms) else { continue };
				boya.vline(x, dik.y_range(), egui::Stroke::new(kalinlik, renk));
				for (y, dikey) in [(dik.top(), 1.0), (dik.bottom(), -1.0)] {
					boya.add(egui::Shape::convex_polygon(
						vec![egui::pos2(x + AYAK * yon, y), egui::pos2(x, y), egui::pos2(x, y + AYAK * dikey)], renk, egui::Stroke::NONE));
				}
			}
		}
		let Some(video) = &self.video else { return };
		if ayarlar::acik("Audio/Display/Draw/Keyframes in Dialogue Mode") {
			let kalem = egui::Stroke::new(1.0, ayarlar::asil_renk("Colour/Audio Display/Keyframe"));
			let kareler = video.keyframes();
			let ilk = kareler.partition_point(|&kare| video.bas_zamani(kare) < bas_ms);
			for ms in kareler[ilk..].iter().map(|&kare| video.bas_zamani(kare)).take_while(|&ms| ms <= son_ms) {
				if let Some(x) = yer(ms) { boya.vline(x, dik.y_range(), kalem); }
			}
		}
		if ayarlar::acik("Audio/Display/Draw/Video Position") {
			if let Some(x) = yer(video.kare_zamani(video.frame).into()) {
				boya.vline(x, dik.y_range(), egui::Stroke::new(1.0, ayarlar::asil_renk("Colour/Audio Display/Play Cursor")));
			}
		}
	}

	/// Saat, dakika yalnız değiştiğinde yazılır (Aegisub `AudioDisplayTimeline`).
	fn ses_cetveli(boya: &egui::Painter, sema: &Sema, alan: egui::Rect, sol: f64, saniye_px: f64, saatli: bool, odak: usize) {
		let acik = sema.acik[odak];
		boya.rect_filled(alan, 0.0, sema.koyu[odak]);
		boya.hline(alan.x_range(), alan.bottom() - 0.5, egui::Stroke::new(1.0, acik));
		let (bolme, buyuk, ondalik) = cetvel_bolmesi(saniye_px);
		let bolme_px = bolme as f64 * saniye_px / 1000.0;
		let (mut son_yazi, mut son_saat, mut son_dakika) = (-1.0f32, if saatli { -1 } else { 0 }, -1);
		for cent in (sol / bolme_px).ceil() as i64.. {
			let x = (cent as f64 * bolme_px - sol) as f32;
			if x > alan.width() { break; }
			let ana = cent % buyuk == 0;
			boya.vline(alan.left() + x, alan.bottom() - if ana { 6.0 } else { 4.0 }..=alan.bottom(), egui::Stroke::new(1.0, acik));
			if !ana || x <= son_yazi { continue; }
			let ms = cent * bolme;
			let (saat, dakika, saniye) = (ms / 3_600_000, ms / 60_000 % 60, (ms % 60_000) as f64 / 1000.0);
			let bas = if saat != son_saat { format!("{saat}:{dakika:02}:") } else if dakika != son_dakika { format!("{dakika}:") } else { String::new() };
			(son_saat, son_dakika) = (saat, dakika);
			let en = if ondalik == 0 { 2 } else { ondalik + 3 };
			let yazi = boya.text(alan.left_top() + egui::vec2(x + 1.0, -0.5), egui::Align2::LEFT_TOP, format!("{bas}{saniye:0en$.ondalik$}"), egui::FontId::proportional(11.0), acik);
			son_yazi = yazi.right() - alan.left() + 4.0;
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use egui::{pos2, Event, PointerButton};

	/// 8 kHz ses, 1 kHz ton.
	fn dalga_dosyasi(ad: &str, saniye: u32) -> std::path::PathBuf {
		let veri: Vec<u8> = (0..saniye * 8000).flat_map(|i| (((i as f32 * 0.785).sin() * 12_000.0) as i16).to_le_bytes()).collect();
		let mut wav = b"RIFF".to_vec();
		wav.extend((36 + veri.len() as u32).to_le_bytes());
		wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
		wav.extend(8000u32.to_le_bytes());
		wav.extend(16000u32.to_le_bytes());
		wav.extend(b"\x02\0\x10\0data");
		wav.extend((veri.len() as u32).to_le_bytes());
		wav.extend(veri);
		let yol = std::env::temp_dir().join(format!("velnosub-ses-{ad}-{}.wav", std::process::id()));
		std::fs::write(&yol, wav).unwrap();
		yol
	}

	/// İlk satırı 1–3 sn, diğerleri 40–41 sn olan belge ve ses.
	fn uygulama(ad: &str, saniye: u32) -> (GridApp, std::path::PathBuf) {
		let kok = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
		std::env::set_var("VELNOSUB_CONFIG_JSON", kok.join("src/libresrc/default_config.json"));
		let mut app = GridApp::new(Some(kok.join("tools/cross/apk-ui/seed/karaskel-dene.ass").to_str().unwrap().into()), None);
		app.ek.masaustu = true;
		let hepsi = (0..app.rows.len()).collect();
		app.satirlari_duzenle(hepsi, "hazırlık", |i, satir| (satir.bas, satir.son) = if i == 0 { (1000, 3000) } else { (40_000, 41_000) });
		app.secim_yap(vec![0], 0);
		let yol = dalga_dosyasi(ad, saniye);
		let ses = GridApp::audio_open(yol.to_str().unwrap(), &std::sync::atomic::AtomicBool::new(false)).unwrap();
		app.load_audio(ses, yol.to_str().unwrap().into()).unwrap();
		(app, yol)
	}

	fn ciz(ctx: &egui::Context, saat: &mut f64, events: Vec<Event>, mut icerik: impl FnMut(&mut egui::Ui)) {
		*saat += 0.1;
		let mut cikti = ctx.run_ui(egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1069.0, 300.0))), time: Some(*saat), events, ..Default::default()
		}, |ui| { egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| icerik(ui)); });
		cikti.textures_delta.clear();
	}

	/// Dalgaya tıkladıktan sonra açılan pencerenin yazı alanı odağı alabilmeli.
	#[test]
	fn ses_odagi_yazi_alaninin_odagini_calmaz() {
		let _sira = belge_sirasi();
		let (mut app, yol) = uygulama("odak", 60);
		let (ctx, mut saat, mut metin) = (egui::Context::default(), 0.0, String::new());
		let tus = |pressed| Event::PointerButton { pos: pos2(100.0, 100.0), button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
		for olay in [vec![], vec![Event::PointerMoved(pos2(100.0, 100.0)), tus(true)], vec![tus(false)]] { ciz(&ctx, &mut saat, olay, |ui| app.ses_paneli(ui)); }
		assert!(app.audio.as_ref().unwrap().gosterge.odak);
		for olay in [vec![], vec![], vec![Event::Text("a".into())]] {
			ciz(&ctx, &mut saat, olay, |ui| {
				app.ses_paneli(ui);
				egui::Window::new("Bul").show(ui.ctx(), |ui| { let yanit = ui.text_edit_singleline(&mut metin); pencereler::ilk_odak(ui, &yanit); });
			});
		}
		assert_eq!((metin.as_str(), app.audio.as_ref().unwrap().gosterge.odak), ("a", false));
		app.ses_kapat();
		let _ = std::fs::remove_file(yol);
	}

	/// Modal pencere açıkken arkadaki satırlar kısayolla değişmemeli.
	#[test]
	fn modal_acikken_kisayol_calismaz() {
		let _sira = belge_sirasi();
		let (mut app, yol) = uygulama("modal", 60);
		let (ctx, mut saat) = (egui::Context::default(), 0.0);
		let x = || vec![Event::Key { key: egui::Key::X, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }];
		for olay in [vec![], vec![], x()] {
			ciz(&ctx, &mut saat, olay, |ui| {
				app.kisayollari_isle(ui);
				egui::Modal::new(egui::Id::unique("deneme")).show(ui.ctx(), |ui| ui.label("soru"));
			});
		}
		assert_eq!(app.secili, Some(0));
		for olay in [vec![], vec![], x()] { ciz(&ctx, &mut saat, olay, |ui| app.kisayollari_isle(ui)); }
		assert_eq!(app.secili, Some(1), "modal kapanınca kısayol çalışmalı");
		app.ses_kapat();
		let _ = std::fs::remove_file(yol);
	}

	/// Ses seçimi değil de video çalarken sınır taşımak oynatmayı değiştirmemeli.
	#[test]
	fn durdurulan_secim_artik_izlenmez() {
		let _sira = belge_sirasi();
		let (mut app, yol) = uygulama("izle", 60);
		app.audio.as_mut().unwrap().gosterge.calinan_son = Some(24_000);
		app.stop_timeline_playback();
		assert_eq!(app.audio.as_ref().unwrap().gosterge.calinan_son, None);
		app.ses_kapat();
		let _ = std::fs::remove_file(yol);
	}

	/// Görünümden kısa ses, bütün yakınlaştırma düzeyleri ve rastgele fare: çökmez,
	/// görünüm ve aralık geçerli kalır.
	#[test]
	fn uc_durumlarda_gecerli_kalir() {
		let _sira = belge_sirasi();
		let (mut app, yol) = uygulama("uc", 3);
		let (ctx, mut saat) = (egui::Context::default(), 0.0);
		let mut tohum = 7u32;
		let mut rast = |ust: u32| { tohum = tohum.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (tohum >> 8) % ust };
		for duzey in (-50..=30).chain([0]) {
			paneller::ayar_yaz("Audio/Zoom/Horizontal", duzey);
			app.audio.as_mut().unwrap().mod_ = if duzey % 2 == 0 { SesMod::Dalga } else { SesMod::Spektrum };
			for _ in 0..6 {
				let pos = pos2(rast(1100) as f32 - 15.0, rast(300) as f32);
				let button = if rast(3) == 0 { PointerButton::Secondary } else { PointerButton::Primary };
				let modifiers = [Modifiers::NONE, Modifiers::ALT, Modifiers::COMMAND, Modifiers::SHIFT][rast(4) as usize];
				let mut olaylar = vec![Event::PointerMoved(pos)];
				if rast(3) > 0 { olaylar.push(Event::PointerButton { pos, button, pressed: rast(2) == 0, modifiers }); }
				ciz(&ctx, &mut saat, olaylar, |ui| app.ses_paneli(ui));
				let ses = app.audio.as_ref().unwrap();
				assert!(ses.d0 >= 0 && ses.d0 <= ses.toplam && ses.adet > 0, "{} {}", ses.d0, ses.adet);
				assert!(ses.zaman.satirlar.iter().all(|satir| satir.aralik().0 >= 0 && satir.aralik().0 <= satir.aralik().1), "{:?}", ses.zaman);
				if rast(5) == 0 { app.ses_isle(Some(rast(2) == 0), rast(2) == 0); }
				if rast(9) == 0 { app.secim_yap(vec![0, 1], 0); }
			}
			if let Some(hata) = &app.audio.as_ref().unwrap().spek_hata { panic!("{duzey}: {hata}"); }
		}
		app.secili = None;
		app.rows.clear();
		ciz(&ctx, &mut saat, vec![Event::PointerMoved(pos2(100.0, 100.0))], |ui| app.ses_paneli(ui));
		app.ses_kapat();
		let _ = std::fs::remove_file(yol);
	}

	#[test]
	fn fareyle_zamanlama_aegisub_gibi() {
		let _sira = belge_sirasi();
		let (mut app, yol) = uygulama("fare", 60);

		let ctx = egui::Context::default();
		let mut saat = 0.0;
		let mut kare = |app: &mut GridApp, olaylar: Vec<Event>| {
			// Önceki karedeki yerleşim bilinsin diye boş bir kareyle başlar.
			for events in [Vec::new(), olaylar, Vec::new()] {
				saat += 0.1;
				let mut cikti = ctx.run_ui(egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1069.0, 300.0))), time: Some(saat), events, ..Default::default()
				}, |ui| { egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| app.ses_paneli(ui)); });
				cikti.textures_delta.clear();
			}
		};
		let git = |x: f32| Event::PointerMoved(pos2(x, 100.0));
		let tus = |x: f32, button, pressed| Event::PointerButton { pos: pos2(x, 100.0), button, pressed, modifiers: Modifiers::NONE };
		let tikla = |x, dugme| vec![git(x), tus(x, dugme, true), tus(x, dugme, false)];
		let aralik = |app: &GridApp| app.audio.as_ref().unwrap().zaman.aralik().unwrap();
		let belge = |app: &GridApp| { let satir = app.satir_al(0); (satir.bas, satir.son) };

		// %100'de saniye 50 pikseldir; görünüm dosyanın tamamı değildir.
		kare(&mut app, Vec::new());
		let ses = app.audio.as_ref().unwrap();
		assert_eq!((ses.d0, ses.adet / i64::from(ses.rate)), (0, 20));

		kare(&mut app, tikla(100.0, PointerButton::Primary));
		assert_eq!((aralik(&app), belge(&app)), ((2000, 3000), (1000, 3000)), "tıklama başlangıcı koyar, belge bekler");
		kare(&mut app, tikla(200.0, PointerButton::Secondary));
		assert_eq!(aralik(&app), (2000, 4000));
		kare(&mut app, vec![git(60.0), tus(60.0, PointerButton::Primary, true)]);
		kare(&mut app, vec![git(130.0)]);
		kare(&mut app, vec![git(125.0), tus(125.0, PointerButton::Primary, false)]);
		assert_eq!(aralik(&app), (1200, 2500), "sürüklemek yeni aralık çizer");
		kare(&mut app, vec![git(300.0)]);
		assert_eq!(aralik(&app), (1200, 2500), "bırakılınca fare izlenmez");

		app.ses_isle(Some(false), false);
		assert_eq!(belge(&app), (1200, 2500));
		assert!(!app.audio.as_ref().unwrap().zaman.degisti());
		app.geri_al();
		kare(&mut app, Vec::new());
		assert_eq!((aralik(&app), belge(&app)), ((1000, 3000), (1000, 3000)));

		// İşlenmeyen değişiklik satır değişince düşer, görünüm yeni satıra gider.
		kare(&mut app, tikla(100.0, PointerButton::Primary));
		app.secim_yap(vec![1], 1);
		kare(&mut app, Vec::new());
		assert_eq!((aralik(&app), belge(&app)), ((40_000, 41_000), (1000, 3000)));
		let ses = app.audio.as_ref().unwrap();
		let orta = ornek_ms(ses.d0 + ses.adet / 2, ses.rate);
		assert!((orta - 40_500).abs() < 50, "{orta}");

		// Tekerlek 120 piksel kaydırır.
		let once = app.audio.as_ref().unwrap().d0;
		kare(&mut app, vec![git(500.0), Event::MouseWheel {
			unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, 1.0), phase: egui::TouchPhase::Move,
			source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE,
		}]);
		let ses = app.audio.as_ref().unwrap();
		assert!((ornek_ms(once - ses.d0, ses.rate) - 2400).abs() <= 1, "{} {}", once, ses.d0);

		// Spektrum parçaları arka plandan gelir ve görünümün tamamını doldurur.
		app.audio.as_mut().unwrap().mod_ = SesMod::Spektrum;
		let bas = std::time::Instant::now();
		while app.audio.as_ref().unwrap().gosterge.parcalar.len() < 8 {
			kare(&mut app, Vec::new());
			assert_eq!(app.audio.as_ref().unwrap().spek_hata, None);
			assert!(bas.elapsed().as_secs() < 10);
			std::thread::sleep(Duration::from_millis(5));
		}
		let ham = &app.audio.as_ref().unwrap().gosterge.parcalar.values().next().unwrap().ham;
		assert!(ham.iter().any(|&deger| deger > 150), "ton görünmeli");
		app.ses_kapat();
		let _ = std::fs::remove_file(yol);
	}
}

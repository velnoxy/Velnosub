//! Video karelerini ve altyazı katmanını arayüzden ayrı bir iş parçacığında
//! hazırlar. Kare ile altyazısı birlikte gelir; yetişmeyen istek yenisiyle
//! değişir, böylece sürüklerken ara kareler birikmez.

use super::*;
use std::collections::BTreeMap;
use std::sync::{mpsc, Arc, Condvar, Mutex};

/// Çözülmüş kareler için bellek sınırı.
const BELLEK: usize = 160 << 20;

/// Altyazı katmanı isteği. `nesil` her yeniden açılan önizlemede değişir.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct AltIstek { pub h: c_int, pub nesil: u64, pub ms: i32 }

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Istek {
	pub kare: i32,
	/// Oynatılıyor: sonraki kareler önden çözülür.
	pub onde: bool,
	pub alt: Option<AltIstek>,
}

/// Altyazının yalnız dolu bölgesi ve videodaki yeri (0..1).
pub(super) struct Katman { pub resim: egui::ColorImage, pub yer: egui::Rect }

pub(super) struct Sonuc {
	pub kare: i32,
	/// `None`: görüntü bir önceki sonuçla aynı.
	pub resim: Option<Result<Arc<egui::ColorImage>, String>>,
	/// `None`: altyazı değişmedi ya da istenmedi.
	pub alt: Option<(AltIstek, Result<Option<Katman>, String>)>,
	pub sure_ms: u32,
}

#[derive(Default)]
struct Durum { istek: Option<Istek>, kapat: bool }

#[derive(Default)]
struct Ortak { durum: Mutex<Durum>, uyan: Condvar }

impl Ortak {
	fn kilitle(&self) -> std::sync::MutexGuard<'_, Durum> { self.durum.lock().unwrap_or_else(|e| e.into_inner()) }
}

pub(super) struct Cozucu {
	ortak: Arc<Ortak>,
	sonuclar: mpsc::Receiver<Sonuc>,
	is: Option<std::thread::JoinHandle<()>>,
}

impl Cozucu {
	pub(super) fn yeni(ctx: &egui::Context, video: c_int, gen: usize, yuk: usize, kareler: i32) -> Result<Self, String> {
		let ctx = ctx.clone();
		let mut tampon = Vec::new();
		Self::baslat(
			kareler, (BELLEK / (gen * yuk * 4).max(1)).clamp(3, 24),
			move |kare| video_kare(video, kare, gen, yuk).map(|bgra| bgra_to_image(&bgra, gen, yuk)),
			move |istek| altyazi_ciz(istek.h, istek.ms, gen, yuk, &mut tampon).map(|_| kirp(&tampon, gen, yuk)),
			move || ctx.request_repaint(),
		)
	}

	fn baslat(
		kareler: i32, sinir: usize,
		coz: impl FnMut(i32) -> Result<egui::ColorImage, String> + Send + 'static,
		altyazi: impl FnMut(AltIstek) -> Result<Option<Katman>, String> + Send + 'static,
		haber: impl Fn() + Send + 'static,
	) -> Result<Self, String> {
		let ortak = Arc::<Ortak>::default();
		let (gonder, sonuclar) = mpsc::channel();
		let paylasilan = ortak.clone();
		let is = std::thread::Builder::new().name("velnosub-kare".into())
			.spawn(move || calis(&paylasilan, kareler, sinir, coz, altyazi, |sonuc| { let _ = gonder.send(sonuc); haber(); }))
			.map_err(|hata| format!("Kare çözücüsü başlatılamadı: {hata}"))?;
		Ok(Self { ortak, sonuclar, is: Some(is) })
	}

	/// Bekleyen isteğin yerine geçer.
	pub(super) fn iste(&self, istek: Istek) {
		self.ortak.kilitle().istek = Some(istek);
		self.ortak.uyan.notify_one();
	}

	pub(super) fn al(&self) -> Option<Sonuc> { self.sonuclar.try_recv().ok() }
}

impl Drop for Cozucu {
	fn drop(&mut self) {
		self.ortak.kilitle().kapat = true;
		self.ortak.uyan.notify_one();
		if let Some(is) = self.is.take() { let _ = is.join(); }
	}
}

fn calis(
	ortak: &Ortak, kareler: i32, sinir: usize,
	mut coz: impl FnMut(i32) -> Result<egui::ColorImage, String>,
	mut altyazi: impl FnMut(AltIstek) -> Result<Option<Katman>, String>,
	mut gonder: impl FnMut(Sonuc),
) {
	let mut bellek = BTreeMap::<i32, Arc<egui::ColorImage>>::new();
	let mut son: Option<Istek> = None;
	let onden = 4.min(sinir as i32 - 2);
	loop {
		// Oynatırken boş kalan süre sıradaki eksik kareye harcanır.
		let siradaki = son.filter(|son| son.onde).and_then(|son|
			(son.kare + 1..=(son.kare + onden).min(kareler - 1)).find(|kare| !bellek.contains_key(kare)));
		let istek = {
			let mut durum = ortak.kilitle();
			while !durum.kapat && durum.istek.is_none() && siradaki.is_none() {
				durum = ortak.uyan.wait(durum).unwrap_or_else(|e| e.into_inner());
			}
			if durum.kapat { return; }
			durum.istek.take()
		};
		let Some(istek) = istek else {
			let Some(kare) = siradaki else { continue };
			match coz(kare) {
				Ok(resim) => { bellek.insert(kare, Arc::new(resim)); }
				// Hata, kare gerçekten istendiğinde bildirilir.
				Err(_) => if let Some(son) = son.as_mut() { son.onde = false; },
			}
			continue;
		};
		let bas = std::time::Instant::now();
		let resim = if son.is_some_and(|son| son.kare == istek.kare) { None } else {
			if !bellek.contains_key(&istek.kare) && son.is_some_and(|son| istek.kare < son.kare && son.kare - istek.kare <= sinir as i32) {
				// Geri gitmek ana kareden yeniden çözmeyi gerektirir; önceki kareler de
				// saklanır ki geri adımların her biri bunu yinelemesin.
				let bastan = (istek.kare - 11.min(sinir as i32 / 2)).max(0);
				for kare in bastan..istek.kare {
					if ortak.kilitle().istek.is_some() { break; }
					if bellek.contains_key(&kare) { continue; }
					let Ok(resim) = coz(kare) else { break };
					bellek.insert(kare, Arc::new(resim));
				}
			}
			Some(match bellek.get(&istek.kare) {
				Some(resim) => Ok(resim.clone()),
				None => coz(istek.kare).map(|resim| {
					let resim = Arc::new(resim);
					bellek.insert(istek.kare, resim.clone());
					resim
				}),
			})
		};
		while bellek.len() > sinir {
			// En uzak kare önce atılır.
			let (ilk, uc) = (*bellek.keys().next().unwrap(), *bellek.keys().next_back().unwrap());
			bellek.remove(&if istek.kare - ilk >= uc - istek.kare { ilk } else { uc });
		}
		let alt = istek.alt.filter(|_| son.and_then(|son| son.alt) != istek.alt).map(|alt| (alt, altyazi(alt)));
		// Çözülemeyen kare yeniden istenebilsin.
		let kare = if matches!(resim, Some(Err(_))) { -1 } else { istek.kare };
		son = Some(Istek { kare, onde: istek.onde && kare >= 0, ..istek });
		gonder(Sonuc { kare: istek.kare, resim, alt, sure_ms: bas.elapsed().as_millis() as u32 });
	}
}

/// Belgenin `ms` anındaki altyazısını RGBA olarak çizer; dolu piksel sayısını döndürür.
pub(super) fn altyazi_ciz(h: c_int, ms: i32, gen: usize, yuk: usize, tampon: &mut Vec<u8>) -> Result<c_int, String> {
	tampon.resize(gen * yuk * 4, 0);
	let sonuc = unsafe { velnosub_abi_render_frame(h, ms, tampon.as_mut_ptr(), tampon.len() as c_int) };
	if sonuc < 0 { Err(format!("önizleme karesi: {}", last_error())) } else { Ok(sonuc) }
}

fn kirp(tampon: &[u8], gen: usize, yuk: usize) -> Option<Katman> {
	// Kenarda bir piksel boşluk, ölçeklerken yazının kesilmiş görünmesini önler.
	let dolu = alfa_bbox(tampon, gen, yuk, 0)?.expand(1.0)
		.intersect(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(gen as f32, yuk as f32)));
	let (sol, ust, en, boy) = (dolu.left() as usize, dolu.top() as usize, dolu.width() as usize, dolu.height() as usize);
	let mut pixels = Vec::with_capacity(en * boy);
	for satir in tampon.chunks_exact(gen * 4).skip(ust).take(boy) {
		pixels.extend(satir[sol * 4..(sol + en) * 4].as_chunks::<4>().0.iter()
			.map(|p| if p[3] == 0 { Color32::TRANSPARENT } else { Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]) }));
	}
	let oran = egui::vec2(gen as f32, yuk as f32);
	Some(Katman {
		resim: egui::ColorImage::new([en, boy], pixels),
		yer: egui::Rect::from_min_max((dolu.min.to_vec2() / oran).to_pos2(), (dolu.max.to_vec2() / oran).to_pos2()),
	})
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::time::Duration;

	fn kur(sinir: usize, bekle: u64) -> (Cozucu, Arc<Mutex<Vec<i32>>>) {
		let cozulen = Arc::<Mutex<Vec<i32>>>::default();
		let kayit = cozulen.clone();
		let cozucu = Cozucu::baslat(100, sinir, move |kare| {
			std::thread::sleep(Duration::from_millis(bekle));
			kayit.lock().unwrap().push(kare);
			if kare == 99 { Err("bozuk".into()) } else { Ok(egui::ColorImage::filled([1, 1], Color32::from_gray(kare as u8))) }
		}, |_| Ok(None), || {}).unwrap();
		(cozucu, cozulen)
	}
	fn bekle(cozucu: &Cozucu) -> Sonuc { cozucu.sonuclar.recv_timeout(Duration::from_secs(5)).unwrap() }
	fn istek(kare: i32) -> Istek { Istek { kare, onde: false, alt: None } }

	#[test]
	fn yetismeyen_istekler_atlanir() {
		let (cozucu, _) = kur(8, 30);
		for kare in 10..60 { cozucu.iste(istek(kare)); }
		let mut son = bekle(&cozucu);
		let mut adet = 1;
		while son.kare != 59 { son = bekle(&cozucu); adet += 1; }
		assert!(adet <= 3, "{adet} sonuç geldi");
		assert_eq!(son.resim.unwrap().unwrap().pixels[0], Color32::from_gray(59));
	}

	#[test]
	fn oynatirken_onden_geri_giderken_toplu_cozer() {
		let (cozucu, cozulen) = kur(12, 0);
		cozucu.iste(Istek { onde: true, ..istek(20) });
		bekle(&cozucu);
		let sure = std::time::Instant::now();
		while cozulen.lock().unwrap().len() < 5 { assert!(sure.elapsed().as_secs() < 5); std::thread::yield_now(); }
		assert_eq!(*cozulen.lock().unwrap(), [20, 21, 22, 23, 24]);

		cozucu.iste(istek(19));
		bekle(&cozucu);
		let adet = cozulen.lock().unwrap().len();
		for kare in (14..19).rev() { cozucu.iste(istek(kare)); assert_eq!(bekle(&cozucu).kare, kare); }
		assert_eq!(cozulen.lock().unwrap().len(), adet, "geri adımlar bellekten gelmeli");
	}

	#[test]
	fn yalniz_degisen_gelir_hata_yinelenebilir() {
		let (cozucu, _) = kur(8, 0);
		let alt = |ms| Some(AltIstek { h: 1, nesil: 1, ms });
		cozucu.iste(Istek { alt: alt(5), ..istek(3) });
		let ilk = bekle(&cozucu);
		assert!(ilk.resim.is_some() && ilk.alt.is_some());
		cozucu.iste(Istek { alt: alt(6), ..istek(3) });
		let yalniz_alt = bekle(&cozucu);
		assert!(yalniz_alt.resim.is_none() && yalniz_alt.alt.is_some());
		for _ in 0..2 {
			cozucu.iste(istek(99));
			assert!(matches!(bekle(&cozucu).resim, Some(Err(_))));
		}
	}

	#[test]
	fn katman_dolu_bolgeye_kirpilir() {
		let mut tampon = vec![0u8; 10 * 8 * 4];
		tampon[(3 * 10 + 4) * 4..(3 * 10 + 4) * 4 + 4].copy_from_slice(&[255, 0, 0, 255]);
		let katman = kirp(&tampon, 10, 8).unwrap();
		assert_eq!(katman.resim.size, [3, 3]);
		assert_eq!(katman.resim.pixels[4], Color32::RED);
		assert_eq!(katman.yer, egui::Rect::from_min_max(egui::pos2(0.3, 0.25), egui::pos2(0.6, 0.625)));
		assert!(kirp(&[0; 320], 10, 8).is_none());
	}
}

//! Ses paneli görünür aralık matematiği — egui/ABI bağımsız saf fonksiyonlar.
//!
//! `Gorunum::d0` görünür aralığın ilk örneği, `adet` görünür örnek sayısı,
//! `gen` ise çizim genişliğidir (piksel). Tüm dönüşümler görünür aralığa
//! kırpılır; ara çarpımlar `i128` ile taşmadan hesaplanır.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gorunum {
	pub d0: i64,
	pub adet: i64,
	pub gen: f32,
}

/// Görünür aralığın geçerli olup olmadığını denetler: genişlik pozitif,
/// görünür örnek sayısı da pozitif olmalı.
fn gecerli(g: &Gorunum) -> bool {
	g.gen.is_finite() && g.gen > 0.0 && g.adet > 0
}

/// Piksel → görünür aralık içindeki örnek. Aralık dışı x ve geçersiz
/// görünüm `d0` döndürür; sonuç `d0..=d0+adet` aralığına kırpılır.
pub fn px_to_ornek(x: f32, g: &Gorunum) -> i64 {
	if !gecerli(g) || !x.is_finite() {
		return g.d0;
	}
	let x = x.clamp(0.0, g.gen) as f64;
	let gen = g.gen as f64;
	let adet = g.adet as i128;
	let pay = (x / gen * adet as f64).round() as i128;
	(g.d0 as i128 + pay).clamp(i64::MIN as i128, i64::MAX as i128) as i64
}

/// Görünür aralık içindeki örnek → piksel. Aralık dışı örnek en yakın
/// kenara kırpılır; geçersiz görünüm 0 döndürür.
pub fn ornek_to_px(s: i64, g: &Gorunum) -> f32 {
	if !gecerli(g) {
		return 0.0;
	}
	let alt = g.d0 as i128;
	let ust = alt + g.adet as i128;
	let s = (s as i128).clamp(alt, ust);
	let px = (s - alt) as f64 / g.adet as f64 * g.gen as f64;
	px.clamp(0.0, g.gen as f64) as f32
}

/// Görünür aralığı `capa_px` altındaki örneği sabit tutarak büyüt/küçült.
/// Yeni görünür örnek sayısı `[min(256, toplam), toplam]` aralığına,
/// `d0` ise `[0, toplam-adet]` aralığına kırpılır.
pub fn zoom_merkez(g: &mut Gorunum, carpan: f64, capa_px: f32, toplam: i64) {
	if !g.gen.is_finite() || g.gen <= 0.0 {
		return;
	}
	if toplam <= 0 {
		g.d0 = 0;
		g.adet = g.adet.max(1);
		return;
	}
	if !carpan.is_finite() || carpan <= 0.0 {
		return;
	}
	let eski_adet = g.adet.clamp(1, toplam);
	let alt_sinir = 256i64.min(toplam);
	let yeni_adet = ((eski_adet as f64 / carpan).round() as i64)
		.clamp(alt_sinir, toplam);
	let capa = if capa_px.is_finite() {
		capa_px.clamp(0.0, g.gen)
	} else {
		g.gen * 0.5
	};
	let oran = capa as f64 / g.gen as f64;
	let merkez = g.d0 as i128
		+ (oran * eski_adet as f64).round() as i128;
	let yeni_d0 = merkez
		- (oran * yeni_adet as f64).round() as i128;
	let maks = toplam - yeni_adet;
	g.adet = yeni_adet;
	g.d0 = yeni_d0.clamp(0, maks as i128) as i64;
}

/// Görünür aralığı yatay olarak kaydır. Pozitif `dx_px` içeriği sağa
/// taşır, yani daha eski örnekleri gösterir. Sonuç sarmaz; kenarda durur.
pub fn kaydir(g: &mut Gorunum, dx_px: f32, toplam: i64) {
	if !g.gen.is_finite() || g.gen <= 0.0 {
		return;
	}
	if toplam <= 0 {
		g.d0 = 0;
		return;
	}
	let adet = g.adet.clamp(1, toplam);
	let dx = if dx_px.is_finite() { dx_px } else { 0.0 };
	let delta = (dx as f64 / g.gen as f64 * adet as f64).round() as i128;
	let maks = toplam - adet;
	let yeni = g.d0 as i128 - delta;
	g.adet = adet;
	g.d0 = yeni.clamp(0, maks as i128) as i64;
}

/// İki seçim ucunu küçük/büyük sırasına diz.
pub fn secim_normalize(a: i64, b: i64) -> (i64, i64) {
	if a <= b { (a, b) } else { (b, a) }
}

/// Örneği en yakın video karesi sınırına oturt: `round(ornek / adım) * adım`
/// (`adım = rate/fps`). `rate <= 0` veya `fps <= 0` ise girdi aynen döner.
pub fn kareye_oturt(ornek: i64, rate: i32, fps: f64) -> i64 {
	if rate <= 0 || !fps.is_finite() || fps <= 0.0 {
		return ornek;
	}
	let adim = rate as f64 / fps;
	if !adim.is_finite() || adim <= 0.0 {
		return ornek;
	}
	let kare = (ornek as f64 / adim).round();
	let sinir = kare * adim;
	if !sinir.is_finite() {
		return ornek;
	}
	sinir.round() as i64
}

/// `audio_info` dizgesinden gerçek örnekleme hızı ve kanal sayısını çıkar.
/// ABI biçimi: `"s16 48000Hz 2k 12345 örnek (0.26 sn)"` (kanal alanı `%dk`).
/// Eksik/bozuk alanlarda 48000 Hz / 2 kanal varsayılanı kullanılır.
pub fn ses_kunye_coz(info: &str) -> (i32, i32) {
	let mut rate = 48_000;
	let mut ch = 2;
	for parca in info.split_whitespace() {
		if let Some(v) = parca.strip_suffix("Hz") {
			if let Ok(r) = v.parse::<i32>() {
				if r > 0 {
					rate = r;
				}
			}
			continue;
		}
		if let Some(v) = parca.strip_suffix("ch").or_else(|| parca.strip_suffix('k')) {
			if let Ok(c) = v.parse::<i32>() {
				if (1..=64).contains(&c) {
					ch = c;
				}
			}
		}
	}
	(rate, ch)
}

// ---- Aegisub ses görüntüsü ----

/// Satırın dalgadaki görünümü; büyük olan küçüğün üstüne boyanır.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bicem { Normal, Diger, Secili, Etkin }

/// Sınırları sürüklenebilen satır. `uc` sınırların kendisidir: başlangıç
/// bitişin ötesine sürüklenince uçlar yer değiştirir, tutulan uç aynı kalır.
#[derive(Clone, Debug)]
pub struct ZamanSatiri {
	pub kimlik: i32,
	pub bicem: Bicem,
	pub degisti: bool,
	belge: (i64, i64),
	uc: [i64; 2],
	sol: usize,
}

impl ZamanSatiri {
	fn yeni(kimlik: i32, bicem: Bicem, belge: (i64, i64)) -> Self {
		let mut satir = Self { kimlik, bicem, degisti: false, belge, uc: [belge.0, belge.1], sol: 0 };
		satir.sirala();
		satir
	}
	fn sirala(&mut self) { if self.uc[1 - self.sol] < self.uc[self.sol] { self.sol = 1 - self.sol; } }
	pub fn aralik(&self) -> (i64, i64) { (self.uc[self.sol], self.uc[1 - self.sol]) }
}

/// Aegisub'ın `AudioTimingControllerDialogue` sınıfının karşılığı: işlenene
/// kadar yalnız burada duran sınır değişiklikleri (ms).
#[derive(Clone, Debug, Default)]
pub struct Zamanlama {
	pub satirlar: Vec<ZamanSatiri>,
	/// Sürüklenen sınırlar: (satır, uç).
	tutulan: Vec<(usize, usize)>,
	/// Alt ile topluca kaydırırken son fare zamanı.
	capa: Option<i64>,
}

/// Fare olayının ayarları; uzaklıklar ms'dir.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tik { pub ctrl: bool, pub alt: bool, pub duyarlik: i64, pub yapis: i64, pub surukle_zamanla: bool }

impl Zamanlama {
	fn etkin(&self) -> Option<&ZamanSatiri> { self.satirlar.first().filter(|satir| satir.bicem == Bicem::Etkin) }
	pub fn aralik(&self) -> Option<(i64, i64)> { self.etkin().map(ZamanSatiri::aralik) }
	pub fn degisti(&self) -> bool { self.satirlar.iter().any(|satir| satir.degisti) }
	pub fn degisenler(&self) -> impl Iterator<Item = &ZamanSatiri> { self.satirlar.iter().filter(|satir| satir.degisti) }

	/// Satırları belgeden yeniler; belgedeki zamanı değişmemiş satırın
	/// işlenmemiş değişikliği korunur. Etkin aralık değiştiyse `true` döner.
	pub fn yenile(&mut self, satirlar: impl IntoIterator<Item = (Bicem, i32, i64, i64)>) -> bool {
		let onceki = self.aralik();
		let eski: Vec<_> = std::mem::take(&mut self.satirlar).into_iter().filter(|satir| satir.degisti).collect();
		self.satirlar = satirlar.into_iter().map(|(bicem, kimlik, bas, son)| {
			if let Some(eski) = eski.iter().find(|eski| (eski.kimlik, eski.bicem, eski.belge) == (kimlik, bicem, (bas, son))) {
				return eski.clone();
			}
			let mut satir = ZamanSatiri::yeni(kimlik, bicem, (bas, son));
			// Zamanı verilmemiş satır, önceki satırın aralığını öneri olarak alır.
			if let Some((bas, son)) = onceki.filter(|_| bicem == Bicem::Etkin && son == 0) {
				(satir.uc, satir.sol, satir.degisti) = ([bas, son], 0, true);
			}
			satir
		}).collect();
		self.satirlar.sort_by_key(|satir| std::cmp::Reverse(satir.bicem));
		self.birak();
		match (onceki, self.aralik()) {
			(Some(a), Some(b)) => (a.0 - b.0).abs() >= 10 || (a.1 - b.1).abs() >= 10,
			(a, b) => a != b,
		}
	}

	/// Değişiklikler belgeye yazıldı.
	pub fn islendi(&mut self) {
		for satir in &mut self.satirlar { if std::mem::take(&mut satir.degisti) { satir.belge = satir.aralik(); } }
	}

	/// Etkin satırın sınırlarını doğrudan verir (pay ekleme, ince ayar).
	pub fn ayarla(&mut self, bas: i64, son: i64) {
		let Some(satir) = self.satirlar.first_mut().filter(|satir| satir.bicem == Bicem::Etkin) else { return };
		let bas = bas.max(0);
		(satir.uc, satir.sol, satir.degisti) = ([bas, son.max(bas)], 0, true);
	}

	/// Etkin ve seçili satırların başlangıç (`son`: bitiş) uçları.
	fn uclar(&self, son: bool) -> Vec<(usize, usize)> {
		self.satirlar.iter().enumerate().take_while(|(_, satir)| satir.bicem >= Bicem::Secili)
			.map(|(i, satir)| (i, if son { 1 - satir.sol } else { satir.sol })).collect()
	}

	pub fn sinira_yakin(&self, ms: i64, duyarlik: i64) -> bool {
		self.etkin().is_some_and(|satir| satir.uc.iter().any(|uc| (uc - ms).abs() <= duyarlik))
	}

	pub fn tutuluyor(&self) -> bool { !self.tutulan.is_empty() }
	pub fn tutulan_yer(&self) -> Option<i64> { self.tutulan.first().map(|&(i, uc)| self.satirlar[i].uc[uc]) }
	pub fn birak(&mut self) { self.tutulan.clear(); self.capa = None; }

	pub fn sol_tik(&mut self, ms: i64, tik: Tik, sabit: &[i64]) {
		self.birak();
		let Some(satir) = self.etkin() else { return };
		if tik.alt {
			self.capa = Some(ms);
			self.tutulan = self.uclar(false).into_iter().flat_map(|(i, uc)| [(i, uc), (i, 1 - uc)]).collect();
			return;
		}
		let (bas, son) = satir.aralik();
		let (bas_uzak, son_uzak) = ((bas - ms).abs(), (son - ms).abs());
		if bas_uzak > tik.duyarlik && son_uzak > tik.duyarlik {
			// Boş yere tıklamak başlangıcı koyar; sürüklenirse bitiş de belirlenir.
			let sol = self.uclar(false);
			let sag = if tik.surukle_zamanla { self.uclar(true) } else { sol.clone() };
			self.tutulan = sol;
			self.tasi(ms, tik.yapis, sabit);
			self.tutulan = sag;
			return;
		}
		let bas_mi = bas_uzak <= son_uzak;
		let (uc, yer) = if bas_mi { (satir.sol, bas) } else { (1 - satir.sol, son) };
		self.tutulan = vec![(0, uc)];
		if tik.ctrl {
			// Aynı noktadaki komşu satır sınırları birlikte sürüklenir.
			for (i, satir) in self.satirlar.iter().enumerate().skip(1) {
				self.tutulan.extend((0..2).filter(|&uc| satir.uc[uc] == yer).map(|uc| (i, uc)));
			}
		}
		if bas_mi { self.tasi(ms, tik.yapis, sabit); }
	}

	pub fn sag_tik(&mut self, ms: i64, yapis: i64, sabit: &[i64]) {
		self.birak();
		self.tutulan = self.uclar(true);
		self.tasi(ms, yapis, sabit);
	}

	/// Tutulan sınırları `ms` konumuna götürür, `yapis` uzaklığındaki en yakın
	/// işarete (`sabit` ya da tutulmayan bir satır sınırı) yapıştırır.
	pub fn tasi(&mut self, ms: i64, yapis: i64, sabit: &[i64]) {
		let Some(en_sol) = self.tutulan.iter().map(|&(i, uc)| self.satirlar[i].uc[uc]).min() else { return };
		let ms = ms.max(0);
		let kayma = self.capa.map(|capa| (ms - capa).max(-en_sol));
		for &(i, uc) in &self.tutulan {
			let satir = &mut self.satirlar[i];
			satir.uc[uc] = kayma.map_or(ms, |kayma| satir.uc[uc] + kayma);
			satir.degisti = true;
		}
		let mut fark: Option<i64> = None;
		if yapis > 0 {
			let digerleri: Vec<i64> = self.satirlar.iter().enumerate()
				.flat_map(|(i, satir)| (0..2).map(move |uc| ((i, uc), satir.uc[uc])))
				.filter(|(uc, _)| !self.tutulan.contains(uc)).map(|(_, yer)| yer).collect();
			for &(i, uc) in &self.tutulan {
				let yer = self.satirlar[i].uc[uc];
				for &isaret in sabit.iter().chain(&digerleri) {
					let yeni = isaret - yer;
					if yeni.abs() <= yapis && fark.is_none_or(|eski| yeni.abs() < eski.abs()) { fark = Some(yeni); }
				}
			}
		}
		let fark = fark.unwrap_or(0);
		for &(i, uc) in &self.tutulan { self.satirlar[i].uc[uc] += fark; }
		for &(i, _) in &self.tutulan { self.satirlar[i].sirala(); }
		if self.capa.is_some() { self.capa = Some(ms + fark); }
	}
}

/// Aegisub yakınlaştırma düzeyi (-50..=30) → saniyedeki piksel.
pub fn saniye_pikseli(duzey: i64) -> f64 {
	let carpan = match duzey {
		0.. => 100 + 25 * duzey,
		-5..=-1 => 100 + 10 * duzey,
		-11..=-6 => 50 + (duzey + 5) * 5,
		_ => (20 + duzey + 11).max(1),
	};
	50.0 * carpan as f64 / 100.0
}

/// Aralığı görünüme alan yeni sol kenar (piksel). Kenarlarda %5 pay bırakılır;
/// aralık zaten görünüyorsa ya da ortasındaysak görünüm yerinde kalır.
pub fn aralik_gorunume(sol: f64, gen: f64, bas: f64, son: f64) -> f64 {
	let pay = gen / 20.0;
	let ic = gen * 0.9;
	let (kenar, boy) = (sol + pay, son - bas);
	if bas >= kenar && son <= kenar + ic { sol }
	else if boy < ic { bas - (ic - boy) / 2.0 - pay }
	else if bas < kenar && son > kenar + ic { sol }
	else if son >= kenar && son < kenar + ic { son - ic - pay }
	else { bas - pay }
}

/// Cetvel bölmeleri: (küçük çentik ms, kaç çentikte bir yazı, saniyenin ondalığı).
pub fn cetvel_bolmesi(saniye_pikseli: f64) -> (i64, i64, usize) {
	match saniye_pikseli {
		p if p > 3000.0 => (1, 10, 2),
		p if p > 300.0 => (10, 10, 1),
		p if p > 30.0 => (100, 10, 0),
		p if p > 3.0 => (1000, 10, 0),
		p if p > 1.0 / 3.0 => (10_000, 6, 0),
		p if p > 1.0 / 9.0 => (60_000, 10, 0),
		_ => (600_000, 6, 0),
	}
}

#[cfg(test)]
mod testler {
	use super::*;

	#[test]
	fn sifir_genislik_ve_bos_aralik() {
		let g = Gorunum { d0: 100, adet: 1000, gen: 0.0 };
		assert_eq!(px_to_ornek(50.0, &g), 100);
		assert_eq!(ornek_to_px(500, &g), 0.0);

		let negatif = Gorunum { d0: 100, adet: 1000, gen: -4.0 };
		assert_eq!(px_to_ornek(50.0, &negatif), 100);
		assert_eq!(ornek_to_px(500, &negatif), 0.0);

		let bos = Gorunum { d0: 100, adet: 0, gen: 100.0 };
		assert_eq!(px_to_ornek(50.0, &bos), 100);
		assert_eq!(ornek_to_px(150, &bos), 0.0);
	}

	#[test]
	fn negatif_dx_ve_kaydirma_siniri() {
		let mut g = Gorunum { d0: 1000, adet: 1000, gen: 1000.0 };
		// İçerik sağa sürüklenir → görünür aralık geriye gider.
		kaydir(&mut g, -100.0, 5000);
		assert_eq!(g.d0, 1100);
		kaydir(&mut g, 100.0, 5000);
		assert_eq!(g.d0, 1000);
		// Sınırlar: başa ve sona yapışır, sarmaz.
		kaydir(&mut g, 9999.0, 5000);
		assert_eq!(g.d0, 0);
		kaydir(&mut g, -9999.0, 5000);
		assert_eq!(g.d0, 4000);
		// Boş ses: d0 sıfırda kalır.
		let mut bos = Gorunum { d0: 7, adet: 10, gen: 100.0 };
		kaydir(&mut bos, -50.0, 0);
		assert_eq!(bos.d0, 0);
	}

	#[test]
	fn zoom_min_max_ve_capa_sabit() {
		let mut g = Gorunum { d0: 4000, adet: 2000, gen: 1000.0 };
		// %50'deki örnek 5000; 2× yakınlaşınca 1000 örnek görünür
		// ve aynı örnek yine %50'de kalır.
		zoom_merkez(&mut g, 2.0, 500.0, 10_000);
		assert_eq!(g.adet, 1000);
		assert_eq!(g.d0, 4500);

		// Aşırı yakınlaşma alt sınırda (256) durur.
		zoom_merkez(&mut g, 1000.0, 0.0, 10_000);
		assert_eq!(g.adet, 256);
		assert_eq!(g.d0, 4500);

		// Aşırı uzaklaşma tüm sesi kapsar; d0 sıfıra kırpılır.
		zoom_merkez(&mut g, 0.001, 0.0, 10_000);
		assert_eq!(g.adet, 10_000);
		assert_eq!(g.d0, 0);

		// Toplam 256'dan küçükse üst sınır toplamdır.
		let mut k = Gorunum { d0: 0, adet: 100, gen: 500.0 };
		zoom_merkez(&mut k, 2.0, 250.0, 100);
		assert_eq!(k.adet, 100);
		assert_eq!(k.d0, 0);
	}

	#[test]
	fn secim_ters_yon() {
		assert_eq!(secim_normalize(500, 100), (100, 500));
		assert_eq!(secim_normalize(100, 500), (100, 500));
		assert_eq!(secim_normalize(42, 42), (42, 42));
		assert_eq!(secim_normalize(-5, 5), (-5, 5));
	}

	#[test]
	fn kare_yuvarlama() {
		// 25 fps @ 48 kHz → kare adımı 1920 örnek.
		assert_eq!(kareye_oturt(950, 48_000, 25.0), 0);
		assert_eq!(kareye_oturt(970, 48_000, 25.0), 1920);
		assert_eq!(kareye_oturt(1000, 48_000, 25.0), 1920);
		assert_eq!(kareye_oturt(2879, 48_000, 25.0), 1920);
		assert_eq!(kareye_oturt(2881, 48_000, 25.0), 3840);
		assert_eq!(kareye_oturt(-1000, 48_000, 25.0), -1920);
		// Geçersiz hız/fps girdiyi aynen döndürür.
		assert_eq!(kareye_oturt(1234, 0, 25.0), 1234);
		assert_eq!(kareye_oturt(1234, 48_000, 0.0), 1234);
		assert_eq!(kareye_oturt(1234, -48_000, -25.0), 1234);
	}

	#[test]
	fn tasma_ve_sinirlar() {
		let g = Gorunum { d0: i64::MAX - 5, adet: 10, gen: 100.0 };
		assert_eq!(px_to_ornek(100.0, &g), i64::MAX);
		// d0 = MAX-5, adet = 10 → MAX örneği görünür aralığın ortası.
		assert_eq!(ornek_to_px(i64::MAX, &g), 50.0);
		assert_eq!(ornek_to_px(i64::MIN, &g), 0.0);
		assert_eq!(px_to_ornek(f32::NAN, &g), g.d0);

		let genis = Gorunum { d0: 0, adet: i64::MAX, gen: 100.0 };
		assert_eq!(ornek_to_px(i64::MAX, &genis), 100.0);
		assert_eq!(px_to_ornek(100.0, &genis), i64::MAX);
	}

	#[test]
	fn ses_kunye_cozme() {
		assert_eq!(
			ses_kunye_coz("s16 44100Hz 1k 44100 örnek (1.00 sn)"),
			(44_100, 1)
		);
		assert_eq!(
			ses_kunye_coz("s16 48000Hz 2k 96000 örnek (2.00 sn)"),
			(48_000, 2)
		);
		assert_eq!(ses_kunye_coz("bozuk künye"), (48_000, 2));
		assert_eq!(ses_kunye_coz("s16 0Hz 0k"), (48_000, 2));
	}

	/// 1: etkin 1000–2000, 2: diğer 2000–3000.
	fn zamanlama() -> Zamanlama {
		let mut z = Zamanlama::default();
		z.yenile([(Bicem::Diger, 2, 2000, 3000), (Bicem::Etkin, 1, 1000, 2000)]);
		z
	}
	const TIK: Tik = Tik { ctrl: false, alt: false, duyarlik: 160, yapis: 0, surukle_zamanla: true };

	#[test]
	fn bos_yere_tiklamak_baslangici_koyar_surukleyince_bitisi() {
		let mut z = zamanlama();
		z.sol_tik(1500, TIK, &[]);
		assert_eq!(z.aralik(), Some((1500, 2000)));
		z.tasi(1800, 0, &[]);
		assert_eq!(z.aralik(), Some((1500, 1800)));
		// Bitiş başlangıcın soluna geçince uçlar yer değiştirir.
		z.tasi(1200, 0, &[]);
		assert_eq!(z.aralik(), Some((1200, 1500)));
		z.tasi(1900, 0, &[]);
		assert_eq!(z.aralik(), Some((1500, 1900)));
		z.sag_tik(2600, 0, &[]);
		assert_eq!(z.aralik(), Some((1500, 2600)));
		assert_eq!(z.degisenler().map(|satir| satir.kimlik).collect::<Vec<_>>(), [1]);
		// Sağ tık başlangıcın soluna düşerse aralık ters dönmez.
		z.sag_tik(700, 0, &[]);
		assert_eq!(z.aralik(), Some((700, 1500)));
	}

	#[test]
	fn sinira_tiklamak_yalniz_o_siniri_tutar() {
		let mut z = zamanlama();
		z.sol_tik(1950, TIK, &[]);
		assert_eq!((z.aralik(), z.degisti()), (Some((1000, 2000)), false), "bitişe tıklamak oynatmaz");
		z.tasi(2100, 0, &[]);
		assert_eq!(z.aralik(), Some((1000, 2100)));
		z.sol_tik(1050, TIK, &[]);
		assert_eq!(z.aralik(), Some((1050, 2100)));
		let kapali = Tik { surukle_zamanla: false, ..TIK };
		z.sol_tik(1500, kapali, &[]);
		z.tasi(1400, 0, &[]);
		assert_eq!(z.aralik(), Some((1400, 2100)), "sürükleyerek zamanlama kapalıyken başlangıç sürüklenir");
	}

	#[test]
	fn ctrl_bitisik_satiri_alt_hepsini_tasir() {
		let mut z = zamanlama();
		z.sol_tik(2000, Tik { ctrl: true, ..TIK }, &[]);
		z.tasi(2300, 0, &[]);
		assert_eq!(z.satirlar.iter().map(ZamanSatiri::aralik).collect::<Vec<_>>(), [(1000, 2300), (2300, 3000)]);

		let mut z = zamanlama();
		z.sol_tik(1500, Tik { alt: true, ..TIK }, &[]);
		z.tasi(3000, 0, &[]);
		assert_eq!(z.aralik(), Some((2500, 3500)));
		z.tasi(0, 0, &[]);
		assert_eq!(z.aralik(), Some((0, 1000)), "süre korunarak başta durur");
	}

	#[test]
	fn en_yakin_isarete_yapisir() {
		let mut z = zamanlama();
		z.sag_tik(2960, 50, &[2930]);
		assert_eq!(z.aralik(), Some((1000, 2930)));
		z.sag_tik(2980, 50, &[2930]);
		assert_eq!(z.aralik(), Some((1000, 3000)), "diğer satırın sınırı");
		z.sag_tik(2600, 50, &[2930]);
		assert_eq!(z.aralik(), Some((1000, 2600)));
	}

	#[test]
	fn degisiklik_satir_degisene_dek_bekler() {
		let mut z = zamanlama();
		z.sag_tik(1800, 0, &[]);
		assert!(!z.yenile([(Bicem::Etkin, 1, 1000, 2000), (Bicem::Diger, 2, 2500, 3000)]));
		assert_eq!((z.aralik(), z.degisti()), (Some((1000, 1800)), true));
		// Belgede zamanı değişen satırın bekleyen değişikliği düşer.
		assert!(z.yenile([(Bicem::Etkin, 1, 1000, 2200)]));
		assert_eq!((z.aralik(), z.degisti()), (Some((1000, 2200)), false));
		z.sag_tik(1800, 0, &[]);
		// Zamansız yeni satır önceki aralığı öneri olarak alır; zamanlı olan almaz.
		z.yenile([(Bicem::Etkin, 3, 0, 0)]);
		assert_eq!((z.aralik(), z.degisti()), (Some((1000, 1800)), true));
		z.yenile([(Bicem::Etkin, 4, 5000, 6000)]);
		assert_eq!((z.aralik(), z.degisti()), (Some((5000, 6000)), false));
		z.sag_tik(5503, 0, &[]);
		z.islendi();
		assert!(!z.yenile([(Bicem::Etkin, 4, 5000, 5500)]), "saniyenin yüzdesine yuvarlanmak kaydırmaz");
	}

	#[test]
	fn aegisub_yakinlastirma_ve_kaydirma() {
		assert_eq!([0, 30, -5, -6, -11, -12, -50].map(saniye_pikseli), [50.0, 425.0, 25.0, 22.5, 10.0, 9.5, 0.5]);
		// 1000 px görünüm, 5% pay.
		assert_eq!(aralik_gorunume(0.0, 1000.0, 100.0, 300.0), 0.0);
		assert_eq!(aralik_gorunume(0.0, 1000.0, 5000.0, 5200.0), 4600.0, "sığan aralık ortalanır");
		assert_eq!(aralik_gorunume(500.0, 1000.0, 0.0, 3000.0), 500.0, "ortasındayken durur");
		assert_eq!(aralik_gorunume(5000.0, 1000.0, 0.0, 2000.0), -50.0);
		assert_eq!(cetvel_bolmesi(50.0), (100, 10, 0));
	}
}

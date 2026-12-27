//! Vektör kırpma yolunun düğüm işlemleri (Aegisub `VisualToolVectorClip`).
//! egui/ABI bağımsızdır; koordinatlar betik (PlayRes) uzayındadır.

pub(crate) type Nokta = (f64, f64);

/// Yolun bir parçası; başlangıcı önceki düğümün son noktasıdır.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Dugum {
	Tasi(Nokta),
	Cizgi(Nokta),
	Egri([Nokta; 3]),
}

impl Dugum {
	pub(crate) fn son(self) -> Nokta {
		match self {
			Dugum::Tasi(p) | Dugum::Cizgi(p) => p,
			Dugum::Egri(p) => p[2],
		}
	}
}

/// `\clip(...)` değerini çözer. Dikdörtgen kırpma, spline ve bozuk yol `None` döner.
pub(crate) fn coz(deger: &str) -> Option<Vec<Dugum>> {
	let ic = deger.trim().strip_prefix('(')?.strip_suffix(')')?;
	let (carpan, cizim) = match ic.split_once(',') {
		Some((olcek, cizim)) => {
			let olcek: i32 = olcek.trim().parse().ok().filter(|o| (1..=30).contains(o))?;
			(f64::from(1u32 << (olcek - 1)), cizim)
		}
		None => (1.0, ic),
	};
	cizim_coz(cizim, carpan)
}

/// Çizim komutlarını (`m 0 0 l …`) çözer; `carpan` `\p` ölçeğinin böleni.
pub(crate) fn cizim_coz(cizim: &str, carpan: f64) -> Option<Vec<Dugum>> {
	let mut yol = Vec::new();
	let mut komut = ' ';
	let mut sayilar: Vec<f64> = Vec::new();
	for parca in cizim.split_whitespace() {
		if let Some(yeni) = parca.chars().next().filter(|c| c.is_ascii_alphabetic()) {
			if parca.len() != 1 || !matches!(yeni, 'm' | 'n' | 'l' | 'b') || !sayilar.is_empty() { return None; }
			komut = yeni;
			continue;
		}
		sayilar.push(parca.parse::<f64>().ok().filter(|s| s.is_finite())? / carpan);
		if sayilar.len() < if komut == 'b' { 6 } else { 2 } { continue; }
		let n = |i: usize| (sayilar[i * 2], sayilar[i * 2 + 1]);
		yol.push(match komut {
			'm' | 'n' => Dugum::Tasi(n(0)),
			'l' => Dugum::Cizgi(n(0)),
			'b' => Dugum::Egri([n(0), n(1), n(2)]),
			_ => return None,
		});
		sayilar.clear();
	}
	(sayilar.is_empty() && matches!(yol.first(), Some(Dugum::Tasi(_)))).then_some(yol)
}

pub(crate) fn yaz(yol: &[Dugum]) -> String { format!("({})", cizim_yaz(yol, 1.0)) }

pub(crate) fn cizim_yaz(yol: &[Dugum], carpan: f64) -> String {
	let sayi = |v: f64| {
		let metin = format!("{v:.2}");
		match metin.trim_end_matches('0').trim_end_matches('.') { "-0" => "0".to_owned(), kisa => kisa.to_owned() }
	};
	let mut cikti = String::new();
	let mut onceki = ' ';
	for dugum in yol {
		let (harf, noktalar): (char, &[Nokta]) = match dugum {
			Dugum::Tasi(p) => ('m', std::slice::from_ref(p)),
			Dugum::Cizgi(p) => ('l', std::slice::from_ref(p)),
			Dugum::Egri(p) => ('b', p),
		};
		if !cikti.is_empty() { cikti.push(' '); }
		if harf != onceki || harf == 'm' { cikti.push(harf); cikti.push(' '); }
		onceki = harf;
		cikti.push_str(&noktalar.iter().map(|p| format!("{} {}", sayi(p.0 * carpan), sayi(p.1 * carpan))).collect::<Vec<_>>().join(" "));
	}
	cikti
}

fn ucte(a: Nokta, b: Nokta, t: f64) -> Nokta { (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t) }

fn egri(a: Nokta, b: Nokta) -> Dugum { Dugum::Egri([ucte(a, b, 1.0 / 3.0), ucte(a, b, 2.0 / 3.0), b]) }

/// Yolun sonuna düz ya da eğri parça ekler; boş yol ilk noktayla başlar.
pub(crate) fn ekle(yol: &mut Vec<Dugum>, p: Nokta, egrisel: bool) {
	yol.push(match yol.last() {
		None => Dugum::Tasi(p),
		Some(son) if egrisel => egri(son.son(), p),
		Some(_) => Dugum::Cizgi(p),
	});
}

/// Her `Tasi` ile başlayan alt şeklin düğüm aralığı.
fn alt_sekiller(yol: &[Dugum]) -> Vec<std::ops::Range<usize>> {
	let baslar: Vec<usize> = (0..yol.len()).filter(|&i| matches!(yol[i], Dugum::Tasi(_))).collect();
	let sonlar = baslar.iter().skip(1).copied().chain([yol.len()]);
	baslar.iter().copied().zip(sonlar).map(|(bas, son)| bas..son).collect()
}

/// Alt şekillerin çizgilere açılmış hali; kapanış kenarı eklenmez.
pub(crate) fn cizgiler(yol: &[Dugum]) -> Vec<Vec<Nokta>> {
	alt_sekiller(yol).into_iter().map(|alt| {
		let mut cizgi = vec![yol[alt.start].son()];
		for &dugum in &yol[alt.start + 1..alt.end] {
			let bas = cizgi[cizgi.len() - 1];
			let adet = if matches!(dugum, Dugum::Egri(_)) { 32 } else { 1 };
			cizgi.extend((1..=adet).map(|i| uzerinde(bas, dugum, f64::from(i) / f64::from(adet))));
		}
		cizgi
	}).collect()
}

/// Çizilen şeklin sol üst ve sağ alt köşesi; denetim noktaları sayılmaz.
pub(crate) fn kutu(yol: &[Dugum]) -> Option<(Nokta, Nokta)> {
	cizgiler(yol).into_iter().flatten().fold(None, |kutu, p| Some(match kutu {
		None => (p, p),
		Some((a, b)) => ((p.0.min(a.0), p.1.min(a.1)), (p.0.max(b.0), p.1.max(b.1))),
	}))
}

/// Bütün noktaları (denetim noktaları dahil) dönüştürür.
pub(crate) fn cevir(yol: &mut [Dugum], f: impl Fn(Nokta) -> Nokta) {
	for dugum in yol {
		*dugum = match *dugum {
			Dugum::Tasi(p) => Dugum::Tasi(f(p)),
			Dugum::Cizgi(p) => Dugum::Cizgi(f(p)),
			Dugum::Egri(p) => Dugum::Egri(p.map(&f)),
		};
	}
}

/// Parça üzerinde `t` konumu.
fn uzerinde(bas: Nokta, dugum: Dugum, t: f64) -> Nokta {
	match dugum {
		Dugum::Tasi(p) => p,
		Dugum::Cizgi(p) => ucte(bas, p, t),
		Dugum::Egri([a, b, c]) => {
			let (ab, bc) = (ucte(ucte(bas, a, t), ucte(a, b, t), t), ucte(ucte(a, b, t), ucte(b, c, t), t));
			ucte(ab, bc, t)
		}
	}
}

/// `p`ye en yakın parça: (düğüm sırası, parça üzerindeki konum 0..1, uzaklık).
/// Kapanış kenarının sırası, alt şeklin bittiği yerdir (sonraki `Tasi` ya da `yol.len()`).
pub(crate) fn en_yakin(yol: &[Dugum], p: Nokta) -> Option<(usize, f64, f64)> {
	let uzaklik = |q: Nokta| (q.0 - p.0).hypot(q.1 - p.1);
	let mut en: Option<(usize, f64, f64)> = None;
	let mut bak = |sira: usize, bas: Nokta, dugum: Dugum| {
		for adim in 0..=48 {
			let t = f64::from(adim) / 48.0;
			let d = uzaklik(uzerinde(bas, dugum, t));
			if en.is_none_or(|(.., eski)| d < eski) { en = Some((sira, t, d)); }
		}
	};
	for (i, cift) in yol.windows(2).enumerate() {
		if !matches!(cift[1], Dugum::Tasi(_)) { bak(i + 1, cift[0].son(), cift[1]); }
	}
	for alt in alt_sekiller(yol) {
		if alt.len() > 2 { bak(alt.end, yol[alt.end - 1].son(), Dugum::Cizgi(yol[alt.start].son())); }
	}
	en
}

/// En yakın parçayı `t` konumundan ikiye böler; biçim değişmez.
pub(crate) fn araya_ekle(yol: &mut Vec<Dugum>, sira: usize, t: f64) {
	if sira == 0 || sira > yol.len() { return; }
	let bas = yol[sira - 1].son();
	match yol.get(sira).copied().unwrap_or(Dugum::Tasi(bas)) {
		// Kapanış kenarı: alt şeklin sonuna yeni nokta.
		Dugum::Tasi(_) => {
			let Some(ilk) = yol[..sira].iter().rev().find_map(|d| match d { Dugum::Tasi(p) => Some(*p), _ => None }) else { return };
			yol.insert(sira, Dugum::Cizgi(ucte(bas, ilk, t)));
		}
		dugum @ Dugum::Cizgi(_) => yol.insert(sira, Dugum::Cizgi(uzerinde(bas, dugum, t))),
		Dugum::Egri([a, b, c]) => {
			let (ab, orta, bc) = (ucte(bas, a, t), ucte(a, b, t), ucte(b, c, t));
			let (sol, sag) = (ucte(ab, orta, t), ucte(orta, bc, t));
			yol[sira] = Dugum::Egri([sag, bc, c]);
			yol.insert(sira, Dugum::Egri([ab, sol, ucte(sol, sag, t)]));
		}
	}
}

/// Düz parçayı eğriye, eğriyi düz parçaya çevirir.
pub(crate) fn donustur(yol: &mut Vec<Dugum>, sira: usize) {
	if sira > 0 && yol.get(sira).is_none_or(|d| matches!(d, Dugum::Tasi(_))) {
		// Kapanış kenarı önce gerçek bir parça olur.
		araya_ekle(yol, sira, 1.0);
	}
	let Some(bas) = sira.checked_sub(1).and_then(|i| yol.get(i)).map(|d| d.son()) else { return };
	match yol.get(sira).copied() {
		Some(Dugum::Cizgi(p)) => yol[sira] = egri(bas, p),
		Some(Dugum::Egri(p)) => yol[sira] = Dugum::Cizgi(p[2]),
		_ => {}
	}
}

/// Düğümü siler; başlangıç silinirse sonraki düğüm başlangıç olur.
pub(crate) fn sil(yol: &mut Vec<Dugum>, sira: usize) {
	if sira >= yol.len() { return; }
	let baslangic = matches!(yol.remove(sira), Dugum::Tasi(_));
	if baslangic {
		if let Some(dugum) = yol.get_mut(sira) { *dugum = Dugum::Tasi(dugum.son()); }
	}
}

/// Serbest çizimi sadeleştirir (Ramer–Douglas–Peucker).
pub(crate) fn sadelestir(noktalar: &[Nokta], pay: f64) -> Vec<Nokta> {
	let mut kalsin = vec![false; noktalar.len()];
	let mut isler = vec![(0, noktalar.len().saturating_sub(1))];
	for i in [0, noktalar.len().saturating_sub(1)] { if let Some(k) = kalsin.get_mut(i) { *k = true; } }
	while let Some((bas, son)) = isler.pop() {
		if son < bas + 2 { continue; }
		let (a, b) = (noktalar[bas], noktalar[son]);
		let (dx, dy) = (b.0 - a.0, b.1 - a.1);
		let boy2 = dx * dx + dy * dy;
		let (i, d) = (bas + 1..son).map(|i| {
			let p = noktalar[i];
			let t = if boy2 > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / boy2).clamp(0.0, 1.0) } else { 0.0 };
			(i, (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy))
		}).max_by(|x, y| x.1.total_cmp(&y.1)).unwrap();
		if d > pay { kalsin[i] = true; isler.extend([(bas, i), (i, son)]); }
	}
	noktalar.iter().zip(kalsin).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// Serbest çizimden kapalı yol. `yumusak` ise noktalardan geçen eğriler kurulur.
pub(crate) fn serbest(noktalar: &[Nokta], pay: f64, yumusak: bool) -> Vec<Dugum> {
	let p = sadelestir(noktalar, pay);
	if p.len() < 3 { return Vec::new(); }
	let mut yol = vec![Dugum::Tasi(p[0])];
	if !yumusak {
		yol.extend(p[1..].iter().map(|&p| Dugum::Cizgi(p)));
		return yol;
	}
	// Kapalı Catmull–Rom eğrisinin Bézier karşılığı.
	let n = p.len();
	for i in 0..n {
		let (once, a, b, sonra) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n], p[(i + 2) % n]);
		yol.push(Dugum::Egri([
			(a.0 + (b.0 - once.0) / 6.0, a.1 + (b.1 - once.1) / 6.0),
			(b.0 - (sonra.0 - a.0) / 6.0, b.1 - (sonra.1 - a.1) / 6.0),
			b,
		]));
	}
	yol
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn yol_okunur_yazilir() {
		let yol = coz("(2,m 0 0 l 20 0 20 20 b 10 20 6 20 0 10)").unwrap();
		assert_eq!(yaz(&yol), "(m 0 0 l 10 0 10 10 b 5 10 3 10 0 5)");
		assert_eq!(coz(&yaz(&yol)).unwrap(), yol);
		for bozuk in ["(1,2,3,4)", "(l 0 0)", "(m 0)", "(m 0 0 s 1 1 2 2 3 3)", "(m 0 l 1 1)", "m 0 0"] { assert_eq!(coz(bozuk), None, "{bozuk}"); }
	}

	#[test]
	fn dugum_islemleri() {
		let mut yol = coz("(m 0 0 l 10 0 10 10)").unwrap();
		let (sira, t, d) = en_yakin(&yol, (5.0, 0.2)).unwrap();
		assert_eq!((sira, t), (1, 0.5));
		assert!(d < 0.3);
		araya_ekle(&mut yol, sira, t);
		assert_eq!(yaz(&yol), "(m 0 0 l 5 0 10 0 10 10)");
		donustur(&mut yol, 1);
		assert_eq!(yaz(&yol), "(m 0 0 b 1.67 0 3.33 0 5 0 l 10 0 10 10)");
		donustur(&mut yol, 1);
		sil(&mut yol, 1);
		sil(&mut yol, 0);
		assert_eq!(yaz(&yol), "(m 10 0 l 10 10)");
		ekle(&mut yol, (0.0, 10.0), false);
		// Kapanış kenarı da seçilir ve eğriye çevrilir.
		let (sira, ..) = en_yakin(&yol, (5.0, 5.0)).unwrap();
		assert_eq!(sira, 3);
		donustur(&mut yol, sira);
		assert!(matches!(yol[3], Dugum::Egri(p) if p[2] == (10.0, 0.0)));
	}

	#[test]
	fn cizim_olcegi_korunur() {
		let yol = cizim_coz("m 0 0 l 80 0 80 40 b 60 40 20 40 0 40", 8.0).unwrap();
		assert_eq!(kutu(&yol), Some(((0.0, 0.0), (10.0, 5.0))));
		assert_eq!(cizim_yaz(&yol, 8.0), "m 0 0 l 80 0 80 40 b 60 40 20 40 0 40");
		assert_eq!(cizim_coz("m 0 0 s 1 1 2 2 3 3", 1.0), None);
		assert_eq!((cizim_coz("", 1.0), kutu(&[])), (None, None));
	}

	#[test]
	fn her_seklin_kapanis_kenari_secilir() {
		let cift = "m 0 0 l 10 0 10 10 m 50 0 l 60 0 60 10";
		let mut yol = cizim_coz(cift, 1.0).unwrap();
		let (sira, t, _) = en_yakin(&yol, (5.0, 5.0)).unwrap();
		assert_eq!((sira, t), (3, 0.5));
		araya_ekle(&mut yol, sira, t);
		assert_eq!(cizim_yaz(&yol, 1.0), "m 0 0 l 10 0 10 10 5 5 m 50 0 l 60 0 60 10");
		let mut yol = cizim_coz(cift, 1.0).unwrap();
		donustur(&mut yol, 3);
		assert!(matches!(yol[3], Dugum::Egri(p) if p[2] == (0.0, 0.0)));
		assert_eq!((yol.len(), en_yakin(&yol, (55.0, 5.0)).unwrap().0), (7, 7));
	}

	#[test]
	fn sekil_topluca_donusur() {
		let mut yol = cizim_coz("m 0 0 b 0 10 10 10 10 0", 1.0).unwrap();
		// Eğrinin tepesi denetim noktalarına değil, çizilen yere göredir.
		assert_eq!(kutu(&yol), Some(((0.0, 0.0), (10.0, 7.5))));
		cevir(&mut yol, |p| (p.0 * 2.0 + 1.0, -p.1));
		assert_eq!(cizim_yaz(&yol, 1.0), "m 1 0 b 1 -10 21 -10 21 0");
		assert_eq!(cizgiler(&yol)[0].len(), 33);
	}

	#[test]
	fn egri_bolununce_bicimi_korur() {
		let once = coz("(m 0 0 b 0 10 10 10 10 0)").unwrap();
		let mut sonra = once.clone();
		araya_ekle(&mut sonra, 1, 0.5);
		assert_eq!(sonra.len(), 3);
		let (a, b) = (uzerinde((0.0, 0.0), once[1], 0.25), uzerinde((0.0, 0.0), sonra[1], 0.5));
		assert!((a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
	}

	#[test]
	fn serbest_cizim() {
		let kare: Vec<Nokta> = (0..=10).map(|i| (f64::from(i), 0.0)).chain((1..=10).map(|i| (10.0, f64::from(i)))).collect();
		assert_eq!(yaz(&serbest(&kare, 0.5, false)), "(m 0 0 l 10 0 10 10)");
		let yumusak = serbest(&kare, 0.5, true);
		assert_eq!((yumusak.len(), yumusak[3].son()), (4, (0.0, 0.0)));
		assert!(serbest(&kare[..2], 0.5, false).is_empty());
	}
}

//! Shapery: çokgen işlemleri. Eğriler çizgilere açılarak hesaplanır.

use super::*;
use crate::yol;
use std::collections::HashMap;
use Alan::*;

pub(super) type Cokgen = Vec<Vec<Nokta>>;

/// Hesabın ızgarası: binde bir piksel.
const IZGARA: f64 = 1000.0;
const EN_COK_KENAR: usize = 20_000;

type Tam = (i64, i64);
fn tam(p: Nokta) -> Tam { ((p.0 * IZGARA).round() as i64, (p.1 * IZGARA).round() as i64) }

/// İki çokgenin sarım sayılarına göre bölge: `kural(a, b)` doğru olan yerler
/// dolu kalır. Kenarlar kesişimlerde bölünür; iki yanının doluluğu farklı
/// olan parçalar yeni sınırdır.
pub(super) fn bolge(a: &Cokgen, b: &Cokgen, kural: impl Fn(i32, i32) -> bool) -> Result<Cokgen, String> {
	let mut kenarlar: Vec<(Nokta, Nokta, bool)> = Vec::new();
	for (sekil, ikinci) in [(a, false), (b, true)] {
		for alt in sekil {
			for i in 0..alt.len() {
				let (p, q) = (tam(alt[i]), tam(alt[(i + 1) % alt.len()]));
				if p != q { kenarlar.push(((p.0 as f64, p.1 as f64), (q.0 as f64, q.1 as f64), ikinci)); }
			}
		}
	}
	if kenarlar.len() > EN_COK_KENAR { return Err("Şekil bu işlem için çok ayrıntılı; önce sadeleştir".into()); }
	// Soldan sağa süpürme: yalnız yatayda çakışan kenar çiftlerine bakılır.
	let mut sira: Vec<usize> = (0..kenarlar.len()).collect();
	let sol = |i: usize| kenarlar[i].0 .0.min(kenarlar[i].1 .0);
	let sag = |i: usize| kenarlar[i].0 .0.max(kenarlar[i].1 .0);
	sira.sort_by(|&i, &j| sol(i).total_cmp(&sol(j)));
	let mut bolmeler: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; kenarlar.len()];
	for (n, &i) in sira.iter().enumerate() {
		let (p, q, _) = kenarlar[i];
		for &j in sira[n + 1..].iter().take_while(|&&j| sol(j) <= sag(i)) {
			let (u, v, _) = kenarlar[j];
			if p.1.max(q.1) < u.1.min(v.1) || u.1.max(v.1) < p.1.min(q.1) { continue; }
			let (r, s, f) = ((q.0 - p.0, q.1 - p.1), (v.0 - u.0, v.1 - u.1), (u.0 - p.0, u.1 - p.1));
			let payda = r.0 * s.1 - r.1 * s.0;
			if payda != 0.0 {
				let (t, w) = ((f.0 * s.1 - f.1 * s.0) / payda, (f.0 * r.1 - f.1 * r.0) / payda);
				if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&w) { bolmeler[i].push(t); bolmeler[j].push(w); }
			} else if f.0 * r.1 == f.1 * r.0 {
				// Aynı doğru üzerinde: uçlar birbirini böler.
				let yer = |o: Nokta, y: Nokta, n: Nokta| ((n.0 - o.0) * y.0 + (n.1 - o.1) * y.1) / (y.0 * y.0 + y.1 * y.1);
				bolmeler[i].extend([yer(p, r, u), yer(p, r, v)].into_iter().filter(|t| (0.0..=1.0).contains(t)));
				bolmeler[j].extend([yer(u, s, p), yer(u, s, q)].into_iter().filter(|t| (0.0..=1.0).contains(t)));
			}
		}
	}
	let mut parcalar: Vec<(Tam, Tam, bool)> = Vec::new();
	for ((p, q, ikinci), mut t) in kenarlar.into_iter().zip(bolmeler) {
		t.sort_by(f64::total_cmp);
		let n: Vec<Tam> = t.into_iter().map(|t| ((p.0 + (q.0 - p.0) * t).round() as i64, (p.1 + (q.1 - p.1) * t).round() as i64)).collect();
		parcalar.extend(n.windows(2).filter(|c| c[0] != c[1]).map(|c| (c[0], c[1], ikinci)));
	}
	// Sarım taraması için parçalar yüksekliğe göre kovalara konur.
	let (ust, alt) = parcalar.iter().fold((i64::MAX, i64::MIN), |(u, a), p| (u.min(p.0 .1).min(p.1 .1), a.max(p.0 .1).max(p.1 .1)));
	let kova = |y: i64| ((y - ust) * 256 / (alt - ust).max(1)).clamp(0, 256) as usize;
	let mut kovalar: Vec<Vec<usize>> = vec![Vec::new(); 257];
	for (i, p) in parcalar.iter().enumerate() { for k in &mut kovalar[kova(p.0 .1.min(p.1 .1))..=kova(p.0 .1.max(p.1 .1))] { k.push(i); } }
	let dolu = |x: f64, y: f64| {
		let (mut wa, mut wb) = (0, 0);
		for &i in &kovalar[kova(y.floor() as i64)] {
			let (p, q, ikinci) = parcalar[i];
			let (p, q) = ((p.0 as f64, p.1 as f64), (q.0 as f64, q.1 as f64));
			if (p.1 <= y) == (q.1 <= y) { continue; }
			if p.0 + (y - p.1) * (q.0 - p.0) / (q.1 - p.1) > x {
				let yon = if q.1 > p.1 { 1 } else { -1 };
				if ikinci { wb += yon } else { wa += yon }
			}
		}
		kural(wa, wb)
	};
	let (mut gorulen, mut sinir) = (std::collections::HashSet::new(), Vec::new());
	for &(p, q, _) in &parcalar {
		if !gorulen.insert((p.min(q), p.max(q))) { continue; }
		let (dx, dy) = ((q.0 - p.0) as f64, (q.1 - p.1) as f64);
		let boy = dx.hypot(dy) / 0.05;
		let (mx, my) = ((p.0 + q.0) as f64 / 2.0, (p.1 + q.1) as f64 / 2.0);
		let (bir, iki) = (dolu(mx - dy / boy, my + dx / boy), dolu(mx + dy / boy, my - dx / boy));
		if bir != iki { sinir.push(if bir { (p, q) } else { (q, p) }); }
	}
	Ok(zincirle(&sinir).into_iter().map(|alt| alt.into_iter().map(|p| (p.0 as f64 / IZGARA, p.1 as f64 / IZGARA)).collect()).collect())
}

/// Yönlü kenarları kapalı halkalara bağlar; doğru üzerindeki ara noktalar atılır.
pub(super) fn zincirle(kenarlar: &[(Tam, Tam)]) -> Vec<Vec<Tam>> {
	let mut cikan: HashMap<Tam, Vec<usize>> = HashMap::new();
	for (i, k) in kenarlar.iter().enumerate() { cikan.entry(k.0).or_default().push(i); }
	let (mut kullanildi, mut halkalar) = (vec![false; kenarlar.len()], Vec::new());
	for bas in 0..kenarlar.len() {
		if kullanildi[bas] { continue; }
		let (mut halka, mut simdiki, mut kapali) = (Vec::new(), bas, false);
		loop {
			kullanildi[simdiki] = true;
			let (p, q) = kenarlar[simdiki];
			halka.push(p);
			if q == kenarlar[bas].0 { kapali = true; break; }
			// Birden çok yol varsa en keskin dönüş seçilir; halkalar kendini kesmez.
			let gelen = ((q.1 - p.1) as f64).atan2((q.0 - p.0) as f64);
			let aci = |i: usize| {
				let (a, b) = kenarlar[i];
				(((b.1 - a.1) as f64).atan2((b.0 - a.0) as f64) - gelen + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
			};
			let Some(sonraki) = cikan.get(&q).into_iter().flatten().copied().filter(|&i| !kullanildi[i]).max_by(|&i, &j| aci(i).total_cmp(&aci(j))) else { break };
			simdiki = sonraki;
		}
		if !kapali || halka.len() < 3 { continue; }
		let n = halka.len();
		let kalan: Vec<Tam> = (0..n).filter(|&i| {
			let (a, b, c) = (halka[(i + n - 1) % n], halka[i], halka[(i + 1) % n]);
			(b.0 - a.0) * (c.1 - b.1) != (b.1 - a.1) * (c.0 - b.0)
		}).map(|i| halka[i]).collect();
		if kalan.len() >= 3 { halkalar.push(kalan); }
	}
	halkalar
}

fn alan(n: &[Nokta]) -> f64 { (0..n.len()).map(|i| { let (a, b) = (n[i], n[(i + 1) % n.len()]); a.0 * b.1 - b.0 * a.1 }).sum::<f64>() / 2.0 }

const KOSELER: &[&str] = &["Yuvarlak", "Sivri", "Düz"];

/// Çokgenin çevresini `r` yarıçaplı kalemle çizer; parçaların hepsi aynı yöndedir.
fn cevre(sekil: &Cokgen, r: f64, kose: usize) -> Cokgen {
	let mut parcalar = Vec::new();
	let mut ekle = |mut p: Vec<Nokta>| { if alan(&p) < 0.0 { p.reverse(); } parcalar.push(p); };
	let adim = 2.0 * (1.0 - (0.1 / r).min(0.5)).acos();
	for alt in sekil {
		let n = alt.len();
		let normal = |i: usize| { let (a, b) = (alt[i % n], alt[(i + 1) % n]); let boy = (b.0 - a.0).hypot(b.1 - a.1); ((b.1 - a.1) / boy * r, -(b.0 - a.0) / boy * r) };
		for i in 0..n {
			let (a, b, m) = (alt[i], alt[(i + 1) % n], normal(i));
			ekle(vec![(a.0 + m.0, a.1 + m.1), (b.0 + m.0, b.1 + m.1), (b.0 - m.0, b.1 - m.1), (a.0 - m.0, a.1 - m.1)]);
			let s = normal(i + 1);
			let (capraz, nokta) = (m.0 * s.1 - m.1 * s.0, m.0 * s.0 + m.1 * s.1);
			if capraz.abs() < 1e-9 && nokta > 0.0 { continue; }
			// Boşluk dönüşün dış yanında kalır.
			let k = if capraz > 0.0 { 1.0 } else { -1.0 };
			let (u, v) = ((m.0 * k, m.1 * k), (s.0 * k, s.1 * k));
			let donus = capraz.atan2(nokta);
			let mut p = vec![b, (b.0 + u.0, b.1 + u.1)];
			if kose == 0 {
				let adet = (donus.abs() / adim).ceil() as usize;
				for j in 1..adet { let (si, co) = (donus * j as f64 / adet as f64).sin_cos(); p.push((b.0 + u.0 * co - u.1 * si, b.1 + u.0 * si + u.1 * co)); }
			} else if kose == 1 {
				let c = (donus / 2.0).cos();
				if c > 0.25 { let o = ((u.0 + v.0) / 2.0, (u.1 + v.1) / 2.0); p.push((b.0 + o.0 / (c * c), b.1 + o.1 / (c * c))); }
			}
			p.push((b.0 + v.0, b.1 + v.1));
			ekle(p);
		}
	}
	parcalar
}

/// Şekli `r` kadar büyütür (eksiyse küçültür).
pub(super) fn genislet(sekil: &Cokgen, r: f64, kose: usize) -> Result<Cokgen, String> {
	if r.abs() < 1e-6 { return Ok(sekil.clone()); }
	let temiz = temizle(sekil);
	let c = cevre(&temiz, r.abs(), kose);
	if r > 0.0 { bolge(&temiz, &c, |a, b| a != 0 || b != 0) } else { bolge(&temiz, &c, |a, b| a != 0 && b == 0) }
}

fn temizle(sekil: &Cokgen) -> Cokgen {
	sekil.iter().map(|alt| {
		let mut n = alt.clone();
		n.dedup_by_key(|p| tam(*p));
		while n.len() > 1 && tam(n[0]) == tam(n[n.len() - 1]) { n.pop(); }
		n
	}).filter(|n| n.len() > 2).collect()
}

fn kaydir(sekil: &Cokgen, x: f64, y: f64) -> Cokgen { sekil.iter().map(|alt| alt.iter().map(|p| (p.0 + x, p.1 + y)).collect()).collect() }

fn sinirlar(sekil: &Cokgen) -> Option<[f64; 4]> {
	let mut n = sekil.iter().flatten().peekable();
	n.peek()?;
	Some(n.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |k, p| [k[0].min(p.0), k[1].min(p.1), k[2].max(p.0), k[3].max(p.1)]))
}

pub(super) fn yaz(sekil: &Cokgen) -> String {
	sekil.iter().filter(|a| a.len() > 1).map(|alt| {
		let n: Vec<String> = alt.iter().map(|p| format!("{} {}", sayi(p.0), sayi(p.1))).collect();
		format!("m {} l {}", n[0], n[1..].join(" "))
	}).collect::<Vec<_>>().join(" ")
}

/// Satırın çiziminin ekrandaki hali: ölçek, hizalama ve Z dönüşü uygulanmış.
fn sekil_al(b: &Baglam, s: &Satir) -> Result<Cokgen, String> {
	let (aralik, p) = crate::ass_tags::cizim_bul(&s.metin).ok_or("Satır bir çizim (\\p) değil")?;
	let yol = yol::cizim_coz(&s.metin[aralik], crate::ass_tags::cizim_carpani(p)).ok_or("Çizim okunamadı (B-spline desteklenmiyor)")?;
	let (k, konum, h) = ((b.sayi(s, "fscx") / 100.0, b.sayi(s, "fscy") / 100.0), b.konum(s), b.hiza(s) - 1);
	let sekil: Cokgen = yol::cizgiler(&yol).into_iter().map(|alt| alt.into_iter().map(|p| (p.0 * k.0, p.1 * k.1)).collect()).collect();
	// libass hizalarken eğrilerin denetim noktalarını da kapsayan kutunun boyunu kullanır.
	let noktalar: Vec<Nokta> = yol.iter().flat_map(|d| match d { yol::Dugum::Tasi(p) | yol::Dugum::Cizgi(p) => vec![*p], yol::Dugum::Egri(p) => p.to_vec() }).collect();
	let [x0, y0, x1, y1] = sinirlar(&vec![noktalar]).ok_or("Çizim boş")?;
	let (az, cok) = ((x0, y0), (x1, y1));
	let (x, y) = (konum.0 - (cok.0 - az.0) * k.0 * f64::from(h % 3) / 2.0, konum.1 - (cok.1 - az.1) * k.1 * f64::from(2 - h / 3) / 2.0);
	let merkez = al(&s.metin, "org").and_then(|d| sayilar(&d)).filter(|n| n.len() == 2).map_or(konum, |n| (n[0], n[1]));
	let aci = b.sayi(s, "frz");
	Ok(temizle(&kaydir(&sekil, x, y)).into_iter().map(|alt| alt.into_iter().map(|p| satir::dondur(p, merkez, aci)).collect()).collect())
}

/// Ekrandaki şekli satıra geri yazar; satırın dönüşümü çizimin içine işlenmiştir.
fn sekil_koy(b: &Baglam, s: &Satir, sekil: &Cokgen) -> Satir {
	let konum = b.konum(s);
	let mut metin = Metin::oku(&s.metin);
	metin.birimler.truncate(1);
	metin.birimler[0].yazi.clear();
	metin.bas_sil(&["org", "frz", "fscx", "fscy", "an", "a", "p", "move", "pos"]);
	for (ad, deger) in [("an", "7".to_string()), ("pos", cift(konum)), ("fscx", "100".into()), ("fscy", "100".into()), ("frz", "0".into()), ("p", "1".into())] { metin.koy(ad, deger); }
	metinle(s, format!("{}{}", metin.yaz(), yaz(&kaydir(sekil, -konum.0, -konum.1))))
}

fn klip_sekli(metin: &str) -> Result<Cokgen, String> {
	let m = Metin::oku(metin);
	let deger = m.al("clip").or_else(|| m.al("iclip")).ok_or("Satırda \\clip yok")?;
	if sayilar(deger).is_some() { return Ok(vec![klip_noktalari(metin)?]); }
	yol::coz(deger).map(|y| temizle(&yol::cizgiler(&y))).ok_or_else(|| "Klip okunamadı".into())
}

fn tek(b: &Baglam, satirlar: &[Satir], mut f: impl FnMut(&Satir, Cokgen) -> Result<Cokgen, String>) -> Sonuc {
	her_biri(satirlar, |_, s| {
		let yeni = f(s, sekil_al(b, s)?)?;
		if yeni.is_empty() { Err("Sonuç boş kaldı".into()) } else { Ok(sekil_koy(b, s, &yeni)) }
	})
}

/// Çizimin kendisini (satırın konumuna dokunmadan) değiştirir.
fn hamla(satirlar: &[Satir], f: impl Fn(Vec<yol::Dugum>) -> Vec<yol::Dugum>) -> Sonuc {
	her_biri(satirlar, |_, s| {
		let (aralik, p) = crate::ass_tags::cizim_bul(&s.metin).ok_or("Satır bir çizim (\\p) değil")?;
		let k = crate::ass_tags::cizim_carpani(p);
		let yol = yol::cizim_coz(&s.metin[aralik.clone()], k).ok_or("Çizim okunamadı")?;
		Ok(metinle(s, format!("{}{}{}", &s.metin[..aralik.start], yol::cizim_yaz(&f(yol), k), &s.metin[aralik.end..])))
	})
}

const ISLEMLER: &[&str] = &["Birleştir", "Kesişim", "Çıkar", "Dışla (ortak yeri boşalt)"];
fn islem(n: usize) -> fn(i32, i32) -> bool {
	match n { 0 => |a, b| a != 0 || b != 0, 1 => |a, b| a != 0 && b != 0, 2 => |a, b| a != 0 && b == 0, _ => |a, b| (a != 0) != (b != 0) }
}

pub(super) const ARACLAR: &[Arac] = &[
	Arac { kume: "Shapery", ad: "Şekilleri işle (Pathfinder)", aciklama: "Seçili çizimleri ilkinin üzerinde tek çizimde toplar.", alanlar: &[Sec("islem", "İşlem", ISLEMLER)], calis: |b, s, d| {
		if s.len() < 2 { return Err("En az iki çizim seç".into()); }
		let mut sonuc = sekil_al(b, &s[0])?;
		for x in &s[1..] { sonuc = bolge(&sonuc, &sekil_al(b, x)?, islem(d.n("islem")))?; }
		if sonuc.is_empty() { return Err("Sonuç boş kaldı".into()); }
		let mut cikti = vec![Vec::new(); s.len()];
		cikti[0].push(sekil_koy(b, &s[0], &sonuc));
		Ok(cikti)
	} },
	Arac { kume: "Shapery", ad: "Şekli klibiyle işle", aciklama: "Çizimi kendi klibiyle keser ve klibi siler (Shape clipper). \\iclip çıkarır.", alanlar: &[], calis: |b, s, _| tek(b, s, |s, sekil| {
		let ters = al(&s.metin, "clip").is_none();
		bolge(&sekil, &klip_sekli(&s.metin)?, islem(if ters { 2 } else { 1 }))
	}).map(|v| v.into_iter().map(|v| v.into_iter().map(|s| { let m = sil(&s.metin, &["clip", "iclip"]); metinle(&s, m) }).collect()).collect()) },
	Arac { kume: "Shapery", ad: "Kalınlaştır / incelt (Offsetting)", aciklama: "Şekli büyütür, küçültür ya da yalnız dış çizgisini bırakır.",
		alanlar: &[Sayi("kalinlik", "Kalınlık (eksi: içe)", 3.0), Sec("kose", "Köşeler", KOSELER), Sec("sonuc", "Sonuç", &["Bütün şekil", "Yalnız çizgisi", "Ortalanmış çizgi"])], calis: |b, s, d| tek(b, s, |_, sekil| {
			let (r, kose) = (d.s("kalinlik"), d.n("kose"));
			if r == 0.0 { return Err("Kalınlık sıfır olamaz".into()); }
			if d.n("sonuc") == 2 { return bolge(&Vec::new(), &cevre(&temizle(&sekil), r.abs() / 2.0, kose), |_, b| b != 0); }
			let yeni = genislet(&sekil, r, kose)?;
			if d.n("sonuc") == 0 { Ok(yeni) } else if r > 0.0 { bolge(&yeni, &sekil, islem(2)) } else { bolge(&sekil, &yeni, islem(2)) }
		}) },
	Arac { kume: "Shapery", ad: "Dış çizgi ve gölgeyi ayır (Expand)", aciklama: "Çizimin kenarlığını ve gölgesini ayrı çizim satırlarına çıkarır.", alanlar: &[], calis: |b, s, _| s.iter().map(|s| {
		let (sekil, dis, stil) = (sekil_al(b, s)?, b.sayi(s, "bord"), b.stil(s));
		let g = b.sayi(s, "shad");
		let eksen = |ad: &str| if al(&s.metin, ad).is_some() { b.sayi(s, ad) } else { g };
		let (gx, gy) = (eksen("xshad"), eksen("yshad"));
		let m = Metin::oku(&s.metin);
		let kat = |sekil: &Cokgen, ad: &str, katman: i32| {
			let mut y = sekil_koy(b, s, sekil);
			let (renk, alfa) = (m.durum(0, &format!("{ad}c"), &stil), m.durum(0, &format!("{ad}a"), &stil));
			let mut k = Metin::oku(&y.metin);
			k.bas_sil(&["c", "3c", "4c", "alpha", "1a", "3a", "4a", "bord", "xbord", "ybord", "shad", "xshad", "yshad"]);
			for (ad, d) in [("c", renk), ("1a", alfa), ("bord", "0".into()), ("shad", "0".into())] { k.koy(ad, d); }
			y.metin = k.yaz();
			y.katman += katman;
			y
		};
		let kenar = if dis > 0.0 { genislet(&sekil, dis, 0)? } else { sekil.clone() };
		let mut cikti = Vec::new();
		if gx != 0.0 || gy != 0.0 { cikti.push(kat(&bolge(&kaydir(&kenar, gx, gy), &kenar, islem(2))?, "4", 0)); }
		if dis > 0.0 { cikti.push(kat(&bolge(&kenar, &sekil, islem(2))?, "3", 1)); }
		cikti.push(kat(&sekil, "1", 2));
		Ok(cikti)
	}).collect() },
	Arac { kume: "Shapery", ad: "Üst üste gelenleri kırp (Trim)", aciklama: "Her çizimden, kendisinden sonra gelen çizimlerin kapladığı yeri çıkarır.", alanlar: &[], calis: |b, s, _| {
		let sekiller: Vec<Cokgen> = s.iter().map(|s| sekil_al(b, s)).collect::<Result<_, _>>()?;
		(0..s.len()).map(|i| {
			let mut k = sekiller[i].clone();
			for ust in &sekiller[i + 1..] { k = bolge(&k, ust, islem(2))?; }
			Ok(if k.is_empty() { Vec::new() } else { vec![sekil_koy(b, &s[i], &k)] })
		}).collect()
	} },
	Arac { kume: "Shapery", ad: "Aynı renklileri tek satırda topla (Merge)", aciklama: "Renkleri aynı olan çizimleri bir satıra koyar.", alanlar: &[], calis: |b, s, _| {
		let renk = |s: &Satir| { let (m, stil) = (Metin::oku(&s.metin), b.stil(s)); ["c", "3c", "4c", "1a", "3a", "4a", "bord", "shad", "blur"].map(|ad| m.durum(0, ad, &stil)) };
		let mut obekler: Vec<([String; 9], usize, Cokgen)> = Vec::new();
		for (i, x) in s.iter().enumerate() {
			let (r, sekil) = (renk(x), sekil_al(b, x)?);
			match obekler.iter_mut().find(|o| o.0 == r) { Some(o) => o.2 = bolge(&o.2, &sekil, islem(0))?, None => obekler.push((r, i, sekil)) }
		}
		let mut cikti = vec![Vec::new(); s.len()];
		for (_, i, sekil) in obekler { cikti[i].push(sekil_koy(b, &s[i], &sekil)); }
		Ok(cikti)
	} },
	Arac { kume: "Shapery", ad: "Şekil değiştir (Morph)", aciklama: "İki çizim seç: ilki, süresi boyunca kare kare ikincisine dönüşür.", alanlar: &[Sayi("ivme", "İvme", 1.0)], calis: |b, s, d| {
		let [ilk, son] = s else { return Err("Tam iki çizim seç".into()) };
		let (x, y) = (sekil_al(b, ilk)?, sekil_al(b, son)?);
		let kareler = hareket::karelere(b, ilk, 1)?;
		let adet = kareler.len().max(2) - 1;
		Ok(vec![kareler.into_iter().map(|(k, i)| sekil_koy(b, &Satir { metin: koy(&sil(&k.metin, &["move"]), "pos", cift(b.konum(ilk))), ..k }, &donusur(&x, &y, (i as f64 / adet as f64).powf(d.s("ivme").max(0.01))))).collect(), Vec::new()])
	} },
	Arac { kume: "Shapery", ad: "Gölge efekti", aciklama: "İç gölge ya da dolu 3B derinlik satırı üretir. Uzaklık 0 ise satırın gölgesi kullanılır.",
		alanlar: &[Sec("tur", "Tür", &["3B derinlik", "İç gölge"]), Sayi("x", "X", 0.0), Sayi("y", "Y", 0.0)], calis: |b, s, d| s.iter().map(|s| {
			let sekil = sekil_al(b, s)?;
			let g = b.sayi(s, "shad");
			let (x, y) = if d.s("x") != 0.0 || d.s("y") != 0.0 { (d.s("x"), d.s("y")) } else { (g, g) };
			if x == 0.0 && y == 0.0 { return Err("Gölge uzaklığı yok".into()); }
			let (stil, m) = (b.stil(s), Metin::oku(&s.metin));
			let boya = |sekil: &Cokgen, katman: i32| {
				let y = sekil_koy(b, s, sekil);
				let mut metin = sil(&y.metin, &["shad", "xshad", "yshad", "bord", "xbord", "ybord"]);
				for (ad, v) in [("c", m.durum(0, "4c", &stil)), ("1a", m.durum(0, "4a", &stil)), ("bord", "0".into()), ("shad", "0".into())] { metin = koy(&metin, ad, v); }
				Satir { katman: s.katman + katman, ..metinle(s, metin) }
			};
			let ust = |k: i32| Satir { katman: s.katman + k, ..metinle(s, koy(&sil(&s.metin, &["xshad", "yshad"]), "shad", "0")) };
			if d.n("tur") == 1 {
				return Ok(vec![ust(0), boya(&bolge(&sekil, &kaydir(&sekil, x, y), islem(2))?, 1)]);
			}
			// Her kenarın süpürdüğü paralelkenar + iki uçtaki şekil.
			let mut supuru: Cokgen = Vec::new();
			for alt in &sekil { for i in 0..alt.len() {
				let (p, q) = (alt[i], alt[(i + 1) % alt.len()]);
				let mut k = vec![p, q, (q.0 + x, q.1 + y), (p.0 + x, p.1 + y)];
				if alan(&k) < 0.0 { k.reverse(); }
				if alan(&k) > 0.0 { supuru.push(k); }
			} }
			let govde = bolge(&bolge(&sekil, &kaydir(&sekil, x, y), islem(0))?, &supuru, islem(0))?;
			Ok(vec![boya(&bolge(&govde, &sekil, islem(2))?, 0), ust(1)])
		}).collect() },
	Arac { kume: "Shapery", ad: "Köşeleri yumuşat (Corners)", aciklama: "Çizimin düz köşelerini yuvarlar, keser ya da içe oyar.", alanlar: &[Sec("tur", "Köşe", &["Yuvarlak", "İçe yuvarlak", "Kesik", "Diken"]), Sayi("r", "Yarıçap", 5.0)],
		calis: |_, s, d| hamla(s, |yol| koseler(&yol, d.s("r"), d.n("tur"))) },
	Arac { kume: "Shapery", ad: "Taşı, döndür, ölçekle (Transform)", aciklama: "Çizimin noktalarını kendi ortasına göre dönüştürür.",
		alanlar: &[Sayi("x", "X", 0.0), Sayi("y", "Y", 0.0), Sayi("aci", "Açı", 0.0), Sayi("gx", "Yatay %", 100.0), Sayi("gy", "Dikey %", 100.0)], calis: |_, s, d| hamla(s, |mut yol| {
			let Some((a, z)) = yol::kutu(&yol) else { return yol };
			let o = ((a.0 + z.0) / 2.0, (a.1 + z.1) / 2.0);
			yol::cevir(&mut yol, |p| {
				let q = satir::dondur((o.0 + (p.0 - o.0) * d.s("gx") / 100.0, o.1 + (p.1 - o.1) * d.s("gy") / 100.0), o, d.s("aci"));
				(q.0 + d.s("x"), q.1 + d.s("y"))
			});
			yol
		}) },
	Arac { kume: "Shapery", ad: "Sadeleştir (Manipulate)", aciklama: "Eğrileri çizgiye açar ve gereksiz noktaları atar.", alanlar: &[Sayi("pay", "İzin verilen sapma (px)", 0.5)], calis: |b, s, d| tek(b, s, |_, sekil| Ok(sadelestir(&sekil, d.s("pay")))) },
	Arac { kume: "Shapery", ad: "Çevreleyen dikdörtgen", aciklama: "Çizimi kutusuyla değiştirir.", alanlar: &[], calis: |_, s, _| hamla(s, |yol| yol::kutu(&yol).map_or(yol, |(a, z)|
		vec![yol::Dugum::Tasi(a), yol::Dugum::Cizgi((z.0, a.1)), yol::Dugum::Cizgi(z), yol::Dugum::Cizgi((a.0, z.1))])) },
	Arac { kume: "Shapery", ad: "Delikleri kapat", aciklama: "Şeklin içindeki boşlukları doldurur.", alanlar: &[], calis: |b, s, _| tek(b, s, |_, sekil| {
		// Birleştirilmiş şekilde dış sınırlar tek yönde, delikler ters yöndedir.
		Ok(bolge(&sekil, &Vec::new(), islem(0))?.into_iter().filter(|a| alan(a) > 0.0).collect())
	}) },
	Arac { kume: "Shapery", ad: "Konumu 0,0 yap", aciklama: "Çizim yerinde kalır, konum sıfırlanır.", alanlar: &[], calis: |b, s, _| yeniden_konumla(b, s, |_, _| (0.0, 0.0)) },
	Arac { kume: "Shapery", ad: "Konumu klip noktasına al", aciklama: "Çizim yerinde kalır, konum klibin ilk noktası olur.", alanlar: &[], calis: |b, s, _| {
		for (i, x) in s.iter().enumerate() { if klip_noktalari(&x.metin).map_or(true, |n| n.is_empty()) { return Err(format!("Seçimin {}. satırında \\clip yok", i + 1)); } }
		Ok(yeniden_konumla(b, s, |s, _| klip_noktalari(&s.metin).unwrap()[0])?.into_iter().map(|v| v.into_iter().map(|s| { let m = sil(&s.metin, &["clip", "iclip"]); metinle(&s, m) }).collect()).collect())
	} },
	Arac { kume: "Shapery", ad: "Konumu sol üst köşeye al", aciklama: "Çizim yerinde kalır, konum kutusunun köşesi olur.", alanlar: &[], calis: |b, s, _| yeniden_konumla(b, s, |_, k| (k[0], k[1])) },
	Arac { kume: "Shapery", ad: "Konumu ortaya al", aciklama: "Çizim yerinde kalır, konum kutusunun ortası olur.", alanlar: &[], calis: |b, s, _| yeniden_konumla(b, s, |_, k| ((k[0] + k[2]) / 2.0, (k[1] + k[3]) / 2.0)) },
	Arac { kume: "Shapery", ad: "Nokta sırasını ters çevir", aciklama: "Alt şekillerin çizim yönünü değiştirir.", alanlar: &[], calis: |b, s, _| tek(b, s, |_, mut sekil| { for a in &mut sekil { a.reverse(); } Ok(sekil) }) },
];

fn yeniden_konumla(b: &Baglam, satirlar: &[Satir], f: impl Fn(&Satir, [f64; 4]) -> Nokta) -> Sonuc {
	her_biri(satirlar, |_, s| {
		let sekil = sekil_al(b, s)?;
		let yer = f(s, sinirlar(&sekil).ok_or("Çizim boş")?);
		Ok(sekil_koy(b, &metinle(s, koy(&sil(&s.metin, &["move"]), "pos", cift(yer))), &sekil))
	})
}

pub(super) fn sadelestir(sekil: &Cokgen, pay: f64) -> Cokgen {
	sekil.iter().filter_map(|alt| {
		// Kapalı halka en uzak noktasından ikiye bölünür; yoksa kapanış köşesi kaybolur.
		let uzak = (0..alt.len()).max_by(|&i, &j| { let u = |i: usize| (alt[i].0 - alt[0].0).hypot(alt[i].1 - alt[0].1); u(i).total_cmp(&u(j)) })?;
		let mut n = yol::sadelestir(&alt[..=uzak], pay);
		n.pop();
		let kalan: Vec<Nokta> = alt[uzak..].iter().copied().chain([alt[0]]).collect();
		n.extend(yol::sadelestir(&kalan, pay));
		n.pop();
		(n.len() > 2).then_some(n)
	}).collect()
}

fn koseler(yol: &[yol::Dugum], r: f64, tur: usize) -> Vec<yol::Dugum> {
	use yol::Dugum::*;
	let mut cikti = Vec::new();
	let mut i = 0;
	while i < yol.len() {
		let son = yol[i + 1..].iter().position(|d| matches!(d, Tasi(_))).map_or(yol.len(), |s| i + 1 + s);
		let alt = &yol[i..son];
		i = son;
		if alt.iter().any(|d| matches!(d, Egri(_))) || alt.len() < 3 { cikti.extend_from_slice(alt); continue; }
		let mut n: Vec<Nokta> = alt.iter().map(|d| d.son()).collect();
		n.dedup();
		if n.len() > 1 && n[0] == n[n.len() - 1] { n.pop(); }
		let adet = n.len();
		for j in 0..adet {
			let (a, b, c) = (n[(j + adet - 1) % adet], n[j], n[(j + 1) % adet]);
			let uc = |u: Nokta| { let boy = (u.0 - b.0).hypot(u.1 - b.1); let k = r.min(boy / 2.0) / boy.max(1e-9); (b.0 + (u.0 - b.0) * k, b.1 + (u.1 - b.1) * k) };
			let (p, q) = (uc(a), uc(c));
			cikti.push(if j == 0 { Tasi(p) } else { Cizgi(p) });
			// Dörtte bir çember için Bézier katsayısı.
			let ara = |u: Nokta, v: Nokta, k: f64| (u.0 + (v.0 - u.0) * k, u.1 + (v.1 - u.1) * k);
			let ic = (p.0 + q.0 - b.0, p.1 + q.1 - b.1);
			match tur {
				0 => cikti.push(Egri([ara(p, b, 0.5523), ara(q, b, 0.5523), q])),
				1 => cikti.push(Egri([ara(p, ic, 0.5523), ara(q, ic, 0.5523), q])),
				2 => cikti.push(Cizgi(q)),
				_ => cikti.extend([Cizgi(ic), Cizgi(q)]),
			}
		}
	}
	cikti
}

/// Alt şekilleri eşit aralıklı noktalara çevirip aralarında geçer.
fn donusur(a: &Cokgen, b: &Cokgen, t: f64) -> Cokgen {
	const N: usize = 128;
	fn ornekle(alt: &[Nokta]) -> Vec<Nokta> {
		let n = alt.len();
		let boylar: Vec<f64> = (0..n).map(|i| (alt[(i + 1) % n].0 - alt[i].0).hypot(alt[(i + 1) % n].1 - alt[i].1)).collect();
		let toplam: f64 = boylar.iter().sum();
		let (mut i, mut gecen) = (0, 0.0);
		(0..N).map(|k| {
			let hedef = toplam * k as f64 / N as f64;
			while i + 1 < n && gecen + boylar[i] <= hedef { gecen += boylar[i]; i += 1; }
			let t = if boylar[i] > 0.0 { (hedef - gecen) / boylar[i] } else { 0.0 };
			let (p, q) = (alt[i], alt[(i + 1) % n]);
			(p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t)
		}).collect()
	}
	if t <= 0.0 { return a.clone(); }
	if t >= 1.0 { return b.clone(); }
	(0..a.len().max(b.len())).filter_map(|i| {
		// Karşılığı olmayan alt şekil kendi ortasında yok olur ya da oradan doğar.
		let nokta = |c: &[Nokta]| { let o = c.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1)); vec![(o.0 / c.len() as f64, o.1 / c.len() as f64); N] };
		let (x, y) = match (a.get(i), b.get(i)) {
			(Some(x), Some(y)) => (ornekle(x), { let mut y = y.clone(); if alan(x) * alan(&y) < 0.0 { y.reverse(); } ornekle(&y) }),
			(Some(x), None) => (ornekle(x), nokta(x)),
			(None, Some(y)) => (nokta(y), ornekle(y)),
			_ => return None,
		};
		// En az yol alınan başlangıç noktası seçilir; şekil dönerek geçmez.
		let kayma = (0..N).min_by(|&k, &l| { let u = |k: usize| (0..N).map(|j| (x[j].0 - y[(j + k) % N].0).powi(2) + (x[j].1 - y[(j + k) % N].1).powi(2)).sum::<f64>(); u(k).total_cmp(&u(l)) })?;
		Some((0..N).map(|j| { let q = y[(j + kayma) % N]; (x[j].0 + (q.0 - x[j].0) * t, x[j].1 + (q.1 - x[j].1) * t) }).collect())
	}).collect()
}

#[cfg(test)]
mod testler {
	use super::sinama::*;
	use super::*;

	fn kare(x: f64, y: f64, b: f64) -> Vec<Nokta> { vec![(x, y), (x + b, y), (x + b, y + b), (x, y + b)] }
	fn toplam(s: &Cokgen) -> f64 { s.iter().map(|a| alan(a)).sum() }

	#[test]
	fn bolge_islemleri_alani_dogru_verir() {
		let (a, b) = (vec![kare(0.0, 0.0, 10.0)], vec![kare(5.0, 5.0, 10.0)]);
		for (n, beklenen) in [(0, 175.0), (1, 25.0), (2, 75.0), (3, 150.0)] {
			let s = bolge(&a, &b, islem(n)).unwrap();
			assert!((toplam(&s) - beklenen).abs() < 0.01, "{n}: {} {s:?}", toplam(&s));
		}
		// Ortak kenar, aynı şekil ve ters yön.
		let yan = vec![kare(10.0, 0.0, 10.0)];
		assert_eq!(bolge(&a, &yan, islem(0)).unwrap(), vec![vec![(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)]]);
		assert!(bolge(&a, &a, islem(2)).unwrap().is_empty());
		let ters: Cokgen = a.iter().map(|k| k.iter().rev().copied().collect()).collect();
		assert!((toplam(&bolge(&ters, &b, islem(1)).unwrap()) - 25.0).abs() < 0.01);
		// Delik ters yönde kalır.
		let delikli = bolge(&a, &vec![kare(2.0, 2.0, 4.0)], islem(2)).unwrap();
		assert_eq!((delikli.len(), toplam(&delikli)), (2, 84.0));
	}

	#[test]
	fn genisletme() {
		let a = vec![kare(0.0, 0.0, 10.0)];
		assert!((toplam(&genislet(&a, 2.0, 1).unwrap()) - 196.0).abs() < 0.01);
		assert!((toplam(&genislet(&a, 2.0, 0).unwrap()) - (180.0 + std::f64::consts::PI * 4.0)).abs() < 0.8);
		assert!((toplam(&genislet(&a, -2.0, 0).unwrap()) - 36.0).abs() < 0.01);
		assert!(genislet(&a, -6.0, 0).unwrap().is_empty());
	}

	#[test]
	fn cizim_satirlari() {
		let m = |ad: &str, m: &[&str], d: &[(&'static str, Deger)]| metinler(calistir(ad, m, d));
		let k = r"{\an7\pos(100,100)\p1}m 0 0 l 10 0 10 10 0 10";
		let k2 = r"{\an5\pos(110,105)\p1}m 0 0 l 10 0 10 10 0 10";
		let s = m("Şekilleri işle (Pathfinder)", &[k, k2], &[]);
		assert_eq!(s.len(), 1);
		assert!(s[0].contains(r"\pos(100,100)") && s[0].ends_with("m 0 0 l 15 0 15 10 0 10"), "{}", s[0]);
		let s = m("Konumu ortaya al", &[k], &[]);
		assert!(s[0].contains(r"\pos(105,105)") && s[0].ends_with("m -5 -5 l 5 -5 5 5 -5 5"), "{}", s[0]);
		let s = m("Şekli klibiyle işle", &[r"{\an7\pos(0,0)\clip(0,0,5,5)\p1}m 0 0 l 10 0 10 10 0 10"], &[]);
		assert!(!s[0].contains("clip") && s[0].ends_with("m 0 0 l 5 0 5 5 0 5"), "{}", s[0]);
		assert_eq!(m("Köşeleri yumuşat (Corners)", &[k], &[("tur", Deger::Sayi(2.0)), ("r", Deger::Sayi(2.0))])[0], r"{\an7\pos(100,100)\p1}m 0 2 l 2 0 8 0 10 2 10 8 8 10 2 10 0 8");
		// Hiza 7, dış çizgi 2 ve gölge 1: gölge, çizgi, dolgu.
		assert_eq!(m("Dış çizgi ve gölgeyi ayır (Expand)", &[k], &[]).len(), 3);
		assert_eq!(m("Şekil değiştir (Morph)", &[k, k2], &[]).len(), 10);
		let s = m("Gölge efekti", &[k], &[("x", Deger::Sayi(5.0)), ("y", Deger::Sayi(5.0))]);
		assert!(s[0].contains("m 10 0 l 15 5 15 15 5 15 0 10 10 10") || s[0].matches(' ').count() == 13, "{}", s[0]);
	}
}

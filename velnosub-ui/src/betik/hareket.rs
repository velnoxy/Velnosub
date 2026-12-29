//! Aegisub-Motion (After Effects izi uygulama), karelere bölme ve AutoClip.

use super::*;
use Alan::*;

pub(super) const ARACLAR: &[Arac] = &[
	Arac { kume: "Motion", ad: "İzi uygula", aciklama: "After Effects anahtar kare verisini (Mocha: “After Effects Transform Data”) kare kare satıra uygular. Verinin kare sayısı seçimin uzunluğuyla aynı olmalı.",
		alanlar: &[Uzun("veri", "Veri (yapıştır)"), Sayi("ref", "Başvuru karesi (1: ilk)", 1.0), Acik("x", "X", true), Acik("y", "Y", true), Acik("org", "\\org de kaysın", false), Acik("mutlak", "Konumu izin kendisi yap", false),
			Acik("olcek", "Ölçek", true), Acik("bord", "Kenarlığı ölçekle", true), Acik("shad", "Gölgeyi ölçekle", true), Acik("blur", "Bulanıklığı ölçekle", true), Acik("donus", "Dönüş", false),
			Acik("klip", "Klipleri de taşı", true), Acik("dogrusal", "Tek satır (\\move ve \\t)", false)], calis: iz_uygula },
	Arac { kume: "AutoClip", ad: "Önünden geçeni klip yap", aciklama: "Yazının bulunduğu bölgeyi videodaki şu anki kareyle karşılaştırır; değişen yerleri kare kare \\iclip yapar. Bölge satırın klibidir, yoksa yazının kutusu. Önce, önünden bir şey geçmeyen bir kareye git.",
		alanlar: &[Sayi("esik", "Renk eşiği (1-255)", 30.0), Sayi("alan", "En küçük leke (px²)", 40.0), Sayi("genis", "Lekeyi genişlet (px)", 1.0), Sayi("sade", "Kenar sadeliği (px)", 1.0), Sayi("pay", "Bölge payı (px)", 5.0)], calis: oto_klip },
];

/// Satırı `adet` karelik parçalara böler; ikinci değer parçanın ilk karesidir.
/// Zamana bağlı etiketler parçanın kendi başlangıcına göre yeniden yazılır.
pub(super) fn karelere(b: &Baglam, s: &Satir, adet: usize) -> Result<Vec<(Satir, usize)>, String> {
	let z = b.zaman()?;
	let (bas, son) = ((z.kare)(s.bas), (z.kare)(s.son).max((z.kare)(s.bas) + 1));
	if son - bas > 20_000 { return Err("20.000 kareden uzun satır bölünmez".into()); }
	Ok((bas..son).step_by(adet).map(|k| {
		let sonraki = (k + adet as i64).min(son);
		let (t0, t1) = (if k == bas { s.bas } else { (z.ms)(k) }, if sonraki == son { s.son } else { (z.ms)(sonraki) });
		let orta = ((z.ms)(k) + (z.ms)(k + 1)) / 2 - s.bas;
		(Satir { bas: t0, son: t1, ..metinle(s, kare_metni(&s.metin, t0 - s.bas, orta, s.son - s.bas)) }, (k - bas) as usize)
	}).collect())
}

/// `kayma` satırın başından parçanın başına, `an` gösterilen kareye olan süre.
fn kare_metni(metin: &str, kayma: i64, an: i64, sure: i64) -> String {
	let (kayma, an, sure) = (kayma as f64, an as f64, sure as f64);
	let mut m = Metin::oku(metin);
	for e in m.birimler.iter_mut().flat_map(|b| b.bloklar.iter_mut().flatten()) {
		match e.ad.as_str() {
			"move" => if let Some(n) = sayilar(&e.deger).filter(|n| n.len() >= 4) {
				let (t1, t2) = if n.len() >= 6 && n[5] > 0.0 { (n[4], n[5]) } else { (0.0, sure) };
				let t = if t2 > t1 { ((an - t1) / (t2 - t1)).clamp(0.0, 1.0) } else { 1.0 };
				*e = Etk::yeni("pos", cift((n[0] + (n[2] - n[0]) * t, n[1] + (n[3] - n[1]) * t)));
			},
			"fad" | "fade" => if let Some(n) = sayilar(&e.deger) {
				let n = match n[..] { [g, c] => vec![255.0, 0.0, 255.0, 0.0, g, sure - c, sure], _ if n.len() == 7 => n, _ => continue };
				let n: Vec<String> = n.iter().enumerate().map(|(i, v)| sayi(if i < 3 { *v } else { v - kayma })).collect();
				*e = Etk::yeni("fade", format!("({})", n.join(",")));
			},
			"t" => {
				let Some((on, ic)) = donusum_coz(&e.deger) else { continue };
				let n: Vec<f64> = on.split(',').filter_map(|p| p.trim().parse().ok()).collect();
				let (t1, t2, ivme) = match n[..] { [] => (0.0, sure, None), [a] => (0.0, sure, Some(a)), [x, y] => (x, y, None), [x, y, a, ..] => (x, y, Some(a)) };
				// Sıfır bitiş "satır sonu" demektir; parça için açıkça yazılır.
				let t2 = if t2 == 0.0 { sure } else { t2 };
				let ivme = ivme.map_or(String::new(), |a| format!("{},", sayi(a)));
				e.deger = format!("({},{},{ivme}{})", sayi(t1 - kayma), sayi(t2 - kayma), blok_yaz(&ic));
			}
			_ => {}
		}
	}
	m.yaz()
}

/// Bir karedeki iz: konum (betik birimi), ölçek (%), ASS yönünde açı.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Iz { x: f64, y: f64, olcek: f64, aci: f64 }

fn iz_coz(veri: &str, boyut: Nokta) -> Result<Vec<Iz>, String> {
	if !veri.contains("Adobe After Effects") { return Err("Veri “Adobe After Effects … Keyframe Data” diye başlamalı".into()); }
	let boy = |ad: &str| veri.lines().find_map(|s| s.trim().strip_prefix(ad)?.trim().parse::<f64>().ok()).filter(|v| *v > 0.0).ok_or_else(|| format!("Veride {ad} yok"));
	let (gen, yuk) = (boy("Source Width")?, boy("Source Height")?);
	let (mut konum, mut olcek, mut aci, mut bolum) = (Vec::new(), Vec::new(), Vec::new(), 0);
	for satir in veri.lines().filter(|s| !s.trim().is_empty()) {
		if !satir.starts_with([' ', '\t']) {
			bolum = match satir.trim().rsplit('\t').next().unwrap_or("").trim() { "Position" => 1, "Scale" => 2, "Rotation" => 3, _ => 0 };
			continue;
		}
		let Some(n) = satir.split_whitespace().map(|p| p.parse::<f64>().ok()).collect::<Option<Vec<_>>>() else { continue };
		match (bolum, &n[..]) {
			(1, [_, x, y, ..]) => konum.push((x * boyut.0 / gen, y * boyut.1 / yuk)),
			(2, [_, o, ..]) => olcek.push(*o),
			(3, [_, a, ..]) => aci.push(-a),
			_ => {}
		}
	}
	if konum.is_empty() { return Err("Veride konum (Position) yok".into()); }
	if olcek.is_empty() { olcek = vec![100.0; konum.len()]; }
	if aci.is_empty() { aci = vec![0.0; konum.len()]; }
	if olcek.len() != konum.len() || aci.len() != konum.len() { return Err("Verideki konum, ölçek ve dönüş kare sayıları farklı".into()); }
	Ok(konum.into_iter().zip(olcek).zip(aci).map(|(((x, y), olcek), aci)| Iz { x, y, olcek, aci }).collect())
}

fn iz_uygula(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let z = b.zaman()?;
	let mut iz = iz_coz(d.y("veri"), b.boyut)?;
	let bas = satirlar.iter().map(|s| (z.kare)(s.bas)).min().ok_or("Satır seçilmedi")?;
	let son = satirlar.iter().map(|s| (z.kare)(s.son)).max().unwrap_or(bas);
	if (son - bas) as usize != iz.len() { return Err(format!("Veride {} kare var, seçim {} kare sürüyor", iz.len(), son - bas)); }
	let r = *iz.get(d.n("ref").max(1) - 1).ok_or("Başvuru karesi verinin dışında")?;
	if r.olcek == 0.0 { return Err("Başvuru karesinin ölçeği sıfır".into()); }
	for k in &mut iz {
		if !d.a("x") { k.x = r.x; }
		if !d.a("y") { k.y = r.y; }
		if !d.a("olcek") { k.olcek = r.olcek; }
		if !d.a("donus") { k.aci = r.aci; }
	}
	let uygula = |metin: &str, k: Iz| {
		let (oran, fark) = (k.olcek / r.olcek, k.aci - r.aci);
		let tasi = |p: Nokta| satir::dondur((k.x + (p.0 - r.x) * oran, k.y + (p.1 - r.y) * oran), (k.x, k.y), fark);
		let mut adlar = Vec::new();
		if !d.a("mutlak") { adlar.push("pos"); }
		if d.a("org") { adlar.push("org"); }
		if d.a("klip") {
			adlar.push("clip");
		}
		// Dikdörtgen klip dönemez; dönüş varsa noktalı klibe çevrilir.
		let metin = if fark == 0.0 || !d.a("klip") { metin.to_string() } else { her_etiket(metin, |e| if matches!(e.ad.as_str(), "clip" | "iclip") {
			if let Some(n) = sayilar(&e.deger).filter(|n| n.len() == 4) { let [a, b, c, d] = [n[0], n[1], n[2], n[3]].map(sayi); e.deger = format!("(m {a} {b} l {c} {b} {c} {d} {a} {d})"); }
		}) };
		let mut metin = nokta_cevir(&metin, &adlar, tasi);
		if d.a("mutlak") { metin = koy(&metin, "pos", cift((k.x, k.y))); }
		her_etiket(&metin, |e| {
			let Ok(v) = e.deger.trim().parse::<f64>() else { return };
			e.deger = match kok(&e.ad) {
				"fscx" | "fscy" => sayi(v * oran),
				"bord" | "xbord" | "ybord" if d.a("bord") => sayi(v * oran),
				"shad" | "xshad" | "yshad" if d.a("shad") => sayi(v * oran),
				"blur" if d.a("blur") => sayi(v * oran),
				"frz" => sayi(v + fark),
				_ => return,
			};
		})
	};
	satirlar.iter().map(|s| {
		// Stilden gelen değerler de ölçeklenebilsin diye satıra yazılır.
		let mut metin = b.konumlu(s);
		let mut ekle: Vec<&str> = Vec::new();
		if d.a("olcek") { ekle.extend(["fscx", "fscy"]); if d.a("bord") { ekle.push("bord"); } if d.a("shad") { ekle.push("shad"); } }
		if d.a("donus") { ekle.push("frz"); }
		for ad in ekle { if al(&metin, ad).is_none() && !(ad.ends_with("d") && b.sayi(s, ad) == 0.0) { metin = koy(&metin, ad, sayi(b.sayi(s, ad))); } }
		let s = metinle(s, metin);
		let ilk = ((z.kare)(s.bas) - bas) as usize;
		if d.a("dogrusal") {
			let uc = ((z.kare)(s.son) - bas) as usize - 1;
			let (a, c) = (Metin::oku(&uygula(&s.metin, iz[ilk])), Metin::oku(&uygula(&s.metin, iz[uc.max(ilk)])));
			let mut m = a.clone();
			let ic: String = c.birimler[0].etiketler().filter(|e| !matches!(e.ad.as_str(), "pos" | "move" | "org" | "t") && a.al(&e.ad) != Some(e.deger.trim())).map(|e| format!("\\{}{}", e.ad, e.deger)).collect();
			if let (Some(p), Some(q)) = (a.al("pos").and_then(sayilar), c.al("pos").and_then(sayilar)) { if p != q { m.bas_sil(&["pos"]); m.koy("move", format!("({})", p.iter().chain(&q).map(|v| sayi(*v)).collect::<Vec<_>>().join(","))); } }
			if !ic.is_empty() { m.birimler[0].koy(Etk::yeni("t", format!("({ic})"))); }
			return Ok(vec![metinle(&s, m.yaz())]);
		}
		let mut cikti: Vec<Satir> = Vec::new();
		for (k, i) in karelere(b, &s, 1)? {
			let metin = uygula(&k.metin, iz[(ilk + i).min(iz.len() - 1)]);
			// Değişmeyen kareler tek satırda kalır.
			match cikti.last_mut() { Some(o) if o.metin == metin => o.son = k.son, _ => cikti.push(metinle(&k, metin)) }
		}
		Ok(cikti)
	}).collect()
}

/// Bölgedeki farkları lekelere ayırıp dış hatlarını (video pikselinde) verir.
fn lekeler(basvuru: &Resim, kare: &Resim, [x0, y0, x1, y1]: [usize; 4], esik: f64, en_az: usize, genis: usize) -> sekil::Cokgen {
	let (gen, yuk) = (x1 - x0, y1 - y0);
	let fark = |x: usize, y: usize| {
		let (a, b) = (basvuru.rgb[y * basvuru.gen + x], kare.rgb[y * kare.gen + x]);
		(0..3).map(|i| f64::from(a[i].abs_diff(b[i]))).fold(0.0, f64::max)
	};
	// Gürültüye karşı 3×3 ortalama.
	let mut maske: Vec<bool> = (0..gen * yuk).map(|i| {
		let (x, y) = (x0 + i % gen, y0 + i / gen);
		let (mut t, mut n) = (0.0, 0.0);
		for yy in y.saturating_sub(1).max(y0)..(y + 2).min(y1) { for xx in x.saturating_sub(1).max(x0)..(x + 2).min(x1) { t += fark(xx, yy); n += 1.0; } }
		t / n > esik
	}).collect();
	let mut gorulen = vec![false; maske.len()];
	for i in 0..maske.len() {
		if !maske[i] || gorulen[i] { continue; }
		let (mut leke, mut yigin) = (Vec::new(), vec![i]);
		gorulen[i] = true;
		while let Some(j) = yigin.pop() {
			leke.push(j);
			let (x, y) = (j % gen, j / gen);
			for (var, k) in [(x > 0, j.wrapping_sub(1)), (x + 1 < gen, j + 1), (y > 0, j.wrapping_sub(gen)), (y + 1 < yuk, j + gen)] {
				if var && maske[k] && !gorulen[k] { gorulen[k] = true; yigin.push(k); }
			}
		}
		if leke.len() < en_az { for j in leke { maske[j] = false; } }
	}
	for _ in 0..genis {
		let eski = maske.clone();
		for i in 0..maske.len() {
			let (x, y) = (i % gen, i / gen);
			maske[i] = eski[i] || (x > 0 && eski[i - 1]) || (x + 1 < gen && eski[i + 1]) || (y > 0 && eski[i - gen]) || (y + 1 < yuk && eski[i + gen]);
		}
	}
	let dolu = |x: i64, y: i64| x >= 0 && y >= 0 && x < gen as i64 && y < yuk as i64 && maske[y as usize * gen + x as usize];
	let mut kenarlar = Vec::new();
	for y in 0..yuk as i64 { for x in 0..gen as i64 {
		if !dolu(x, y) { continue; }
		if !dolu(x, y - 1) { kenarlar.push(((x, y), (x + 1, y))); }
		if !dolu(x + 1, y) { kenarlar.push(((x + 1, y), (x + 1, y + 1))); }
		if !dolu(x, y + 1) { kenarlar.push(((x + 1, y + 1), (x, y + 1))); }
		if !dolu(x - 1, y) { kenarlar.push(((x, y + 1), (x, y))); }
	} }
	sekil::zincirle(&kenarlar).into_iter().map(|h| h.into_iter().map(|p| (p.0 as f64 + x0 as f64, p.1 as f64 + y0 as f64)).collect()).collect()
}

fn oto_klip(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let z = b.zaman()?;
	let resim = b.resim.ok_or("Bu araç için video açık olmalı")?;
	let toplam: i64 = satirlar.iter().map(|s| (z.kare)(s.son) - (z.kare)(s.bas)).sum();
	if toplam > 1500 { return Err(format!("Seçim {toplam} kare; en çok 1500 kare işlenir")); }
	let basvuru = resim((z.kare)(z.simdi).clamp(0, z.adet - 1))?;
	satirlar.iter().enumerate().map(|(i, s)| {
		let k = klip_kutusu(&s.metin).or_else(|| (b.ciz)(i, &s.metin)).ok_or("Yazının kutusu ölçülemedi; bölgeyi \\clip ile çiz")?;
		let (ox, oy, pay) = (basvuru.gen as f64 / b.boyut.0, basvuru.yuk as f64 / b.boyut.1, d.s("pay").max(0.0));
		let sinir = |v: f64, ust: usize| v.clamp(0.0, ust as f64) as usize;
		let alan = [sinir((k[0] - pay) * ox, basvuru.gen), sinir((k[1] - pay) * oy, basvuru.yuk), sinir(((k[2] + pay) * ox).ceil(), basvuru.gen), sinir(((k[3] + pay) * oy).ceil(), basvuru.yuk)];
		if alan[0] >= alan[2] || alan[1] >= alan[3] { return Err("Bölge videonun dışında".into()); }
		let temel = metinle(s, sil(&s.metin, &["clip", "iclip"]));
		let ilk = (z.kare)(s.bas);
		let mut cikti: Vec<(Satir, String)> = Vec::new();
		for (parca, n) in karelere(b, &temel, 1)? {
			let kare = resim((ilk + n as i64).clamp(0, z.adet - 1))?;
			let mut sekil = sekil::sadelestir(&lekeler(&basvuru, &kare, alan, d.s("esik"), d.n("alan"), d.n("genis")), d.s("sade").max(0.0));
			for p in sekil.iter_mut().flatten() { *p = (p.0 / ox, p.1 / oy); }
			let klip = sekil::yaz(&sekil);
			// Klibi aynı kalan kareler, satırda zamana bağlı etiket yoksa birleşir.
			match cikti.last_mut() {
				Some((o, eski)) if *eski == klip && o.metin == if klip.is_empty() { parca.metin.clone() } else { koy(&parca.metin, "iclip", format!("({klip})")) } => o.son = parca.son,
				_ => { let metin = if klip.is_empty() { parca.metin.clone() } else { koy(&parca.metin, "iclip", format!("({klip})")) }; cikti.push((metinle(&parca, metin), klip)); }
			}
		}
		Ok(cikti.into_iter().map(|c| c.0).collect())
	}).collect()
}

#[cfg(test)]
mod testler {
	use super::sinama::*;
	use super::*;

	const VERI: &str = "Adobe After Effects 6.0 Keyframe Data\r\n\r\n\tUnits Per Second\t10\r\n\tSource Width\t640\r\n\tSource Height\t360\r\n\r\nPosition\r\n\tFrame\tX pixels\tY pixels\tZ pixels\r\n\t0\t50\t50\t0\r\n\t1\t60\t50\t0\r\n\t2\t60\t50\t0\r\n\r\nScale\r\n\tFrame\tX percent\tY percent\tZ percent\r\n\t0\t100\t100\t100\r\n\t1\t200\t200\t100\r\n\t2\t200\t200\t100\r\n\r\nRotation\r\n\tFrame Degrees\r\n\t0\t0\r\n\t1\t-90\r\n\t2\t-90\r\n\r\nEnd of Keyframe Data";

	fn uygula(metin: &str, ek: &[(&'static str, Deger)]) -> Vec<Satir> {
		let arac = araclar().find(|a| a.ad == "İzi uygula").unwrap();
		let mut d = Degerler::varsayilan(arac.alanlar);
		d.0.insert("veri", Deger::Yazi(VERI.into()));
		for (k, v) in ek { d.0.insert(k, v.clone()); }
		baglam(|b| (arac.calis)(b, &[Satir { son: 300, ..satir(metin) }], &d)).unwrap().remove(0)
	}

	#[test]
	fn iz_konum_ve_olcegi_tasir() {
		assert_eq!(iz_coz(VERI, (1280.0, 720.0)).unwrap()[1], Iz { x: 120.0, y: 100.0, olcek: 200.0, aci: 90.0 });
		let s = uygula(r"{\pos(110,100)\shad0\bord1}a", &[]);
		assert_eq!(s.iter().map(|s| (s.bas, s.son, s.metin.as_str())).collect::<Vec<_>>(), [
			(0, 100, r"{\pos(110,100)\shad0\bord1\fscx100\fscy100}a"),
			(100, 300, r"{\pos(140,100)\shad0\bord2\fscx200\fscy200}a"),
		]);
		// 90° dönüşte izin sağındaki yazı üstüne geçer.
		let s = uygula(r"{\pos(110,100)}a", &[("donus", Deger::Acik(true)), ("olcek", Deger::Acik(false))]);
		assert_eq!(s[1].metin, r"{\pos(120,90)\frz90}a");
		let s = uygula(r"{\pos(110,100)}a", &[("olcek", Deger::Acik(false)), ("dogrusal", Deger::Acik(true))]);
		assert_eq!(s.iter().map(|s| s.metin.as_str()).collect::<Vec<_>>(), [r"{\move(110,100,130,100)}a"]);
		assert!(calistir("İzi uygula", &["a"], &[("veri", Deger::Yazi(VERI.into()))]).unwrap_err().contains("3 kare"));
	}

	#[test]
	fn karelere_bolunce_zaman_etiketleri_kayar() {
		let m = metinler(calistir("Karelere böl", &[r"{\move(0,0,100,0)\fad(100,200)\t(\frz10)}a"], &[("kare", Deger::Sayi(5.0))]));
		assert_eq!(m, [r"{\pos(5,0)\fade(255,0,255,0,100,800,1000)\t(0,1000,\frz10)}a", r"{\pos(55,0)\fade(255,0,255,-500,-400,300,500)\t(-500,500,\frz10)}a"]);
	}

	#[test]
	fn leke_disi_hatti_bulunur() {
		let resim = |dolu: bool| Resim { gen: 20, yuk: 20, rgb: (0..400).map(|i| if dolu && (5..12).contains(&(i % 20)) && (5..12).contains(&(i / 20)) { [255; 3] } else { [0; 3] }).collect() };
		let s = lekeler(&resim(false), &resim(true), [0, 0, 20, 20], 100.0, 10, 0);
		assert_eq!(s.len(), 1);
		let k = s[0].iter().fold([99.0f64, 99.0, 0.0, 0.0], |k, p| [k[0].min(p.0), k[1].min(p.1), k[2].max(p.0), k[3].max(p.1)]);
		assert_eq!(k, [5.0, 5.0, 12.0, 12.0]);
		assert!(lekeler(&resim(true), &resim(true), [0, 0, 20, 20], 10.0, 1, 1).is_empty());
		assert!(lekeler(&resim(false), &resim(true), [0, 0, 20, 20], 100.0, 100, 0).is_empty());
	}
}

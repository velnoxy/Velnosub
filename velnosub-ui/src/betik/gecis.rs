//! HYDRA, GradientByChar/GradientEverything ve FadeWorks.

use super::*;
use Alan::*;

const GECIS_ETIKETLERI: &[&str] = &["c", "2c", "3c", "4c", "alpha", "1a", "2a", "3a", "4a", "fs", "fsp", "fscx", "fscy", "fax", "fay",
	"frx", "fry", "frz", "bord", "shad", "xbord", "ybord", "xshad", "yshad", "blur", "be"];

const YERLER: &[&str] = &["Satır başı", "Her harf", "Her kelime", "Son harften önce", "Metnin ortası", "* işaretli yer (metin alanı)", "Metindeki bölüm (metin alanı)", "Her etiket bloğu"];

pub(super) const ARACLAR: &[Arac] = &[
	Arac { kume: "HYDRA", ad: "Etiket uygula", aciklama: "Seçilen etiketleri satır başına ya da metnin içindeki yerlere koyar. Biçim etiketleri (b, i, u, s) tersine çevrilir.",
		alanlar: &[Etiketler("etiketler"), Acik("i", "İtalik", false), Acik("b", "Kalın", false), Acik("u", "Altı çizili", false), Acik("s", "Üstü çizili", false),
			Sec("yer", "Nereye", YERLER), Yazi("metin", "Metin (örn. bir*iki)", ""), Sayi("artis", "Her satırda artır", 0.0)], calis: uygula },
	Arac { kume: "HYDRA", ad: "Dönüşüm (\\t) ekle", aciklama: "Seçilen etiketleri \\t dönüşümü olarak ekler. Bitiş 0 ise satır sonuna kadar sürer.",
		alanlar: &[Etiketler("etiketler"), Sayi("t1", "Başlangıç (ms)", 0.0), Sayi("t2", "Bitiş (ms)", 0.0), Sayi("ivme", "İvme", 1.0),
			Acik("sondan", "Zamanları satır sonundan say", false), Sec("kip", "Ekleme", &["Yeni \\t", "İlk \\t içine", "Her \\t içine", "Her etiket bloğuna"]),
			Acik("goreli", "Göreli (var olan değere ekle)", false), Sayi("kayma", "Satır/blok başına kaydır (ms)", 0.0), Sayi("artis", "Her satırda artır", 0.0)], calis: donusum },
	Arac { kume: "HYDRA", ad: "Harf harf geçiş", aciklama: "Satır başındaki değerden seçilen değerlere harf harf geçer.",
		alanlar: &[Etiketler("etiketler"), Sayi("ivme", "İvme", 1.0), Sayi("adim", "Kaç harfte bir", 1.0), Acik("orta", "Ortada doruk (başa döner)", false),
			Acik("kisa", "Açı/renk kısa yönden", true), Acik("hsl", "Renkleri HSL ile", false)], calis: harfe_gecis },
	Arac { kume: "HYDRA", ad: "Satır satır geçiş", aciklama: "İlk satırın değerlerinden son satırdaki hedefe satır satır geçer.",
		alanlar: &[Etiketler("etiketler"), Acik("son", "Hedefi son satırdan al", false), Sayi("ivme", "İvme", 1.0), Acik("orta", "Ortada doruk (başa döner)", false),
			Acik("kisa", "Açı/renk kısa yönden", true), Acik("hsl", "Renkleri HSL ile", false)], calis: satira_gecis },
	Arac { kume: "HYDRA", ad: "Şeritli geçiş", aciklama: "Satırı dikdörtgen klibin (yoksa yazının) içinde şeritlere böler; değerler şerit şerit hedefe gider.",
		alanlar: &[Etiketler("etiketler"), Sec("yon", "Yön", &["Yukarıdan aşağı", "Soldan sağa"]), Sayi("serit", "Şerit (px)", 2.0), Sayi("ivme", "İvme", 1.0),
			Acik("orta", "Ortada doruk (başa döner)", false), Acik("kisa", "Açı/renk kısa yönden", true), Acik("hsl", "Renkleri HSL ile", false)], calis: seride_gecis },
	Arac { kume: "HYDRA", ad: "Etiketleri sırala", aciklama: "Satır başındaki etiketleri alışılmış sıraya dizer, yinelenenleri atar.", alanlar: &[], calis: sirala },
	Arac { kume: "HYDRA", ad: "\\clip ↔ \\iclip", aciklama: "Klibi tersine çevirir.", alanlar: &[],
		calis: |_, s, _| her_biri(s, |_, s| Ok(metinle(s, her_etiket(&s.metin, |e| match e.ad.as_str() { "clip" => e.ad = "iclip".into(), "iclip" => e.ad = "clip".into(), _ => {} })))) },
	Arac { kume: "HYDRA", ad: "\\shad → \\xshad\\yshad", aciklama: "Gölgeyi eksenlerine ayırır.", alanlar: &[],
		calis: |_, s, _| her_biri(s, |_, s| Ok(metinle(s, golge_ayir(&s.metin)))) },

	Arac { kume: "Geçişler", ad: "Bloklar arası harf geçişi", aciklama: "GradientByChar: satırdaki etiket blokları arasında kalan harflere ara değerleri yazar. En az iki blok gerekir.",
		alanlar: &[Sayi("ivme", "İvme", 1.0), Acik("hsl", "Renkleri HSL ile", false)],
		calis: |b, s, d| her_biri(s, |_, s| Ok(metinle(s, blok_gecisi(&s.metin, &b.stil(s), d.s("ivme"), d.a("hsl"))?))) },
	Arac { kume: "Geçişler", ad: "Harf geçişini sil", aciklama: "Geçişin eklediği {*…} bloklarını kaldırır.", alanlar: &[],
		calis: |_, s, _| her_biri(s, |_, s| Ok(metinle(s, gecisi_sil(&s.metin)))) },
	Arac { kume: "Geçişler", ad: "Her şeyde geçiş", aciklama: "GradientEverything: aynı metinli satırlar arasında klip şeritleriyle geçiş yapar. Özgün satırlar yoruma alınır.",
		alanlar: &[EtiketSec("adlar", "Geçecek etiketler", "c 3c 4c alpha 1a 3a 4a fscx fscy fax fay frx fry frz bord shad fs fsp xbord ybord xshad yshad blur be pos org"),
			Sec("yon", "Yön", &["Soldan sağa", "Yukarıdan aşağı"]), Sayi("serit", "Şerit (px)", 5.0), Sayi("ivme", "İvme", 1.0),
			Acik("kisa", "Açılar kısa yönden", true), Acik("hsl", "Renkleri HSL ile", false)], calis: hepsine_gecis },

	Arac { kume: "FadeWorks", ad: "Belirme/kaybolma (\\fad)", aciklama: "Var olan \\fad yerine yenisini yazar.",
		alanlar: &[Sayi("gir", "Giriş (ms)", 200.0), Sayi("cik", "Çıkış (ms)", 200.0), Acik("gkare", "Giriş videodaki kareye kadar", false), Acik("ckare", "Çıkış videodaki kareden", false)], calis: fad },
	Arac { kume: "FadeWorks", ad: "Saydamlık/renkle belirme", aciklama: "\\fad yerine \\t kullanır; renkten belirme, renge kaybolma ve ivme verir.",
		alanlar: &[Sayi("gir", "Giriş (ms)", 200.0), Sayi("cik", "Çıkış (ms)", 200.0), Acik("gkare", "Giriş videodaki kareye kadar", false), Acik("ckare", "Çıkış videodaki kareden", false),
			Acik("grenk", "Renkten belir", false), Renk("r1", "Giriş rengi", "&H000000&"), Acik("crenk", "Renge kaybol", false), Renk("r2", "Çıkış rengi", "&H000000&"),
			Sayi("givme", "Giriş ivmesi", 1.0), Sayi("civme", "Çıkış ivmesi", 1.0), Acik("fad", "Renkle birlikte \\fad de koy", false)], calis: alfayla },
	Arac { kume: "FadeWorks", ad: "Etiketle belirme", aciklama: "Satır verilen değerlerden kendi değerlerine gelir, sonunda yine onlara gider.",
		alanlar: &[Etiketler("etiketler"), Sayi("gir", "Giriş (ms)", 200.0), Sayi("cik", "Çıkış (ms)", 200.0), Sayi("givme", "Giriş ivmesi", 1.0), Sayi("civme", "Çıkış ivmesi", 1.0),
			Acik("ayna", "Çıkışta açı ve kaymaları ters çevir", false)], calis: etiketle_belir },
	Arac { kume: "FadeWorks", ad: "Harf harf belirme", aciklama: "Harfler sırayla belirir ve kaybolur.",
		alanlar: &[Sayi("gir", "Giriş (ms)", 600.0), Sayi("cik", "Çıkış (ms)", 0.0), Sayi("harf", "Bir harfin süresi (ms)", 120.0), Acik("sag", "Sağdan sola", false)], calis: harfle_belir },
	Arac { kume: "FadeWorks", ad: "Harf belirmesini sil", aciklama: "Harf harf belirmenin eklediği saydamlık dönüşümlerini kaldırır.", alanlar: &[], calis: |_, s, _| her_biri(s, |_, s| {
		let mut m = Metin::oku(&s.metin);
		for blok in m.birimler.iter_mut().flat_map(|b| &mut b.bloklar) {
			blok.retain(|e| e.ad != "alpha" && !(e.ad == "t" && donusum_coz(&e.deger).is_some_and(|(_, ic)| ic.iter().all(|e| e.ad == "alpha"))));
		}
		Ok(metinle(s, m.yaz()))
	}) },
	Arac { kume: "FadeWorks", ad: "Satırlar boyunca belirme", aciklama: "Seçimi tek satır sayar: ilk satırlar belirir, son satırlar kaybolur. Kare kare bölünmüş yazılar için.",
		alanlar: &[Sayi("gir", "Giriş (ms)", 300.0), Sayi("cik", "Çıkış (ms)", 300.0), Acik("saat", "Süre yerine gerçek zamanı kullan", true)], calis: boyunca },
	Arac { kume: "FadeWorks", ad: "Klip ile belirme", aciklama: "Yazı soldan sağa açılır, sağa doğru kapanır.",
		alanlar: &[Sayi("gir", "Giriş (ms)", 300.0), Sayi("cik", "Çıkış (ms)", 0.0), Sayi("pay", "Kenar payı (px)", 3.0), Sayi("givme", "Giriş ivmesi", 1.0), Sayi("civme", "Çıkış ivmesi", 1.0)], calis: kliple },
	Arac { kume: "FadeWorks", ad: "\\ko ile belirme", aciklama: "Harfleri ya da kelimeleri karaoke süresiyle açar.",
		alanlar: &[Sayi("sure", "Toplam süre (ms)", 600.0), Acik("kelime", "Kelime kelime", false)], calis: ko_ile },
];

fn uygula(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let etiketler = d.etiketler("etiketler");
	let cevrilen: Vec<&str> = ["i", "b", "u", "s"].into_iter().filter(|ad| d.a(ad)).collect();
	if etiketler.is_empty() && cevrilen.is_empty() { return Err("Önce bir etiket seç".into()); }
	her_biri(satirlar, |i, s| {
		let stil = b.stil(s);
		let mut m = Metin::oku(&s.metin);
		let gorunen: Vec<usize> = (0..m.birimler.len()).filter(|&j| !m.birimler[j].bosluk()).collect();
		let yok = || "Görünen metin yok".to_string();
		let ara = |metin: &str| -> Result<(usize, usize), String> {
			let harfler: Vec<&str> = m.birimler.iter().map(|b| b.yazi.as_str()).filter(|y| !y.is_empty()).collect();
			let aranan: Vec<&str> = metin.graphemes(true).collect();
			if aranan.is_empty() { return Err("Metin alanı boş".into()); }
			harfler.windows(aranan.len()).position(|p| p == aranan).map(|y| (y, y + aranan.len())).ok_or_else(|| format!("“{metin}” satırda yok"))
		};
		let mut geri = None;
		let yerler: Vec<usize> = match d.n("yer") {
			1 => gorunen.clone(),
			2 => gorunen.iter().copied().filter(|&j| j == 0 || m.birimler[j - 1].bosluk()).collect(),
			3 => vec![*gorunen.last().ok_or_else(yok)?],
			4 => vec![*gorunen.get(gorunen.len() / 2).ok_or_else(yok)?],
			5 => {
				let (once, sonra) = d.y("metin").split_once('*').ok_or("Metin alanında * yok")?;
				vec![ara(&format!("{once}{sonra}"))?.0 + once.graphemes(true).count()]
			}
			6 => { let (bas, son) = ara(d.y("metin"))?; geri = Some(son); vec![bas] }
			7 => (0..m.birimler.len()).filter(|&j| j == 0 || m.birimler[j].etiketler().next().is_some()).collect(),
			_ => vec![0],
		};
		if yerler.is_empty() { return Err(yok()); }
		let etiketler: Vec<Etk> = etiketler.iter().map(|e| artir(e, d.s("artis") * i as f64)).collect();
		let hepsi: Vec<Etk> = etiketler.into_iter().chain(cevrilen.iter().map(|ad| {
			let acik = m.durum(yerler[0], ad, &stil) != "0";
			Etk::yeni(ad, if acik { "0" } else { "1" })
		})).collect();
		// Bölümün sonunda her etiket bölümden önceki değerine döner.
		if let Some(son) = geri {
			let eskiler: Vec<Etk> = hepsi.iter().map(|e| Etk::yeni(&e.ad, m.durum(son.min(m.birimler.len()) - 1, &e.ad, &stil))).collect();
			if son == m.birimler.len() { m.birimler.push(Birim::default()); }
			for e in eskiler { if !m.birimler[son].etiketler().any(|x| x.mi(&e.ad)) { m.birimler[son].koy(e); } }
		}
		for yer in yerler {
			if yer >= m.birimler.len() { m.birimler.push(Birim::default()); }
			for e in &hepsi { m.birimler[yer].koy(e.clone()); }
		}
		Ok(metinle(s, m.yaz()))
	})
}

fn artir(e: &Etk, fark: f64) -> Etk {
	match e.deger.trim().parse::<f64>() { Ok(v) if fark != 0.0 => Etk::yeni(&e.ad, sayi(v + fark)), _ => e.clone() }
}

fn donusum(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let etiketler = d.etiketler("etiketler");
	if etiketler.is_empty() { return Err("Önce bir etiket seç".into()); }
	her_biri(satirlar, |i, s| {
		let stil = b.stil(s);
		let sure = (s.son - s.bas) as f64;
		let etiketler: Vec<Etk> = etiketler.iter().map(|e| artir(e, d.s("artis") * i as f64)).collect();
		let mut m = Metin::oku(&s.metin);
		let kaynak = m.clone();
		let govde = |yer: usize| -> Vec<Etk> {
			etiketler.iter().map(|e| if d.a("goreli") { artir(e, kaynak.durum(yer, &e.ad, &stil).parse().unwrap_or(0.0)) } else { e.clone() }).collect()
		};
		let kur = |yer: usize, kayma: f64| {
			let (mut t1, mut t2) = (d.s("t1"), if d.s("t2") == 0.0 && !d.a("sondan") { sure } else { d.s("t2") });
			if d.a("sondan") { (t1, t2) = (sure - t1, sure - t2); }
			let ivme = if d.s("ivme") == 1.0 { String::new() } else { format!("{},", sayi(d.s("ivme"))) };
			let zaman = if t1 == 0.0 && t2 == sure && kayma == 0.0 { String::new() } else { format!("{},{},", sayi(t1 + kayma), sayi(t2 + kayma)) };
			Etk::yeni("t", format!("({zaman}{ivme}{})", blok_yaz(&govde(yer))))
		};
		match d.n("kip") {
			0 => m.birimler[0].koy(kur(0, d.s("kayma") * i as f64)),
			3 => for (sira, yer) in (0..m.birimler.len()).filter(|&j| j == 0 || kaynak.birimler[j].etiketler().next().is_some()).enumerate() {
				m.birimler[yer].koy(kur(yer, d.s("kayma") * sira as f64));
			},
			kip => {
				let mut bulundu = false;
				for (yer, birim) in m.birimler.iter_mut().enumerate() {
					for e in birim.bloklar.iter_mut().flatten().filter(|e| e.ad == "t") {
						if bulundu && kip == 1 { break; }
						let Some((on, mut ic)) = donusum_coz(&e.deger) else { continue };
						ic.extend(govde(yer));
						tekillestir(&mut ic);
						e.deger = format!("({on}{})", blok_yaz(&ic));
						bulundu = true;
					}
				}
				if !bulundu { return Err("Satırda \\t yok".into()); }
			}
		}
		Ok(metinle(s, m.yaz()))
	})
}

/// `sira`/`adet` konumunun 0..1 ilerlemesi; `orta` ise ortada doruğa çıkıp döner.
fn ilerleme(sira: usize, adet: usize, ivme: f64, orta: bool) -> f64 {
	let (sira, adet) = if orta { let yari = adet.div_ceil(2); (sira.min(adet - 1 - sira), yari) } else { (sira, adet) };
	if adet < 2 { return if orta { 1.0 } else { 0.0 }; }
	(sira as f64 / (adet - 1) as f64).powf(ivme.max(0.01))
}

fn kip(d: &Degerler) -> AraKip { AraKip { kisa: d.a("kisa"), hsl: d.a("hsl") } }

fn hedefler(d: &Degerler) -> Result<Vec<Etk>, String> {
	let e = d.etiketler("etiketler");
	if e.is_empty() { Err("Önce hedef etiketleri seç".into()) } else { Ok(e) }
}

fn harfe_gecis(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let hedef = hedefler(d)?;
	her_biri(satirlar, |_, s| {
		let mut m = Metin::oku(&s.metin);
		if m.cizim_mi() { return Err("Çizim satırında harf geçişi olmaz".into()); }
		let stil = b.stil(s);
		let harfler: Vec<usize> = (0..m.birimler.len()).filter(|&j| !m.birimler[j].yazi.is_empty() && !m.birimler[j].yazi.starts_with('\\')).collect();
		let obekler: Vec<&[usize]> = harfler.chunks(d.n("adim").max(1)).collect();
		if obekler.len() < 2 { return Err("En az iki harf gerekir".into()); }
		let ilk: Vec<String> = hedef.iter().map(|e| m.durum(0, &e.ad, &stil)).collect();
		for (sira, obek) in obekler.iter().enumerate() {
			// Boşluk çizilmez; etiket öbeğin ilk görünen harfine gider.
			let Some(&yer) = obek.iter().find(|&&j| !m.birimler[j].bosluk()) else { continue };
			let t = ilerleme(sira, obekler.len(), d.s("ivme"), d.a("orta"));
			for (e, ilk) in hedef.iter().zip(&ilk) {
				let deger = ara(&e.ad, ilk, &e.deger, t, kip(d)).ok_or_else(|| format!("\\{} değeri okunamadı", e.ad))?;
				m.birimler[if sira == 0 { 0 } else { yer }].koy(Etk::yeni(&e.ad, deger));
			}
		}
		Ok(metinle(s, m.yaz()))
	})
}

fn satira_gecis(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let mut hedef = hedefler(d)?;
	let (Some(ilk), Some(son)) = (satirlar.first(), satirlar.last()) else { return Err("Satır seçilmedi".into()) };
	if d.a("son") { for e in &mut hedef { if let Some(deger) = al(&son.metin, &e.ad) { e.deger = deger; } } }
	let (stil, m0) = (b.stil(ilk), Metin::oku(&ilk.metin));
	her_biri(satirlar, |i, s| {
		let mut metin = s.metin.clone();
		let t = ilerleme(i, satirlar.len(), d.s("ivme"), d.a("orta"));
		for e in &hedef {
			let deger = ara(&e.ad, &m0.durum(0, &e.ad, &stil), &e.deger, t, kip(d)).ok_or_else(|| format!("\\{} değeri okunamadı", e.ad))?;
			metin = koy(&metin, &e.ad, deger);
		}
		Ok(metinle(s, metin))
	})
}

fn kutu(b: &Baglam, i: usize, s: &Satir) -> Result<[f64; 4], String> {
	klip_kutusu(&s.metin).or_else(|| (b.ciz)(i, &s.metin)).ok_or_else(|| "Yazının kutusu ölçülemedi; dikdörtgen \\clip ekle".into())
}

fn seride_gecis(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let hedef = hedefler(d)?;
	let serit = d.s("serit").max(0.5);
	satirlar.iter().enumerate().map(|(i, s)| {
		let k = kutu(b, i, s)?;
		let k = [k[0].floor(), k[1].floor(), k[2].ceil(), k[3].ceil()];
		let dikey = d.n("yon") == 0;
		let boy = if dikey { k[3] - k[1] } else { k[2] - k[0] };
		let adet = (boy / serit).ceil() as usize;
		if adet < 2 { return Err("Şerit klipten büyük; daha küçük şerit seç".into()); }
		if adet > 5000 { return Err("5000 şeritten çok olur; şeridi büyüt".into()); }
		let (stil, temel) = (b.stil(s), Metin::oku(&sil(&b.konumlu(s), &["clip", "iclip"])));
		(0..adet).map(|n| {
			let mut m = temel.clone();
			let t = ilerleme(n, adet, d.s("ivme"), d.a("orta"));
			for e in &hedef {
				for (j, birim) in m.birimler.iter_mut().enumerate() {
					if j > 0 && !birim.etiketler().any(|x| x.mi(&e.ad)) { continue; }
					let deger = ara(&e.ad, &temel.durum(j, &e.ad, &stil), &e.deger, t, kip(d)).ok_or_else(|| format!("\\{} değeri okunamadı", e.ad))?;
					birim.koy(Etk::yeni(&e.ad, deger));
				}
			}
			let (bas, son) = (n as f64 * serit, (n + 1) as f64 * serit);
			let p = if dikey { [k[0], k[1] + bas, k[2], (k[1] + son).min(k[3])] } else { [k[0] + bas, k[1], (k[0] + son).min(k[2]), k[3]] };
			m.koy("clip", format!("({})", p.map(sayi).join(",")));
			Ok(metinle(s, m.yaz()))
		}).collect()
	}).collect()
}

/// GradientByChar: `{*…}` blokları sonradan ayırt edilip silinebilir.
fn blok_gecisi(metin: &str, stil: &Stil, ivme: f64, hsl: bool) -> Result<String, String> {
	let mut m = Metin::oku(&gecisi_sil(metin));
	let duraklar: Vec<usize> = (0..m.birimler.len()).filter(|&j| m.birimler[j].etiketler().next().is_some()).collect();
	if duraklar.len() < 2 { return Err("Geçiş için satırda en az iki etiket bloğu olmalı".into()); }
	let kaynak = m.clone();
	for cift in duraklar.windows(2) {
		let (bas, son) = (cift[0], cift[1]);
		let hedef: Vec<&Etk> = kaynak.birimler[son].etiketler().filter(|e| GECIS_ETIKETLERI.contains(&kok(&e.ad))).collect();
		let mut onceki: Vec<String> = hedef.iter().map(|e| kaynak.durum(bas, &e.ad, stil)).collect();
		let ilk = onceki.clone();
		for yer in bas + 1..son {
			if kaynak.birimler[yer].bosluk() { continue; }
			let t = ((yer - bas) as f64 / (son - bas) as f64).powf(ivme.max(0.01));
			let mut blok = vec![Etk::yeni("", "*")];
			for (n, e) in hedef.iter().enumerate() {
				let Some(deger) = ara(&e.ad, &ilk[n], &e.deger, t, AraKip { kisa: true, hsl }) else { continue };
				if deger != onceki[n] { blok.push(Etk::yeni(&e.ad, deger.clone())); onceki[n] = deger; }
			}
			if blok.len() > 1 { m.birimler[yer].bloklar.push(blok); }
		}
	}
	Ok(m.yaz())
}

fn gecisi_sil(metin: &str) -> String {
	let mut m = Metin::oku(metin);
	for birim in &mut m.birimler { birim.bloklar.retain(|blok| !(blok.first().is_some_and(|e| e.ad.is_empty() && e.deger.starts_with('*')) && etiketli(blok))); }
	m.yaz()
}

fn hepsine_gecis(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	if satirlar.len() < 2 { return Err("En az iki satır seç".into()); }
	let adlar = d.adlar("adlar");
	if adlar.is_empty() { return Err("Geçecek etiket seçilmedi".into()); }
	let cozulmus: Vec<Metin> = satirlar.iter().map(|s| Metin::oku(&b.konumlu(s))).collect();
	let gorunen = cozulmus[0].gorunen();
	if cozulmus.iter().any(|m| m.gorunen() != gorunen) { return Err("Seçili satırların metni aynı olmalı".into()); }
	let kutular: Vec<[f64; 4]> = match klip_kutusu(&satirlar[0].metin) {
		Some(k) => vec![k],
		None => satirlar.iter().enumerate().map(|(i, s)| kutu(b, i, s)).collect::<Result<_, _>>()?,
	};
	let yatay = d.n("yon") == 0;
	let (e, o) = if yatay { (0, 2) } else { (1, 3) };
	let bas = kutular.iter().map(|k| k[e]).fold(f64::MAX, f64::min).floor();
	let son = kutular.iter().map(|k| k[o]).fold(f64::MIN, f64::max).ceil();
	let (serit, sinir) = (d.s("serit").max(0.5), if yatay { b.boyut.0 } else { b.boyut.1 });
	let ortalama = (son - bas) / serit / (satirlar.len() - 1) as f64;
	let toplam = ((son - bas) / serit).ceil() as usize;
	if toplam > 5000 { return Err("5000 şeritten çok olur; şeridi büyüt".into()); }
	let (mut yeni, mut sira) = (Vec::new(), 0usize);
	for aralik in 0..satirlar.len() - 1 {
		let adet = ((aralik + 1) as f64 * ortalama).ceil() as usize - sira;
		let (a, c) = (&cozulmus[aralik], &cozulmus[aralik + 1]);
		let (sa, sc) = (b.stil(&satirlar[aralik]), b.stil(&satirlar[aralik + 1]));
		for n in 0..adet {
			let t = if adet < 2 { 1.0 } else { (n as f64).powf(d.s("ivme")) / ((adet - 1) as f64).powf(d.s("ivme")) };
			let mut m = a.clone();
			m.bas_sil(&["clip", "iclip"]);
			for ad in &adlar {
				if *ad == "org" && a.al("org").is_none() && c.al("org").is_none() { continue; }
				let deger = |m: &Metin, stil: &Stil, s: &Satir| match *ad {
					"pos" => cift(b.konum(s)),
					"org" => m.al("org").map_or_else(|| cift(b.konum(s)), str::to_string),
					_ => m.durum(0, ad, stil),
				};
				let (x, y) = (deger(a, &sa, &satirlar[aralik]), deger(c, &sc, &satirlar[aralik + 1]));
				// İki uçta da stil değeri olan etiket yazılmaz.
				if x == y && a.al(ad).is_none() { continue; }
				if *ad == "pos" && a.al("move").is_some() { continue; }
				if let Some(deger) = ara(ad, &x, &y, t, kip(d)) { m.koy(ad, deger); }
			}
			let ilk = if sira == 0 { 0.0 } else { bas + sira as f64 * serit };
			let uc = if sira + 1 >= toplam { sinir } else { bas + (sira + 1) as f64 * serit };
			let k = if yatay { [ilk, 0.0, uc, b.boyut.1] } else { [0.0, ilk, b.boyut.0, uc] };
			m.koy("clip", format!("({})", k.map(sayi).join(",")));
			yeni.push(metinle(&satirlar[aralik], m.yaz()));
			sira += 1;
		}
	}
	let mut cikti: Vec<Vec<Satir>> = satirlar.iter().map(|s| vec![Satir { yorum: true, ..s.clone() }]).collect();
	cikti.last_mut().unwrap().extend(yeni);
	Ok(cikti)
}

fn golge_ayir(metin: &str) -> String {
	let mut m = Metin::oku(metin);
	for blok in m.birimler.iter_mut().flat_map(|b| &mut b.bloklar) {
		while let Some(yer) = blok.iter().position(|e| e.ad == "shad") {
			let deger = blok[yer].deger.clone();
			blok.splice(yer..=yer, [Etk::yeni("xshad", deger.clone()), Etk::yeni("yshad", deger)]);
		}
	}
	m.yaz()
}

fn sirala(_: &Baglam, satirlar: &[Satir], _: &Degerler) -> Sonuc {
	const SIRA: &[&str] = &["r", "an", "a", "q", "pos", "move", "org", "fad", "fade", "fn", "fs", "fscx", "fscy", "fsp", "b", "i", "u", "s", "bord", "xbord", "ybord",
		"shad", "xshad", "yshad", "blur", "be", "c", "2c", "3c", "4c", "alpha", "1a", "2a", "3a", "4a", "frx", "fry", "frz", "fax", "fay", "clip", "iclip"];
	her_biri(satirlar, |_, s| {
		let mut m = Metin::oku(&s.metin);
		for blok in m.birimler[0].bloklar.iter_mut().filter(|blok| etiketli(blok)) {
			tekillestir(blok);
			let ilk_t = blok.iter().position(|e| e.ad == "t" || e.ad.is_empty()).unwrap_or(blok.len());
			blok[..ilk_t].sort_by_key(|e| SIRA.iter().position(|ad| *ad == kok(&e.ad)).unwrap_or(SIRA.len()));
		}
		Ok(metinle(s, m.yaz()))
	})
}

/// Giriş ve çıkış süreleri; "videodaki kare" seçenekleri satıra göre hesaplanır.
fn sureler(b: &Baglam, s: &Satir, d: &Degerler) -> Result<(f64, f64), String> {
	let (mut gir, mut cik) = (d.s("gir").max(0.0), d.s("cik").max(0.0));
	if d.a("gkare") { gir = (b.zaman()?.simdi - s.bas) as f64; }
	if d.a("ckare") { cik = (s.son - b.zaman()?.simdi) as f64; }
	if gir < 0.0 || cik < 0.0 { return Err("Videodaki kare satırın dışında".into()); }
	Ok((gir, cik))
}

fn fad(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	her_biri(satirlar, |_, s| {
		let (gir, cik) = sureler(b, s, d)?;
		let mut m = Metin::oku(&s.metin);
		m.bas_sil(&["fad", "fade"]);
		if gir > 0.0 || cik > 0.0 { m.koy("fad", cift((gir, cik))); }
		Ok(metinle(s, m.yaz()))
	})
}

fn ivmeli(t1: f64, t2: f64, ivme: f64, ic: &str) -> Etk {
	let ivme = if ivme == 1.0 { String::new() } else { format!("{},", sayi(ivme)) };
	Etk::yeni("t", format!("({},{},{ivme}{ic})", sayi(t1), sayi(t2)))
}

fn alfayla(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	her_biri(satirlar, |_, s| {
		let ((gir, cik), sure, stil) = (sureler(b, s, d)?, (s.son - s.bas) as f64, b.stil(s));
		let mut m = Metin::oku(&s.metin);
		m.bas_sil(&["fad", "fade"]);
		let kaynak = m.clone();
		let ayri = kaynak.birimler.iter().flat_map(Birim::etiketler).any(|e| matches!(e.ad.as_str(), "1a" | "3a" | "4a"))
			|| ["1a", "3a", "4a"].iter().any(|ad| stil.deger(ad) != "&H00&");
		let alfalar: &[&str] = if ayri { &["1a", "3a", "4a"] } else { &["alpha"] };
		let renkler = ["c", "3c", "4c"];
		for (j, birim) in m.birimler.iter_mut().enumerate() {
			let kendi = |ad: &str| kaynak.birimler[j].etiketler().any(|e| e.mi(ad) || (e.ad == "alpha" && ad.ends_with('a')));
			let sec = |renkli: bool| -> Vec<&str> {
				let liste: &[&str] = if renkli { &renkler } else { alfalar };
				liste.iter().copied().filter(|ad| j == 0 || kendi(ad)).collect()
			};
			let mut donusumler = Vec::new();
			let giris = sec(d.a("grenk"));
			if gir > 0.0 && !giris.is_empty() {
				let ic: String = giris.iter().map(|ad| format!("\\{ad}{}", kaynak.durum(j, ad, &stil))).collect();
				for ad in &giris { birim.koy(Etk::yeni(ad, if d.a("grenk") { d.y("r1") } else { "&HFF&" })); }
				donusumler.push(ivmeli(0.0, gir, d.s("givme"), &ic));
			}
			let cikis = sec(d.a("crenk"));
			if cik > 0.0 && !cikis.is_empty() {
				let ic: String = cikis.iter().map(|ad| format!("\\{ad}{}", if d.a("crenk") { d.y("r2") } else { "&HFF&" })).collect();
				donusumler.push(ivmeli(sure - cik, sure, d.s("civme"), &ic));
			}
			for t in donusumler { birim.koy(t); }
		}
		if d.a("fad") {
			let deger = (if d.a("grenk") { gir } else { 0.0 }, if d.a("crenk") { cik } else { 0.0 });
			if deger != (0.0, 0.0) { m.koy("fad", cift(deger)); }
		}
		Ok(metinle(s, m.yaz()))
	})
}

fn etiketle_belir(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let hedef = hedefler(d)?;
	her_biri(satirlar, |_, s| {
		let (stil, sure, mut m) = (b.stil(s), (s.son - s.bas) as f64, Metin::oku(&s.metin));
		let asil: String = hedef.iter().map(|e| format!("\\{}{}", e.ad, m.durum(0, &e.ad, &stil))).collect();
		let (gir, cik) = (d.s("gir"), d.s("cik"));
		if gir > 0.0 {
			for e in &hedef { m.koy(&e.ad, e.deger.clone()); }
			m.birimler[0].koy(ivmeli(0.0, gir, d.s("givme"), &asil));
		}
		if cik > 0.0 {
			let ic: String = hedef.iter().map(|e| {
				let ters = d.a("ayna") && matches!(kok(&e.ad), "frz" | "fry" | "fax" | "xshad");
				let deger = e.deger.trim().parse::<f64>().ok().filter(|_| ters).map_or_else(|| e.deger.clone(), |v| sayi(-v));
				format!("\\{}{deger}", e.ad)
			}).collect();
			m.birimler[0].koy(ivmeli(sure - cik, sure, d.s("civme"), &ic));
		}
		Ok(metinle(s, m.yaz()))
	})
}

fn harfle_belir(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let (gir, cik, harf) = (d.s("gir"), d.s("cik"), d.s("harf"));
	if (gir > 0.0 && gir <= harf) || (cik > 0.0 && cik <= harf) { return Err("Bir harfin süresi toplam süreden kısa olmalı".into()); }
	if gir <= 0.0 && cik <= 0.0 { return Err("Giriş ya da çıkış süresi ver".into()); }
	her_biri(satirlar, |_, s| {
		let mut m = Metin::oku(&s.metin);
		if m.cizim_mi() { return Err("Çizim satırında harf belirmesi olmaz".into()); }
		m.bas_sil(&["fad", "fade"]);
		let (stil, sure, kaynak) = (b.stil(s), (s.son - s.bas) as f64, m.clone());
		let yerler: Vec<usize> = (0..m.birimler.len()).filter(|&j| !m.birimler[j].bosluk()).collect();
		let son = yerler.len().max(2) - 1;
		for (sira, &j) in yerler.iter().enumerate() {
			let n = (if d.a("sag") { yerler.len() - 1 - sira } else { sira }) as f64 / son as f64;
			let asil = kaynak.durum(j, "alpha", &stil);
			let birim = &mut m.birimler[j];
			birim.koy(Etk::yeni("alpha", if gir > 0.0 { "&HFF&" } else { asil.as_str() }));
			if gir > 0.0 { let t = ((gir - harf) * n).floor(); birim.koy(ivmeli(t, t + harf, 1.0, &format!("\\alpha{asil}"))); }
			if cik > 0.0 { let t = (sure - cik + (cik - harf) * n).floor(); birim.koy(ivmeli(t, t + harf, 1.0, "\\alpha&HFF&")); }
		}
		Ok(metinle(s, m.yaz()))
	})
}

fn boyunca(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let (gir, cik) = (d.s("gir").max(0.0), d.s("cik").max(0.0));
	let ilk = satirlar.iter().map(|s| s.bas).min().unwrap_or(0);
	let mut yer = 0.0;
	let araliklar: Vec<(f64, f64)> = satirlar.iter().map(|s| {
		let bas = if d.a("saat") { (s.bas - ilk) as f64 } else { yer };
		yer = bas + (s.son - s.bas) as f64;
		(bas, yer)
	}).collect();
	let toplam = araliklar.iter().map(|a| a.1).fold(0.0, f64::max);
	if gir + cik > toplam { return Err("Süreler satırların toplamından uzun".into()); }
	let gorunurluk = |t: f64| {
		let g = if gir > 0.0 { (t / gir).min(1.0) } else { 1.0 };
		let c = if cik > 0.0 { ((toplam - t) / cik).min(1.0) } else { 1.0 };
		g.min(c).max(0.0)
	};
	her_biri(satirlar, |i, s| {
		let ((bas, son), stil) = (araliklar[i], b.stil(s));
		if gorunurluk(bas) >= 1.0 && gorunurluk(son) >= 1.0 && !(bas < gir || son > toplam - cik) { return Ok(s.clone()); }
		let mut m = Metin::oku(&s.metin);
		m.bas_sil(&["fad", "fade"]);
		let kaynak = m.clone();
		let asil: Vec<(&str, f64)> = ["1a", "3a", "4a"].map(|ad| (ad, onalti(&kaynak.durum(0, ad, &stil)).unwrap_or(0) as f64)).into();
		// Bütün parçalar aynı saydamlıktaysa tek \alpha yeter.
		let asil = if asil.iter().all(|a| a.1 == asil[0].1) { vec![("alpha", asil[0].1)] } else { asil };
		let yaz = |t: f64| -> Vec<(&str, String)> { asil.iter().map(|&(ad, v)| (ad, alfa_yaz(255.0 - (255.0 - v) * gorunurluk(t)))).collect() };
		m.bas_sil(&["alpha", "1a", "3a", "4a"]);
		let mut onceki = yaz(bas);
		for (ad, deger) in &onceki { m.koy(ad, deger.clone()); }
		let mut duraklar: Vec<f64> = [gir, toplam - cik].into_iter().filter(|t| *t > bas && *t < son).chain([son]).collect();
		duraklar.sort_by(f64::total_cmp);
		let mut t0 = bas;
		for t in duraklar {
			let yeni = yaz(t);
			if yeni != onceki {
				let ic: String = yeni.iter().map(|(ad, v)| format!("\\{ad}{v}")).collect();
				m.birimler[0].koy(ivmeli(t0 - bas, t - bas, 1.0, &ic));
			}
			(onceki, t0) = (yeni, t);
		}
		Ok(metinle(s, m.yaz()))
	})
}

fn kliple(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	her_biri(satirlar, |i, s| {
		let mut m = Metin::oku(&b.konumlu(s));
		m.bas_sil(&["clip", "iclip"]);
		let k = (b.ciz)(i, &m.yaz()).ok_or("Yazının kutusu ölçülemedi")?;
		let (pay, sure) = (d.s("pay"), (s.son - s.bas) as f64);
		let k = [k[0] - pay, k[1] - pay, k[2] + pay, k[3] + pay];
		let klip = |k: [f64; 4]| format!("({})", k.map(sayi).join(","));
		let (gir, cik) = (d.s("gir"), d.s("cik"));
		m.koy("clip", klip(if gir > 0.0 { [k[0], k[1], k[0] + 2.0, k[3]] } else { k }));
		if gir > 0.0 { m.birimler[0].koy(ivmeli(0.0, gir, d.s("givme"), &format!("\\clip{}", klip(k)))); }
		if cik > 0.0 { m.birimler[0].koy(ivmeli(sure - cik, sure, d.s("civme"), &format!("\\clip{}", klip([k[2] - 2.0, k[1], k[2], k[3]])))); }
		Ok(metinle(s, m.yaz()))
	})
}

fn ko_ile(_: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	her_biri(satirlar, |_, s| {
		let mut m = Metin::oku(&s.metin);
		m.ele(|ad| ad != "ko");
		let yerler: Vec<usize> = (0..m.birimler.len()).filter(|&j| !m.birimler[j].bosluk() && (!d.a("kelime") || j == 0 || m.birimler[j - 1].bosluk())).collect();
		if yerler.is_empty() { return Err("Görünen metin yok".into()); }
		let toplam = d.s("sure") / 10.0;
		let sinir = |n: usize| (toplam * n as f64 / yerler.len() as f64).round();
		for (n, &j) in yerler.iter().enumerate() { m.birimler[j].koy(Etk::yeni("ko", sayi(sinir(n + 1) - sinir(n)))); }
		m.koy("2a", "&HFF&");
		Ok(metinle(s, m.yaz()))
	})
}

#[cfg(test)]
mod testler {
	use super::sinama::*;
	use super::*;

	fn y(v: &str) -> Deger { Deger::Yazi(v.into()) }
	fn s(v: f64) -> Deger { Deger::Sayi(v) }

	#[test]
	fn hydra_yerlere_koyar() {
		let koy = |yer: f64, metin: &str, m: &str| metinler(calistir("Etiket uygula", &[m], &[("etiketler", y(r"\bord3")), ("yer", s(yer)), ("metin", y(metin))])).remove(0);
		assert_eq!(koy(0.0, "", r"{\t(\bord9)\blur1}ab"), r"{\bord3\t(\bord9)\blur1}ab");
		assert_eq!(koy(1.0, "", "a b"), r"{\bord3}a {\bord3}b");
		assert_eq!(koy(2.0, "", "ab cd"), r"{\bord3}ab {\bord3}cd");
		assert_eq!(koy(3.0, "", "abc"), r"ab{\bord3}c");
		assert_eq!(koy(5.0, "b*c", "abcd"), r"ab{\bord3}cd");
		assert_eq!(koy(6.0, "bc", r"{\bord1}abcd"), r"{\bord1}a{\bord3}bc{\bord1}d");
		assert_eq!(metinler(calistir("Etiket uygula", &[r"{\i1}a"], &[("i", Deger::Acik(true))])), [r"{\i0}a"]);
	}

	#[test]
	fn hydra_donusum_ve_gecisler() {
		assert_eq!(metinler(calistir("Dönüşüm (\\t) ekle", &[r"{\frz10}a"], &[("etiketler", y(r"\frz20")), ("goreli", Deger::Acik(true))])), [r"{\frz10\t(\frz30)}a"]);
		assert_eq!(metinler(calistir("Dönüşüm (\\t) ekle", &["a"], &[("etiketler", y(r"\blur2")), ("t2", s(300.0)), ("ivme", s(2.0))])), [r"{\t(0,300,2,\blur2)}a"]);
		assert_eq!(metinler(calistir("Harf harf geçiş", &["abc"], &[("etiketler", y(r"\c&H000000&"))])), [r"{\c&HFFFFFF&}a{\c&H808080&}b{\c&H000000&}c"]);
		assert_eq!(metinler(calistir("Harf harf geçiş", &["abc"], &[("etiketler", y(r"\bord4")), ("orta", Deger::Acik(true))])), [r"{\bord2}a{\bord4}b{\bord2}c"]);
		assert_eq!(metinler(calistir("Satır satır geçiş", &["a", "a", "a"], &[("etiketler", y(r"\bord6"))])), [r"{\bord2}a", r"{\bord4}a", r"{\bord6}a"]);
		let m = metinler(calistir("Şeritli geçiş", &[r"{\pos(1,1)\clip(0,0,10,6)}a"], &[("etiketler", y(r"\bord4"))]));
		assert_eq!(m, [r"{\pos(1,1)\bord2\clip(0,0,10,2)}a", r"{\pos(1,1)\bord3\clip(0,2,10,4)}a", r"{\pos(1,1)\bord4\clip(0,4,10,6)}a"]);
	}

	#[test]
	fn blok_gecisi_geri_alinir() {
		let m = r"{\bord0}ab c{\bord4}d";
		let gecis = metinler(calistir("Bloklar arası harf geçişi", &[m], &[])).remove(0);
		assert_eq!(gecis, r"{\bord0}a{*\bord1}b {*\bord3}c{\bord4}d");
		assert_eq!(gecisi_sil(&gecis), m);
		assert!(calistir("Bloklar arası harf geçişi", &["abc"], &[]).is_err());
	}

	#[test]
	fn her_seyde_gecis_seritleri_kaplar() {
		let sonuc = calistir("Her şeyde geçiş", &[r"{\pos(0,0)\bord0\clip(100,0,120,20)}a", r"{\pos(0,0)\bord3}a"], &[]).unwrap();
		assert!(sonuc[0][0].yorum && sonuc[1][0].yorum);
		let m: Vec<&str> = sonuc[1][1..].iter().map(|s| s.metin.as_str()).collect();
		assert_eq!(m, [r"{\pos(0,0)\bord0\clip(0,0,105,720)}a", r"{\pos(0,0)\bord1\clip(105,0,110,720)}a", r"{\pos(0,0)\bord2\clip(110,0,115,720)}a", r"{\pos(0,0)\bord3\clip(115,0,1280,720)}a"]);
	}

	#[test]
	fn belirmeler() {
		assert_eq!(metinler(calistir("Belirme/kaybolma (\\fad)", &[r"{\fad(1,2)\b1}a"], &[("gkare", Deger::Acik(true))])), [r"{\b1\fad(500,200)}a"]);
		let m = metinler(calistir("Harf harf belirme", &["ab"], &[("gir", s(300.0)), ("harf", s(100.0))])).remove(0);
		assert_eq!(m, r"{\alpha&HFF&\t(0,100,\alpha&H00&)}a{\alpha&HFF&\t(200,300,\alpha&H00&)}b");
		assert_eq!(metinler(calistir("Harf belirmesini sil", &[&m], &[])), ["ab"]);
		let m = metinler(calistir("Klip ile belirme", &[r"{\pos(10,10)}ab"], &[])).remove(0);
		assert_eq!(m, r"{\pos(10,10)\clip(7,7,9,33)\t(0,300,\clip(7,7,33,33))}ab");
		let m = metinler(calistir("Satırlar boyunca belirme", &[r"{\4a&H00&}a", r"{\4a&H00&}a"], &[("saat", Deger::Acik(false)), ("gir", s(1500.0)), ("cik", s(0.0))]));
		assert_eq!(m, [r"{\alpha&HFF&\t(0,1000,\alpha&H55&)}a", r"{\alpha&H55&\t(0,500,\alpha&H00&)}a"]);
		assert_eq!(metinler(calistir("\\ko ile belirme", &["ab c"], &[("sure", s(300.0))])), [r"{\ko10\2a&HFF&}a{\ko10}b {\ko10}c"]);
	}
}

//! NecrosCopy, Relocator (yerleştirme, hareket, biçim), Significance ve ScriptCleanup.

use super::*;
use Alan::*;

const KOPYA: &str = "an pos move org fs fscx fscy fsp frz frx fry fax fay bord shad blur be c 3c 4c alpha clip";
const YUVARLA: &[&str] = &["1", "0.1", "0.01"];

macro_rules! arac {
	($kume:literal, $ad:literal, $aciklama:literal, [$($alan:expr),* $(,)?], $calis:expr) => {
		Arac { kume: $kume, ad: $ad, aciklama: $aciklama, alanlar: &[$($alan),*], calis: $calis }
	};
}

pub(super) const ARACLAR: &[Arac] = &[
	// NecrosCopy
	arac!("NecrosCopy", "İlk satırdan kopyala", "Seçimin ilk satırındaki etiketleri ve alanları diğerlerine kopyalar.",
		[EtiketSec("adlar", "Etiketler", KOPYA), Acik("bas", "Başlangıç zamanı", false), Acik("son", "Bitiş zamanı", false), Acik("stil", "Stil", false),
			Acik("oyuncu", "Oyuncu", false), Acik("etki", "Efekt", false), Acik("katman", "Katman", false), Acik("metin", "Metin (etiketler kalır)", false)], kopyala),
	arac!("NecrosCopy", "Bütün baş etiketleri kopyala", "İlk satırın başındaki etiket bloğunu diğerlerininkinin yerine koyar.", [Acik("stil", "Stili de kopyala", false)], |_, s, d| {
		let ilk = s.first().cloned().unwrap_or_default();
		let bas = Metin::oku(&ilk.metin).birimler[0].bloklar.clone();
		her_biri(s, |i, s| {
			if i == 0 { return Ok(s.clone()); }
			let mut m = Metin::oku(&s.metin);
			m.birimler[0].bloklar = bas.clone();
			Ok(Satir { stil: if d.a("stil") { ilk.stil.clone() } else { s.stil.clone() }, ..metinle(s, m.yaz()) })
		})
	}),
	arac!("NecrosCopy", "Harflere böl", "Her harf kendi satırında, bulunduğu yerde kalır.", [Sayi("aralik", "Ek harf aralığı (px)", 0.0)], |b, s, d| bol(b, s, d.s("aralik"), |_, _, _| true)),
	arac!("NecrosCopy", "Kelimelere böl", "Her kelime kendi satırında, bulunduğu yerde kalır.", [], |b, s, _| bol(b, s, 0.0, |m, i, _| m.birimler[i - 1].bosluk())),
	arac!("NecrosCopy", "\\N yerlerinden böl", "Yazının her satırı ayrı altyazı satırı olur.", [], |b, s, _| bol(b, s, 0.0, |m, i, _| m.birimler[i - 1].satir_sonu())),
	arac!("NecrosCopy", "Etiketlerden böl", "Her etiket bloğunda yeni satır başlar.", [], |b, s, _| bol(b, s, 0.0, |m, i, _| m.birimler[i].etiketler().next().is_some())),
	arac!("NecrosCopy", "İşaretten böl", "Metindeki işaretin olduğu yerlerden böler; işaret silinir.", [Yazi("isaret", "İşaret", "|")], |b, s, d| {
		let isaret = d.y("isaret").to_string();
		if isaret.graphemes(true).count() != 1 { return Err("İşaret tek karakter olmalı".into()); }
		let mut sonuc = bol(b, s, 0.0, |m, i, _| m.birimler[i - 1].yazi == isaret)?;
		for s in sonuc.iter_mut().flatten() { s.metin = s.metin.replace(&isaret, ""); }
		Ok(sonuc)
	}),
	arac!("NecrosCopy", "3B gölge", "Gölgeyi piksel piksel katmanlara böler; dolu bir derinlik oluşur.", [], golge_3b),

	// Relocator: yerleştirme
	arac!("Relocator", "Taşı", "Konum etiketlerini verilen kadar kaydırır.", [Sayi("x", "X", 0.0), Sayi("y", "Y", 0.0), Acik("org", "\\org de", true), Acik("klip", "Klip de", true)], |b, s, d| {
		let mut adlar = vec!["pos", "move"];
		if d.a("org") { adlar.push("org"); }
		if d.a("klip") { adlar.push("clip"); }
		let (x, y) = (d.s("x"), d.s("y"));
		her_biri(s, |_, s| Ok(metinle(s, nokta_cevir(&b.konumlu(s), &adlar, |p| (p.0 + x, p.1 + y)))))
	}),
	arac!("Relocator", "X'te hizala", "Bütün satırları aynı X'e getirir.", [Sayi("deger", "X", 0.0), Acik("ilk", "İlk satırdan al", true)], |b, s, d| hizala(b, s, d, true)),
	arac!("Relocator", "Y'de hizala", "Bütün satırları aynı Y'ye getirir.", [Sayi("deger", "Y", 0.0), Acik("ilk", "İlk satırdan al", true)], |b, s, d| hizala(b, s, d, false)),
	arac!("Relocator", "Klip ile taşı", "Klibin ilk noktasından ikincisine olan kadar kaydırır.", [], |b, s, _| her_biri(s, |_, s| {
		let n = iki_nokta(&s.metin)?;
		let (dx, dy) = (n[1].0 - n[0].0, n[1].1 - n[0].1);
		Ok(metinle(s, klipsiz(&nokta_cevir(&b.konumlu(s), &["pos", "move"], |p| (p.0 + dx, p.1 + dy)))))
	})),
	arac!("Relocator", "Klip izinden konum (kare kare)", "Her satırın klibinin ilk noktası, ilk satıra göre ne kadar kaydıysa konum da o kadar kayar.", [], |b, s, _| {
		let ilk = s.first().ok_or("Satır seçilmedi")?;
		let (n0, p0) = (klip_ilk(&ilk.metin)?, b.konum(ilk));
		her_biri(s, |_, s| { let n = klip_ilk(&s.metin)?; Ok(metinle(s, koy(&klipsiz(&s.metin), "pos", cift((n.0 - n0.0 + p0.0, n.1 - n0.1 + p0.1))))) })
	}),
	arac!("Relocator", "Klip boyunca izle", "Satırı karelere böler; klibin her noktası sıradaki karenin konumudur.",
		[Sayi("kare", "Nokta başına kare", 1.0), Acik("ilk", "Başlangıç noktası ilk kare", true), Acik("x", "X", true), Acik("y", "Y", true)], klip_izle),
	arac!("Relocator", "\\org → \\fax", "Dönüş merkezine giden çizgiden eğim hesaplar.", [], |b, s, _| her_biri(s, |_, s| {
		let org = nokta(&s.metin, "org").ok_or("Satırda \\org yok")?;
		let p = b.konum(s);
		let aci = ((p.0 - org.0) / (p.1 - org.1)).atan().to_degrees() - b.sayi(s, "frz");
		let fax = aci.to_radians().tan() / (b.sayi(s, "fscx") / b.sayi(s, "fscy"));
		if !fax.is_finite() { return Err("\\org ile \\pos aynı yükseklikte olamaz".into()); }
		Ok(metinle(s, koy(&sil(&b.konumlu(s), &["org"]), "fax", sayi(fax))))
	})),
	arac!("Relocator", "\\frz + \\org → \\pos", "Dönüş merkezini konuma katar; görüntü değişmez.", [], |b, s, _| her_biri(s, |_, s| {
		let org = nokta(&s.metin, "org").ok_or("Satırda \\org yok")?;
		Ok(metinle(s, koy(&sil(&s.metin, &["org"]), "pos", cift(dondur(b.konum(s), org, b.sayi(s, "frz"))))))
	})),
	arac!("Relocator", "Yatay ayna", "Satırı dikey eksene göre aynalar. Eksen 0 ise ekranın ortasıdır.", [Sayi("eksen", "Eksen X", 0.0), Acik("dondur", "Yazıyı da çevir (\\fry)", false), Acik("tut", "Özgün satırı koru", true)], |b, s, d| ayna(b, s, d, true)),
	arac!("Relocator", "Dikey ayna", "Satırı yatay eksene göre aynalar. Eksen 0 ise ekranın ortasıdır.", [Sayi("eksen", "Eksen Y", 0.0), Acik("dondur", "Yazıyı da çevir (\\frx)", false), Acik("tut", "Özgün satırı koru", true)], |b, s, d| ayna(b, s, d, false)),
	arac!("Relocator", "Titret (kare kare)", "Hazır karelere bölünmüş satırların konumunu rasgele oynatır.",
		[Sayi("x", "X sapması", 5.0), Sayi("y", "Y sapması", 5.0), Sayi("aci", "Açı sapması", 0.0), Sayi("olcek", "Ölçek sapması (%)", 0.0), Acik("yumusak", "Yumuşak", false), Acik("katman", "Aynı anda başlayanlar birlikte", true)], titret),
	arac!("Relocator", "Kare izini düzelt", "Ara satırları ilk ve son konum arasında eşit dağıtır ya da var olan izi yumuşatır.",
		[Sayi("ivme", "İvme", 1.0), Sayi("guc", "Yumuşatma (0: düz çizgi, 1-100)", 0.0), Acik("x", "X", true), Acik("y", "Y", true)], iz_duzelt),
	arac!("Relocator", "Trambolin", "Satırı karelere böler; hedefe hızlanıp geri döner.", [Sayi("x", "X uzaklığı", 0.0), Sayi("y", "Y uzaklığı", 50.0), Sayi("kare", "Tek yön kare", 10.0), Sayi("ivme", "İvme", 2.0)], |b, s, d| salinim(b, s, d, false)),
	arac!("Relocator", "Sinüs salınımı", "Satırı karelere böler; iki nokta arasında yumuşakça gidip gelir.", [Sayi("x", "X uzaklığı", 50.0), Sayi("y", "Y uzaklığı", 0.0), Sayi("kare", "Tek yön kare", 10.0), Sayi("ivme", "İvme", 2.0)], |b, s, d| salinim(b, s, d, true)),
	arac!("Relocator", "Gölge katmanı", "Gölgeyi alt katmanda ayrı bir satıra çıkarır.", [Sayi("x", "X (0: satırdan)", 0.0), Sayi("y", "Y (0: satırdan)", 0.0)], golge_katmani),
	arac!("Relocator", "Gölgeye göre ortala", "Yazıyı gölgesinin yarısı kadar geri çeker.", [], |b, s, _| her_biri(s, |_, s| {
		let (x, y) = golge(b, s);
		if x == 0.0 && y == 0.0 { return Err("Gölge yok".into()); }
		Ok(metinle(s, nokta_cevir(&b.konumlu(s), &["pos", "move"], |p| (p.0 - x / 2.0, p.1 - y / 2.0))))
	})),
	arac!("Relocator", "X ↔ Y izi", "Kare kare izin X ve Y hareketini yer değiştirir.", [Acik("ters", "Yönü ters çevir", false)], |b, s, d| {
		let r = b.konum(s.first().ok_or("Satır seçilmedi")?);
		let yon = if d.a("ters") { -1.0 } else { 1.0 };
		her_biri(s, |_, s| { let p = b.konum(s); Ok(metinle(s, koy(&s.metin, "pos", cift((r.0 + yon * (p.1 - r.1), r.1 + yon * (p.0 - r.0)))))) })
	}),
	arac!("Relocator", "Yazıyı bük", "İlk ve son satır yerinde kalır; aradakiler yay biçiminde dizilir.", [Sayi("yukseklik", "Yay yüksekliği", 50.0)], |b, s, d| {
		let (Some(a), Some(z)) = (s.first(), s.last()) else { return Err("Satır seçilmedi".into()) };
		let (a, z) = (b.konum(a), b.konum(z));
		let boy = (z.0 - a.0).hypot(z.1 - a.1);
		if boy < 1e-6 { return Err("İlk ve son satır aynı yerde".into()); }
		let (nx, ny) = ((z.1 - a.1) / boy, -(z.0 - a.0) / boy);
		her_biri(s, |_, s| {
			let p = b.konum(s);
			let t = (((p.0 - a.0) * (z.0 - a.0) + (p.1 - a.1) * (z.1 - a.1)) / (boy * boy)).clamp(0.0, 1.0);
			let k = 4.0 * t * (1.0 - t) * d.s("yukseklik");
			Ok(metinle(s, koy(&s.metin, "pos", cift((p.0 + nx * k, p.1 + ny * k)))))
		})
	}),
	arac!("Relocator", "Çoğalt", "Satırın düzgün aralıklı kopyalarını yapar.",
		[Sayi("adet", "Kopya sayısı", 3.0), Sayi("x", "Son kopyanın X uzaklığı", 100.0), Sayi("y", "Son kopyanın Y uzaklığı", 0.0), Sayi("xivme", "X ivmesi", 1.0), Sayi("yivme", "Y ivmesi", 1.0),
			Acik("move", "Uzaklığı \\move bitişinden al", false), Sayi("gecikme", "Kopya başına gecikme (ms)", 0.0), Acik("son", "Bitiş zamanı kalsın", false)], cogalt),

	// Relocator: hareket
	arac!("Hareket", "İki satırı \\move yap", "Transmove: ardışık iki satır tek satır olur; konum \\move, farklı etiketler \\t ile geçer. Seçim çift sayıda olmalı.",
		[Acik("tut", "İkinci satırı koru", false), Acik("kisa", "Açılar kısa yönden", true), Acik("zaman", "Zamanları yaz", false)], donustur_tasi),
	arac!("Hareket", "\\move yatay", "Hareketin Y'sini sabitler.", [], |_, s, _| hareket_cevir(s, |n| n[3] = n[1])),
	arac!("Hareket", "\\move dikey", "Hareketin X'ini sabitler.", [], |_, s, _| hareket_cevir(s, |n| n[2] = n[0])),
	arac!("Hareket", "\\move ters", "Hareketi tersine çevirir.", [], |_, s, _| hareket_cevir(s, |n| { n.swap(0, 2); n.swap(1, 3); })),
	arac!("Hareket", "Hareketi eşle", "İlk satırın hareketini diğerlerine aynı uzaklıkla verir.", [], |b, s, _| {
		let n = move_al(&s.first().ok_or("Satır seçilmedi")?.metin).ok_or("İlk satırda \\move yok")?;
		her_biri(s, |i, s| {
			if i == 0 { return Ok(s.clone()); }
			let p = b.konum(s);
			let mut y = vec![p.0, p.1, p.0 + n[2] - n[0], p.1 + n[3] - n[1]];
			y.extend(&n[4..]);
			Ok(metinle(s, move_koy(&s.metin, &y)))
		})
	}),
	arac!("Hareket", "Klipten \\move", "Klibin iki noktası arasındaki kadar hareket verir.", [Acik("x", "X", true), Acik("y", "Y", true)], |b, s, d| her_biri(s, |_, s| {
		let n = iki_nokta(&s.metin)?;
		// Dört noktada iki kenarın ortaları kullanılır.
		let (a, z) = if n.len() >= 4 { (orta(n[0], n[1]), orta(n[2], n[3])) } else { (n[0], n[1]) };
		let p = b.konum(s);
		let fark = (if d.a("x") { z.0 - a.0 } else { 0.0 }, if d.a("y") { z.1 - a.1 } else { 0.0 });
		Ok(metinle(s, move_koy(&klipsiz(&s.metin), &[p.0, p.1, p.0 + fark.0, p.1 + fark.1])))
	})),
	arac!("Hareket", "\\move başını kaydır", "Hareketin başlangıç noktasını kaydırır.", [Sayi("x", "X", 0.0), Sayi("y", "Y", 0.0)], |_, s, d| hareket_cevir(s, |n| { n[0] += d.s("x"); n[1] += d.s("y"); })),
	arac!("Hareket", "Şu kadar hareket et", "Bulunduğu yerden verilen kadar hareket ettirir.", [Sayi("x", "X", 0.0), Sayi("y", "Y", 0.0), Acik("kare", "Videodaki karede bitsin", false)], |b, s, d| hareket_ver(b, s, d, false)),
	arac!("Hareket", "Şuraya hareket et", "Bulunduğu yerden verilen noktaya hareket ettirir.", [Sayi("x", "X", 0.0), Sayi("y", "Y", 0.0), Acik("kare", "Videodaki karede bitsin", false)], |b, s, d| hareket_ver(b, s, d, true)),
	arac!("Hareket", "Klibi de hareket ettir", "Dikdörtgen klibe \\move ile aynı hareketi \\t olarak ekler.", [], |_, s, _| her_biri(s, |_, s| {
		let n = move_al(&s.metin).ok_or("Satırda \\move yok")?;
		let ad = if al(&s.metin, "clip").is_some() { "clip" } else { "iclip" };
		let k = al(&s.metin, ad).and_then(|k| sayilar(&k)).filter(|k| k.len() == 4).ok_or("Dikdörtgen klip yok")?;
		let (x, y) = (n[2] - n[0], n[3] - n[1]);
		let zaman = if n.len() == 6 { format!("{},{},", sayi(n[4]), sayi(n[5])) } else { String::new() };
		let mut m = Metin::oku(&s.metin);
		m.birimler[0].koy(Etk::yeni("t", format!("({zaman}\\{ad}({}))", [k[0] + x, k[1] + y, k[2] + x, k[3] + y].map(sayi).join(","))));
		Ok(metinle(s, m.yaz()))
	})),
	arac!("Hareket", "Rasgele hareket", "Hareketin bitişini (ve istenirse başını) rasgele kaydırır.", [Sayi("uzaklik", "En çok uzaklık", 20.0), Acik("bas", "Başlangıcı da", false), Acik("x", "X", true), Acik("y", "Y", true)], |b, s, d| hareket_cevir(s, |n| {
		let u = d.s("uzaklik");
		for i in if d.a("bas") { 0..4 } else { 2..4 } { if d.a(if i % 2 == 0 { "x" } else { "y" }) { n[i] += b.arasi(-u, u); } }
	})),
	arac!("Hareket", "Zamanları sil", "\\move (ya da \\t) içindeki zamanları kaldırır.", [Acik("t", "\\move yerine \\t", false)], |_, s, d| zamanlari(s, d.a("t"), None)),
	arac!("Hareket", "Zamanları yaz", "\\move (ya da \\t) zamanlarını verir. Bitiş 0 ya da eksi ise satır sonundan sayılır.", [Sayi("t1", "Başlangıç (ms)", 0.0), Sayi("t2", "Bitiş (ms)", 0.0), Acik("t", "\\move yerine \\t", false)],
		|_, s, d| zamanlari(s, d.a("t"), Some((d.s("t1"), d.s("t2"))))),
	arac!("Hareket", "Zikzak", "Satırı iki nokta arasında gidip gelen parçalara böler.",
		[Sayi("x", "B noktası X uzaklığı", 50.0), Sayi("y", "B noktası Y uzaklığı", 0.0), Sayi("aralik", "Aralık (ms)", 500.0), Acik("b", "B'den başla", false)], zikzak),
	arac!("Hareket", "Karelere böl", "Satırı kare kare böler; hareket, dönüşüm ve belirmeler zamanıyla korunur.", [Sayi("kare", "Satır başına kare", 1.0)], |b, s, d| {
		s.iter().map(|s| hareket::karelere(b, s, d.n("kare").max(1)).map(|k| k.into_iter().map(|(s, _)| s).collect())).collect()
	}),
	arac!("Hareket", "Kareleri birleştir", "Arka arkaya gelen aynı metinli satırları tek satır yapar.", [Sayi("bosluk", "İzin verilen boşluk (ms)", 50.0)], |_, s, d| {
		let mut cikti: Vec<Vec<Satir>> = vec![Vec::new(); s.len()];
		let mut son: Option<usize> = None;
		for (i, satir) in s.iter().enumerate() {
			if let Some(eski) = son.map(|j| &mut cikti[j][0]) {
				if eski.metin == satir.metin && eski.stil == satir.stil && eski.katman == satir.katman && (satir.bas - eski.son).abs() as f64 <= d.s("bosluk") {
					eski.son = eski.son.max(satir.son);
					continue;
				}
			}
			cikti[i].push(satir.clone());
			son = Some(i);
		}
		Ok(cikti)
	}),

	// Relocator: biçim
	arac!("Hareket", "Sayıları yuvarla", "Konum, klip ve çizim sayılarını yuvarlar.", [Sec("adim", "Hassasiyet", YUVARLA), Acik("pos", "\\pos, \\move, \\org", true), Acik("klip", "Klip", true), Acik("cizim", "Çizim", true)], |_, s, d| {
		let kat = 10f64.powi(d.n("adim") as i32);
		let y = move |(a, b): Nokta| ((a * kat).round() / kat, (b * kat).round() / kat);
		her_biri(s, |_, s| {
			let mut metin = s.metin.clone();
			if d.a("pos") { metin = nokta_cevir(&metin, &["pos", "move", "org"], y); }
			if d.a("klip") { metin = nokta_cevir(&metin, &["clip"], y); }
			if d.a("cizim") { metin = cizimi_cevir(&metin, y).unwrap_or(metin); }
			Ok(metinle(s, metin))
		})
	}),
	arac!("Hareket", "Vektör klibi konumla taşı", "Klip ilk satırdaki yazıya göre çizilmiş sayılır; diğer satırlarda yazıyla birlikte kayar.", [], |b, s, _| {
		let ilk = b.konum(s.first().ok_or("Satır seçilmedi")?);
		her_biri(s, |_, s| { let p = b.konum(s); Ok(metinle(s, nokta_cevir(&s.metin, &["clip"], |k| (k.0 + p.0 - ilk.0, k.1 + p.1 - ilk.1)))) })
	}),
	arac!("Hareket", "\\org koy", "Dönüş merkezini verir.", [Sayi("x", "X", 0.0), Sayi("y", "Y", 0.0), Acik("goreli", "Konuma göre", true)], |b, s, d| her_biri(s, |_, s| {
		let p = if d.a("goreli") { b.konum(s) } else { (0.0, 0.0) };
		Ok(metinle(s, koy(&b.konumlu(s), "org", cift((p.0 + d.s("x"), p.1 + d.s("y"))))))
	})),
	arac!("Hareket", "Klipten \\org hesapla", "Dört noktalı klibin kenarlarını uzatıp kaçış noktalarından dönüş merkezi bulur.", [], |_, s, _| her_biri(s, |_, s| {
		let mut n = klip_noktalari(&s.metin)?;
		if n.len() < 4 { return Err("Dört noktalı klip gerekir".into()); }
		n.truncate(4);
		n.sort_by(|a, b| a.0.total_cmp(&b.0));
		let x = kesisim(n[0], n[1], n[2], n[3]).ok_or("Yan kenarlar paralel; kaçış noktası yok")?.0;
		n.sort_by(|a, b| a.1.total_cmp(&b.1));
		let y = kesisim(n[0], n[1], n[2], n[3]).ok_or("Üst ve alt kenar paralel; kaçış noktası yok")?.1;
		Ok(metinle(s, koy(&s.metin, "org", cift((x, y)))))
	})),
	arac!("Hareket", "180° döndür", "Seçilen eksenlerde yarım tur çevirir.", [Acik("frz", "Z", true), Acik("frx", "X", false), Acik("fry", "Y", false)], |b, s, d| aci_cevir(b, s, d, |a| if a > 0.0 { a - 180.0 } else { a + 180.0 })),
	arac!("Hareket", "Açıyı eksiyle yaz", "Açının eş değerini diğer işaretle yazar (350 → -10).", [Acik("frz", "Z", true), Acik("frx", "X", true), Acik("fry", "Y", true)], |b, s, d| aci_cevir(b, s, d, |a| if a > 0.0 { a - 360.0 } else if a < 0.0 { a + 360.0 } else { 0.0 })),
	arac!("Hareket", "Vektör klip → dikdörtgen", "Vektör klibi çevreleyen dikdörtgene çevirir.", [], |_, s, _| klip_bicimi(s, false)),
	arac!("Hareket", "Dikdörtgen klip → vektör", "Dikdörtgen klibi noktalı klibe çevirir.", [], |_, s, _| klip_bicimi(s, true)),
	arac!("Hareket", "Klip boyundan ölçek (kare kare)", "Klibin iki noktası arası ilk satıra göre ne kadar büyüdüyse ölçek de o kadar büyür.", [Acik("x", "\\fscx", true), Acik("y", "\\fscy", true)], |b, s, d| {
		let ilk = s.first().ok_or("Satır seçilmedi")?;
		let n0 = iki_nokta(&ilk.metin)?;
		let boy = |n: &[Nokta]| (n[1].0 - n[0].0).hypot(n[1].1 - n[0].1);
		let olcek = (b.sayi(ilk, "fscx"), b.sayi(ilk, "fscy"));
		if boy(&n0) == 0.0 { return Err("Klibin iki noktası üst üste".into()); }
		her_biri(s, |_, s| {
			let k = boy(&iki_nokta(&s.metin)?) / boy(&n0);
			let mut metin = klipsiz(&s.metin);
			if d.a("x") { metin = koy(&metin, "fscx", sayi(olcek.0 * k)); }
			if d.a("y") { metin = koy(&metin, "fscy", sayi(olcek.1 * k)); }
			Ok(metinle(s, metin))
		})
	}),
	arac!("Hareket", "Klibin ortasına koy", "Konumu klibin ortasına getirir, klibi siler.", [], |_, s, _| her_biri(s, |_, s| {
		let k = klip_kutusu(&s.metin).ok_or("Satırda \\clip yok")?;
		Ok(metinle(s, koy(&klipsiz(&s.metin), "pos", cift(((k[0] + k[2]) / 2.0, (k[1] + k[3]) / 2.0)))))
	})),
	arac!("Hareket", "Çizimi genişlet", "Çizimin noktalarını merkezden dışarı iter.", [Sayi("x", "X", 10.0), Sayi("y", "Y", 10.0)], |_, s, d| {
		let it = |v: f64, k: f64| if v > 0.0 { v + k } else if v < 0.0 { v - k } else { v };
		her_biri(s, |_, s| Ok(metinle(s, cizimi_cevir(&s.metin, |(x, y)| (it(x, d.s("x")), it(y, d.s("y"))))?)))
	}),
	arac!("Hareket", "Çizimi aynala", "Çizimi yatayda çevirir.", [], |_, s, _| her_biri(s, |_, s| Ok(metinle(s, cizimi_cevir(&s.metin, |(x, y)| (-x, y))?)))),
	arac!("Hareket", "Çizimi rasgele boz", "Çizimin her noktasını rasgele oynatır.", [Sayi("guc", "En çok sapma", 3.0)], |b, s, d| {
		let g = d.s("guc");
		her_biri(s, |_, s| Ok(metinle(s, cizimi_cevir(&s.metin, |(x, y)| (x + b.arasi(-g, g), y + b.arasi(-g, g)))?)))
	}),
	arac!("Hareket", "Etiketi rasgele değiştir", "Seçilen sayısal etiketlere rasgele fark ekler.", [EtiketSec("adlar", "Etiketler", "frz"), Sayi("guc", "En çok fark", 10.0), Acik("arti", "Artı yönde", true), Acik("eksi", "Eksi yönde", true)], |b, s, d| {
		let g = d.s("guc");
		her_biri(s, |_, s| {
			let mut metin = s.metin.clone();
			for ad in d.adlar("adlar") {
				let f = b.arasi(if d.a("eksi") { -g } else { 0.0 }, if d.a("arti") { g } else { 0.0 });
				metin = koy(&metin, ad, sayi(b.sayi(s, ad) + f));
			}
			Ok(metinle(s, metin))
		})
	}),
	arac!("Hareket", "Harfleri alt alta diz", "Her harften sonra \\N koyar.", [], |_, s, _| ayrac(s, false)),
	arac!("Hareket", "Kelimeleri alt alta diz", "Boşlukların yerine \\N koyar.", [], |_, s, _| ayrac(s, true)),

	// Significance
	arac!("Significance", "Numaralandır", "Satırlara sıra numarası yazar.", [Sec("alan", "Alan", &["Oyuncu", "Efekt", "Metnin başı", "Metnin sonu", "Katman"]), Sayi("bas", "İlk sayı", 1.0), Sayi("adim", "Adım", 1.0), Sayi("hane", "En az hane", 1.0),
		Yazi("on", "Önüne", ""), Yazi("arka", "Arkasına", "")], |_, s, d| her_biri(s, |i, s| {
			let v = d.s("bas") + d.s("adim") * i as f64;
			let no = format!("{}{:0>hane$}{}", d.y("on"), sayi(v), d.y("arka"), hane = d.n("hane"));
			let mut y = s.clone();
			match d.n("alan") {
				0 => y.oyuncu = no, 1 => y.etki = no,
				2 => { let mut m = Metin::oku(&s.metin); m.birimler[0].yazi.insert_str(0, &no); y.metin = m.yaz(); }
				3 => y.metin += &no,
				_ => y.katman = v as i32,
			}
			Ok(y)
		})),
	arac!("Significance", "Metni ters çevir", "Harflerin sırasını çevirir; satır başı etiketleri kalır.", [], |_, s, _| her_biri(s, |_, s| {
		let mut m = Metin::oku(&s.metin);
		let bas = std::mem::take(&mut m.birimler[0].bloklar);
		m.birimler.reverse();
		m.birimler[0].bloklar.splice(0..0, bas);
		Ok(metinle(s, m.yaz()))
	})),
	arac!("Significance", "Kelimeleri ters çevir", "Kelimelerin sırasını çevirir; satır başı etiketleri kalır.", [], |_, s, _| her_biri(s, |_, s| {
		let mut m = Metin::oku(&s.metin);
		let bas = Metin { birimler: vec![Birim { bloklar: std::mem::take(&mut m.birimler[0].bloklar), yazi: String::new() }] };
		let govde = m.yaz();
		Ok(metinle(s, bas.yaz() + &govde.split(' ').rev().collect::<Vec<_>>().join(" ")))
	})),
	arac!("Significance", "Dönüşümleri ters çevir", "\\t'deki değerle satır başındaki değeri yer değiştirir.", [], |b, s, _| her_biri(s, |_, s| {
		let (stil, mut m) = (b.stil(s), Metin::oku(&s.metin));
		let kaynak = m.clone();
		let mut yeni = Vec::new();
		for e in m.birimler[0].bloklar.iter_mut().flatten().filter(|e| e.ad == "t") {
			let Some((on, mut ic)) = donusum_coz(&e.deger) else { continue };
			for x in ic.iter_mut().filter(|x| !x.ad.is_empty()) { let eski = kaynak.durum(0, &x.ad, &stil); yeni.push(x.clone()); x.deger = eski; }
			e.deger = format!("({on}{})", blok_yaz(&ic));
		}
		if yeni.is_empty() { return Err("Satır başında \\t yok".into()); }
		for e in yeni { m.birimler[0].koy(e); }
		Ok(metinle(s, m.yaz()))
	})),
	arac!("Significance", "Sahte büyük harf", "Kelimelerin ilk harfini büyük gösterir, gerisini büyük harfe çevirip küçültür.", [Sayi("oran", "Küçük harf boyu (%)", 75.0)], |b, s, d| her_biri(s, |_, s| {
		let mut m = Metin::oku(&s.metin);
		let (buyuk, kucuk) = (b.sayi(s, "fs"), b.sayi(s, "fs") * d.s("oran") / 100.0);
		let mut onceki = None;
		for i in 0..m.birimler.len() {
			if m.birimler[i].bosluk() { continue; }
			let bas = i == 0 || m.birimler[i - 1].bosluk();
			if onceki != Some(bas) { m.birimler[i].koy(Etk::yeni("fs", sayi(if bas { buyuk } else { kucuk }))); onceki = Some(bas); }
			let y = m.birimler[i].yazi.to_uppercase();
			m.birimler[i].yazi = y;
		}
		Ok(metinle(s, m.yaz()))
	})),
	arac!("Significance", "Saydamlıkla harflere böl", "Her satır metnin tamamını taşır ama yalnız bir harfini gösterir; yazının dizilişi hiç değişmez.", [], |_, s, _| s.iter().map(|s| {
		let m = Metin::oku(&s.metin);
		let yerler: Vec<usize> = (0..m.birimler.len()).filter(|&i| !m.birimler[i].bosluk()).collect();
		if yerler.len() < 2 { return Ok(vec![s.clone()]); }
		let asil = m.al("alpha").unwrap_or("&H00&").to_string();
		Ok(yerler.iter().map(|&y| {
			let mut k = m.clone();
			if y > 0 { k.koy("alpha", "&HFF&"); }
			k.birimler[y].koy(Etk::yeni("alpha", asil.clone()));
			if y + 1 < k.birimler.len() { k.birimler[y + 1].koy(Etk::yeni("alpha", "&HFF&")); }
			metinle(s, k.yaz())
		}).collect())
	}).collect()),
	arac!("Significance", "Patlat", "Yazıyı harflere böler, her harf rasgele bir yöne gidip kaybolur.",
		[Sayi("x", "En çok X", 100.0), Sayi("y", "En çok Y", 100.0), Sayi("fad", "Kaybolma (ms, 0: satır boyu)", 0.0), Acik("ters", "Toplan (tersine)", false)], |b, s, d| {
		let mut sonuc = bol(b, s, 0.0, |_, _, _| true)?;
		for s in sonuc.iter_mut().flatten() {
			let (p, sure) = (b.konum(s), (s.son - s.bas) as f64);
			let h = (p.0 + b.arasi(-d.s("x"), d.s("x")), p.1 + b.arasi(-d.s("y"), d.s("y")));
			let fad = if d.s("fad") > 0.0 { d.s("fad").min(sure) } else { sure };
			let (n, f) = if d.a("ters") { ([h.0, h.1, p.0, p.1], (fad, 0.0)) } else { ([p.0, p.1, h.0, h.1], (0.0, fad)) };
			s.metin = koy(&sil(&move_koy(&s.metin, &n), &["fad", "fade"]), "fad", cift(f));
		}
		Ok(sonuc)
	}),
	arac!("Significance", "Rasgele süre/belirme", "Her satıra rasgele süre ya da kaybolma verir.", [Sayi("az", "En az (ms)", 200.0), Sayi("cok", "En çok (ms)", 1000.0), Acik("fad", "\\fad", true), Acik("giris", "Girişte", false), Acik("sure", "Satır süresi", false)], |b, s, d| her_biri(s, |_, s| {
		let v = b.arasi(d.s("az"), d.s("cok").max(d.s("az"))).round();
		let mut y = s.clone();
		if d.a("sure") { y.son = s.bas + v as i64; }
		if d.a("fad") { y.metin = koy(&sil(&s.metin, &["fad", "fade"]), "fad", cift(if d.a("giris") { (v, 0.0) } else { (0.0, v) })); }
		Ok(y)
	})),
	arac!("Significance", "Rasgele dönüşüm", "Her satıra seçilen etiketler için rasgele hedefli \\t ekler.", [EtiketSec("adlar", "Etiketler", "blur"), Sayi("az", "En az", 0.0), Sayi("cok", "En çok", 5.0)], |b, s, d| her_biri(s, |_, s| {
		let ic: String = d.adlar("adlar").iter().map(|ad| format!("\\{ad}{}", sayi(b.arasi(d.s("az"), d.s("cok"))))).collect();
		if ic.is_empty() { return Err("Etiket seçilmedi".into()); }
		let mut m = Metin::oku(&s.metin);
		m.birimler[0].koy(Etk::yeni("t", format!("({ic})")));
		Ok(metinle(s, m.yaz()))
	})),
	arac!("Significance", "Klibi çoğalt", "Vektör klibi ızgara biçiminde tekrarlar.", [Sayi("xadet", "Yatay adet", 2.0), Sayi("yadet", "Dikey adet", 2.0), Sayi("x", "Yatay aralık", 20.0), Sayi("y", "Dikey aralık", 20.0), Sayi("kayma", "Çift satırları kaydır", 0.0)], |_, s, d| her_biri(s, |_, s| {
		let n = klip_bicimi(std::slice::from_ref(s), true)?.remove(0).remove(0);
		let ad = if al(&n.metin, "clip").is_some() { "clip" } else { "iclip" };
		let deger = al(&n.metin, ad).ok_or("Satırda \\clip yok")?;
		let cizim = deger.trim_start_matches('(').trim_end_matches(')').to_string();
		if cizim.contains(',') { return Err("Ölçekli klip çoğaltılamaz; önce sayılarını yuvarla".into()); }
		if d.n("xadet") * d.n("yadet") > 2500 { return Err("2500 kopyadan çok olur".into()); }
		let mut parcalar = Vec::new();
		for j in 0..d.n("yadet").max(1) { for i in 0..d.n("xadet").max(1) {
			let k = (d.s("x") * i as f64 + if j % 2 == 1 { d.s("kayma") } else { 0.0 }, d.s("y") * j as f64);
			parcalar.push(cizim_donustur(&cizim, |p| (p.0 + k.0, p.1 + k.1)));
		} }
		Ok(metinle(s, koy(&n.metin, ad, format!("({})", parcalar.join(" ")))))
	})),
	arac!("Significance", "Klipten kenar boşluğu", "Klibin sol ve sağ kenarını satırın kenar boşluklarına yazar.", [], |b, s, _| her_biri(s, |_, s| {
		let k = klip_kutusu(&s.metin).ok_or("Satırda \\clip yok")?;
		let mut y = metinle(s, klipsiz(&s.metin));
		y.kenarlar[0] = k[0].round().max(0.0) as i32;
		y.kenarlar[1] = (b.boyut.0 - k[2]).round().max(0.0) as i32;
		Ok(y)
	})),
	arac!("Significance", "Çoğalt ve kaydır", "Satırın kopyalarını arka arkaya, verilen kadar kare arayla ekler.", [Sayi("adet", "Kopya sayısı", 1.0), Sayi("ms", "Kaydırma (ms, 0: satır süresi)", 0.0)], |_, s, d| {
		let mut cikti: Vec<Vec<Satir>> = s.iter().map(|s| vec![s.clone()]).collect();
		let sure = s.iter().map(|s| s.son).max().unwrap_or(0) - s.iter().map(|s| s.bas).min().unwrap_or(0);
		let adim = if d.s("ms") == 0.0 { sure } else { d.s("ms") as i64 };
		if d.n("adet") > 5000 { return Err("5000 kopyadan çok olur".into()); }
		if let Some(son) = cikti.last_mut() {
			for n in 1..=d.n("adet") as i64 { son.extend(s.iter().map(|s| Satir { bas: s.bas + adim * n, son: s.son + adim * n, ..s.clone() })); }
		}
		Ok(cikti)
	}),
	arac!("Significance", "İzi sürdür", "Kare kare izin son satırlarındaki gidişi (konum, ölçek, açı) sonraki satırlara taşır.", [Sayi("ornek", "İzli satır sayısı", 5.0)], |b, s, d| {
		let n = d.n("ornek").max(2);
		if s.len() <= n { return Err("Seçim, izli satırlardan sonra doldurulacak satırları da içermeli".into()); }
		let adim = |f: &dyn Fn(&Satir) -> f64| (f(&s[n - 1]) - f(&s[0])) / (n - 1) as f64;
		let (dx, dy) = (adim(&|s| b.konum(s).0), adim(&|s| b.konum(s).1));
		let digerleri: Vec<(&str, f64)> = ["fscx", "fscy", "frz"].map(|ad| (ad, adim(&|s| b.sayi(s, ad)))).into_iter().filter(|a| a.1 != 0.0).collect();
		let (son, p) = (&s[n - 1], b.konum(&s[n - 1]));
		her_biri(s, |i, s| {
			if i < n { return Ok(s.clone()); }
			let k = (i + 1 - n) as f64;
			let mut metin = koy(&sil(&s.metin, &["move"]), "pos", cift((p.0 + dx * k, p.1 + dy * k)));
			for (ad, f) in &digerleri { metin = koy(&metin, ad, sayi(b.sayi(son, ad) + f * k)); }
			Ok(metinle(s, metin))
		})
	}),
	arac!("Significance", "Kare hızını dönüştür", "Zamanları bir kare hızından diğerine çevirir.", [Sayi("eski", "Şimdiki hız", 25.0), Sayi("yeni", "Yeni hız", 23.976)], |_, s, d| {
		let (e, y) = (hiz(d.s("eski"))?, hiz(d.s("yeni"))?);
		her_biri(s, |_, s| { let mut s = s.clone(); crate::islemler::zamani_donustur(&mut s, &|ms| (ms as f64 * e / y).round() as i64); Ok(s) })
	}),
	arac!("Significance", "Süreyi kareyle ver", "Seçili satırları arka arkaya, verilen kare uzunluğunda dizer.", [Sayi("kare", "Satır başına kare", 1.0)], |b, s, d| {
		let (z, k) = (b.zaman()?, d.s("kare").max(1.0) as i64);
		let ilk = (z.kare)(s.first().map_or(0, |s| s.bas));
		her_biri(s, |i, s| { let a = ilk + k * i as i64; Ok(Satir { bas: (z.ms)(a), son: (z.ms)(a + k), ..s.clone() }) })
	}),
	arac!("Significance", "\\k → \\t\\alpha", "Karaoke hecelerini zamanında beliren saydamlığa çevirir.", [], |_, s, _| her_biri(s, |_, s| {
		let mut m = Metin::oku(&s.metin);
		let (mut yer, mut var) = (0.0, false);
		for birim in &mut m.birimler {
			let mut heceler = Vec::new();
			for blok in &mut birim.bloklar { blok.retain(|e| { let k = matches!(e.ad.as_str(), "k" | "K" | "kf" | "ko"); if k { heceler.push(e.deger.trim().parse::<f64>().unwrap_or(0.0)); } !k }); }
			for (n, sure) in heceler.iter().enumerate() {
				if n + 1 == heceler.len() {
					birim.koy(Etk::yeni("alpha", "&HFF&"));
					birim.koy(Etk::yeni("t", format!("({},{},\\alpha&H00&)", sayi(yer), sayi(yer + 1.0))));
				}
				yer += sure * 10.0;
				var = true;
			}
		}
		if !var { return Err("Satırda \\k yok".into()); }
		Ok(metinle(s, m.yaz()))
	})),
	arac!("Significance", "Yorumları görünür yap", "{…} içindeki etiketsiz yorumları metne çevirir.", [], |_, s, _| her_biri(s, |_, s| Ok(metinle(s, yorum_cevir(&s.metin, false))))),
	arac!("Significance", "Yorum ↔ görünen metin", "Görünen metni yoruma, yorumu görünen metne çevirir.", [], |_, s, _| her_biri(s, |_, s| Ok(metinle(s, yorum_cevir(&s.metin, true))))),
	arac!("Significance", "Metni alana kopyala", "Etiketsiz metni oyuncu ya da efekt alanına yazar.", [Sec("alan", "Alan", &["Efekt", "Oyuncu"])], |_, s, d| her_biri(s, |_, s| {
		let g = Metin::oku(&s.metin).gorunen();
		Ok(if d.n("alan") == 0 { Satir { etki: g, ..s.clone() } } else { Satir { oyuncu: g, ..s.clone() } })
	})),

	// ScriptCleanup
	arac!("Temizlik", "Satırları temizle", "Seçilen temizlikleri bütün seçili satırlarda yapar.",
		[Acik("yorum", "Yorumları {…} sil", false), Acik("ts", "Yalnız {TS …} zaman notlarını sil", false), Acik("oyuncu", "Oyuncu alanını boşalt", false), Acik("efekt", "Efekt alanını boşalt", false),
			Acik("etiket", "Etiketleri toparla (yinelenen, boş, gereksiz)", true), Acik("bicim", "Bozuk renk/saydamlık yazımını düzelt", true), Acik("bosluk", "Fazla boşlukları sil", true),
			Acik("sirasiz", "Satır sonlarını (\\N) boşluk yap", false), Acik("hbosluk", "\\h → boşluk", false), Acik("butun", "Bütün etiketleri sil", false), Acik("ic", "Satır içi etiketleri sil", false),
			Acik("bossatir", "Boş satırları sil", false), Acik("yorumsatir", "Yorum satırlarını sil", false), Acik("ara", "Bir karelik boşluk/çakışmaları kapat", false), Acik("katman", "Diyalog katmanını 5 yükselt", false)], temizle),
	arac!("Temizlik", "Etiket sil", "Seçilen etiketleri seçilen yerlerden siler.",
		[EtiketSec("adlar", "Etiketler", ""), Acik("bas", "Satır başından", true), Acik("ic", "Satır içinden", true), Acik("yalnizt", "Yalnız \\t içinden", false), Acik("ters", "Seçilenler dışındakileri sil", false)], etiketleri_sil),
];

fn hiz(v: f64) -> Result<f64, String> {
	// 23.976 gibi yuvarlak yazılmış NTSC hızları kesirli değerine çekilir.
	for n in [24.0, 30.0, 60.0] { if (v - n / 1.001).abs() < 0.005 { return Ok(n / 1.001); } }
	if v > 0.0 { Ok(v) } else { Err("Kare hızı sıfırdan büyük olmalı".into()) }
}

fn nokta(metin: &str, ad: &str) -> Option<Nokta> { al(metin, ad).and_then(|d| sayilar(&d)).filter(|n| n.len() >= 2).map(|n| (n[0], n[1])) }
fn orta(a: Nokta, b: Nokta) -> Nokta { ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0) }
fn klipsiz(metin: &str) -> String { sil(metin, &["clip", "iclip"]) }
fn klip_ilk(metin: &str) -> Result<Nokta, String> { klip_noktalari(metin)?.first().copied().ok_or_else(|| "Klip boş".into()) }
fn iki_nokta(metin: &str) -> Result<Vec<Nokta>, String> { klip_noktalari(metin).and_then(|n| if n.len() < 2 { Err("Klipte en az iki nokta gerekir".into()) } else { Ok(n) }) }

/// ASS açısıyla (saat yönünün tersi) döndürür.
pub(super) fn dondur(p: Nokta, merkez: Nokta, derece: f64) -> Nokta {
	let (s, c) = derece.to_radians().sin_cos();
	let (x, y) = (p.0 - merkez.0, p.1 - merkez.1);
	(merkez.0 + x * c + y * s, merkez.1 - x * s + y * c)
}

fn kesisim(a: Nokta, b: Nokta, c: Nokta, d: Nokta) -> Option<Nokta> {
	let (r, s) = ((b.0 - a.0, b.1 - a.1), (d.0 - c.0, d.1 - c.1));
	let payda = r.0 * s.1 - r.1 * s.0;
	let t = ((c.0 - a.0) * s.1 - (c.1 - a.1) * s.0) / payda;
	(payda.abs() > 1e-9).then(|| (a.0 + r.0 * t, a.1 + r.1 * t))
}

fn move_al(metin: &str) -> Option<Vec<f64>> { al(metin, "move").and_then(|d| sayilar(&d)).filter(|n| n.len() == 4 || n.len() == 6) }

fn move_koy(metin: &str, n: &[f64]) -> String {
	koy(&sil(metin, &["pos", "move"]), "move", format!("({})", n.iter().map(|v| sayi(*v)).collect::<Vec<_>>().join(",")))
}

fn cizimi_cevir(metin: &str, f: impl FnMut(Nokta) -> Nokta) -> Result<String, String> {
	let (aralik, _) = crate::ass_tags::cizim_bul(metin).ok_or("Satırda çizim yok")?;
	Ok(format!("{}{}{}", &metin[..aralik.start], cizim_donustur(&metin[aralik.clone()], f), &metin[aralik.end..]))
}

fn kopyala(_: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	if satirlar.len() < 2 { return Err("En az iki satır seç".into()); }
	let (ilk, m0) = (&satirlar[0], Metin::oku(&satirlar[0].metin));
	her_biri(satirlar, |i, s| {
		if i == 0 { return Ok(s.clone()); }
		let (mut y, mut m) = (s.clone(), Metin::oku(&s.metin));
		if d.a("metin") {
			let bas = std::mem::take(&mut m.birimler[0].bloklar);
			m = m0.clone();
			m.birimler[0].bloklar = bas;
		}
		for ad in d.adlar("adlar") {
			let Some(deger) = m0.al(ad) else { continue };
			match ad { "pos" => m.bas_sil(&["move"]), "move" => m.bas_sil(&["pos"]), "clip" => m.bas_sil(&["iclip"]), "iclip" => m.bas_sil(&["clip"]), _ => {} }
			m.koy(ad, deger);
		}
		y.metin = m.yaz();
		if d.a("bas") { y.bas = ilk.bas; }
		if d.a("son") { y.son = ilk.son; }
		if d.a("stil") { y.stil = ilk.stil.clone(); }
		if d.a("oyuncu") { y.oyuncu = ilk.oyuncu.clone(); }
		if d.a("etki") { y.etki = ilk.etki.clone(); }
		if d.a("katman") { y.katman = ilk.katman; }
		Ok(y)
	})
}

/// Satırı parçalara böler; her parça yazıdaki yerinde kalır. `sinir(m, i, …)`
/// `i`. birimden önce bölünsün mü der. Harf yerlerini libass'ın kendisi ölçer:
/// saydam yazının arkasına konan kare, o noktadaki kalemin yerini gösterir.
fn bol(b: &Baglam, satirlar: &[Satir], aralik: f64, sinir: impl Fn(&Metin, usize, usize) -> bool) -> Sonuc {
	satirlar.iter().enumerate().map(|(sira, s)| {
		let m = Metin::oku(&b.konumlu(s));
		if m.cizim_mi() || m.birimler.iter().filter(|b| !b.bosluk()).count() < 2 { return Ok(vec![s.clone()]); }
		// Etiketler birikerek ilerler; her parça kendi başında geçerli olanların hepsini taşır.
		let (mut parcalar, mut biriken): (Vec<(usize, usize, Vec<Etk>)>, Vec<Etk>) = (Vec::new(), Vec::new());
		for (i, birim) in m.birimler.iter().enumerate() {
			biriken.extend(birim.etiketler().cloned());
			tekillestir(&mut biriken);
			let yeni = parcalar.is_empty() || m.birimler[i - 1].satir_sonu() || sinir(&m, i, sira);
			if yeni { parcalar.push((i, i + 1, biriken.clone())); } else { parcalar.last_mut().unwrap().1 = i + 1; }
		}
		// Uçlardaki boşluklar ve satır sonları parçaya girmez.
		for (bas, son, etk) in &mut parcalar {
			while son > bas && m.birimler[*son - 1].bosluk() { *son -= 1; }
			while bas < son && m.birimler[*bas].bosluk() { *bas += 1; }
			if *bas < *son { for e in m.birimler[*bas].etiketler() { if !etk.contains(e) { etk.push(e.clone()); } } tekillestir(etk); }
		}
		parcalar.retain(|p| p.0 < p.1);
		if parcalar.len() < 2 { return Ok(vec![s.clone()]); }

		// Kalemin x'i, satır üstü ve taban çizgisi (karenin altı tabana oturur).
		let olcu = |birimler: &[Birim], ek: &str| -> Result<[f64; 3], String> {
			let mut k = Metin { birimler: birimler.to_vec() };
			k.ele(|ad| !matches!(ad, "pos" | "move" | "org" | "an" | "a" | "q" | "clip" | "iclip" | "fad" | "fade" | "alpha" | "1a" | "2a" | "3a" | "4a" | "t" | "frx" | "fry" | "frz"
				| "fax" | "fay" | "bord" | "xbord" | "ybord" | "shad" | "xshad" | "yshad" | "blur" | "be" | "k" | "K" | "kf" | "ko"));
			let metin = format!(r"{{\an7\pos(20,20)\q2\bord0\shad0\frz0\alpha&HFF&}}{}{ek}{{\alpha&H00&\p1}}m 0 0 l 8 0 8 8 0 8", k.yaz());
			(b.ciz)(sira, &metin).map(|k| [k[0] - 20.0, k[1] - 20.0, k[3] - 20.0]).ok_or_else(|| format!("Seçimin {}. satırı ölçülemedi; ekrana sığmıyor olabilir", sira + 1))
		};
		let (stil, hiza, p) = (b.stil(s), b.hiza(s) - 1, b.konum(s));
		let satir_no = |i: usize| m.birimler[..i].iter().filter(|b| b.satir_sonu()).count();
		let sonlar: Vec<usize> = m.birimler.iter().enumerate().filter(|(_, b)| b.satir_sonu()).map(|(i, _)| i).chain([m.birimler.len()]).collect();
		// Her satırın üstü, sonda bütün yazının altı.
		let mut ustler = vec![0.0];
		for &i in &sonlar { ustler.push(olcu(&m.birimler[..i], "\\N")?[1]); }
		let yukseklik = ustler[sonlar.len()];
		// Yazı boyu satır içinde değişiyorsa her parça tabana göre hizalanır.
		let karisik = m.birimler[1..].iter().flat_map(Birim::etiketler).any(|e| matches!(e.ad.as_str(), "fs" | "fn" | "fscy" | "b" | "i" | "r"));
		let genislik: Vec<f64> = sonlar.iter().map(|&i| olcu(&m.birimler[..i], "").map(|n| n[0])).collect::<Result<_, _>>()?;
		let doner = ["frz", "frx", "fry"].iter().any(|ad| m.birimler.iter().flat_map(Birim::etiketler).any(|e| e.mi(ad))) || stil.olcek[3] != 0.0;
		let aci = b.sayi(s, "frz");
		let hareket = move_al(&m.yaz());
		let adet = parcalar.len();
		parcalar.into_iter().enumerate().map(|(n, (bas, son, etk))| {
			let r = satir_no(bas);
			let (x0, x1) = (olcu(&m.birimler[..bas], "")?[0], olcu(&m.birimler[..son], "")?[0]);
			let sol = match hiza % 3 { 0 => 0.0, 1 => -genislik[r] / 2.0, _ => -genislik[r] };
			let x = sol + match hiza % 3 { 0 => x0, 1 => (x0 + x1) / 2.0, _ => x1 } + aralik * (n as f64 - match hiza % 3 { 0 => 0.0, 1 => (adet - 1) as f64 / 2.0, _ => (adet - 1) as f64 });
			let mut k = Metin { birimler: m.birimler[bas..son].to_vec() };
			k.birimler[0].bloklar = vec![etk];
			let (ust, boy) = if karisik {
				let satirda = olcu(&m.birimler[..sonlar[r]], "")?[2];
				(satirda - olcu(&k.birimler, "")?[2], olcu(&k.birimler, "\\N")?[1])
			} else { (ustler[r], ustler[r + 1] - ustler[r]) };
			let y = match hiza / 3 { 0 => ust + boy - yukseklik, 1 => ust + (boy - yukseklik) / 2.0, _ => ust };
			if let Some(h) = &hareket {
				// \move ile \org birlikte kaymaz; dönüş kaymanın kendisine uygulanır.
				let f = dondur((x, y), (0.0, 0.0), aci);
				k.koy("move", format!("({})", h.iter().enumerate().map(|(i, v)| sayi(match i { 0 | 2 => v + f.0, 1 | 3 => v + f.1, _ => *v })).collect::<Vec<_>>().join(",")));
			} else {
				k.koy("pos", cift((p.0 + x, p.1 + y)));
				if doner && k.al("org").is_none() { k.koy("org", cift(p)); }
			}
			Ok(metinle(s, k.yaz()))
		}).collect()
	}).collect()
}

fn golge(b: &Baglam, s: &Satir) -> Nokta {
	let ortak = b.sayi(s, "shad");
	let eksen = |ad: &str| if al(&s.metin, ad).is_some() { b.sayi(s, ad) } else { ortak };
	(eksen("xshad"), eksen("yshad"))
}

fn golge_3b(b: &Baglam, satirlar: &[Satir], _: &Degerler) -> Sonuc {
	satirlar.iter().map(|s| {
		let (x, y) = golge(b, s);
		let adet = x.abs().max(y.abs()).floor() as i32;
		if adet < 1 { return Err("Gölge en az 1 olmalı".into()); }
		let temel = sil(&s.metin, &["shad"]);
		Ok((1..=adet).rev().map(|n| {
			let f = f64::from(n) / f64::from(adet);
			let mut metin = koy(&koy(&temel, "xshad", sayi(x * f)), "yshad", sayi(y * f));
			// Alt katmanlarda yalnız gölge görünür. &HFE&: tam saydam dolguda gölge de çizilmez.
			if n > 1 { metin = koy(&koy(&metin, "3a", "&HFF&"), "1a", "&HFE&"); }
			Satir { katman: s.katman + adet - n, ..metinle(s, metin) }
		}).collect())
	}).collect()
}

fn hizala(b: &Baglam, satirlar: &[Satir], d: &Degerler, yatay: bool) -> Sonuc {
	let ilk = b.konum(satirlar.first().ok_or("Satır seçilmedi")?);
	let deger = if !d.a("ilk") { d.s("deger") } else if yatay { ilk.0 } else { ilk.1 };
	her_biri(satirlar, |_, s| {
		let p = b.konum(s);
		let (x, y) = if yatay { (deger - p.0, 0.0) } else { (0.0, deger - p.1) };
		Ok(metinle(s, nokta_cevir(&b.konumlu(s), &["pos", "move"], |n| (n.0 + x, n.1 + y))))
	})
}

fn klip_izle(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let z = b.zaman()?;
	satirlar.iter().map(|s| {
		let n = iki_nokta(&s.metin)?;
		let kaynak = if d.a("ilk") { n[0] } else { n[n.len() - 1] };
		let (metin, bas, k) = (klipsiz(&b.konumlu(s)), (z.kare)(s.bas), d.s("kare").max(1.0) as i64);
		let adet = n.len();
		Ok(n.iter().enumerate().map(|(i, p)| {
			let f = (if d.a("x") { p.0 - kaynak.0 } else { 0.0 }, if d.a("y") { p.1 - kaynak.1 } else { 0.0 });
			let ilk = bas + k * i as i64;
			let son = if i + 1 == adet { s.son.max((z.ms)(ilk + 1)) } else { (z.ms)(ilk + k) };
			Satir { bas: (z.ms)(ilk), son, ..metinle(s, nokta_cevir(&metin, &["pos", "move"], |q| (q.0 + f.0, q.1 + f.1))) }
		}).collect())
	}).collect()
}

fn ayna(b: &Baglam, satirlar: &[Satir], d: &Degerler, yatay: bool) -> Sonuc {
	let eksen = if d.s("eksen") != 0.0 { d.s("eksen") } else if yatay { b.boyut.0 / 2.0 } else { b.boyut.1 / 2.0 };
	satirlar.iter().map(|s| {
		let h = b.hiza(s) - 1;
		let yeni = if yatay { h / 3 * 3 + 2 - h % 3 } else { (2 - h / 3) * 3 + h % 3 } + 1;
		let mut metin = nokta_cevir(&b.konumlu(s), &["pos", "move", "org", "clip"], |(x, y)| if yatay { (2.0 * eksen - x, y) } else { (x, 2.0 * eksen - y) });
		metin = koy(&metin, "an", yeni.to_string());
		if d.a("dondur") {
			let ad = if yatay { "fry" } else { "frx" };
			let a = b.sayi(s, ad);
			metin = koy(&metin, ad, sayi(if a > 0.0 { a - 180.0 } else { a + 180.0 }));
		}
		let yeni = metinle(s, metin);
		Ok(if d.a("tut") { vec![s.clone(), yeni] } else { vec![yeni] })
	}).collect()
}

fn titret(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let mut gecmis: BTreeMap<i64, [f64; 5]> = BTreeMap::new();
	let mut onceki: Option<[f64; 5]> = None;
	her_biri(satirlar, |_, s| {
		let v = match gecmis.get(&s.bas).filter(|_| d.a("katman")) {
			Some(v) => *v,
			None => {
				let mut v = ["x", "y", "aci", "olcek", "olcek"].map(|ad| b.arasi(-1.0, 1.0) * d.s(ad));
				if let Some(o) = onceki.filter(|_| d.a("yumusak")) { for i in 0..5 { v[i] = (v[i] + 3.0 * o[i]) / 4.0; } }
				gecmis.insert(s.bas, v);
				onceki = Some(v);
				v
			}
		};
		let mut metin = nokta_cevir(&b.konumlu(s), &["pos", "move"], |p| (p.0 + v[0], p.1 + v[1]));
		if v[2] != 0.0 { metin = koy(&metin, "frz", sayi(b.sayi(s, "frz") + v[2])); }
		if d.s("olcek") != 0.0 { metin = koy(&koy(&metin, "fscx", sayi(b.sayi(s, "fscx") + v[3])), "fscy", sayi(b.sayi(s, "fscy") + v[4])); }
		Ok(metinle(s, metin))
	})
}

fn iz_duzelt(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	if satirlar.len() < 3 { return Err("En az üç satır seç".into()); }
	let iz: Vec<Nokta> = satirlar.iter().map(|s| b.konum(s)).collect();
	let (son, guc) = (iz.len() - 1, (d.s("guc") / 100.0).clamp(0.0, 1.0));
	her_biri(satirlar, |i, s| {
		if i == 0 || i == son { return Ok(s.clone()); }
		let hedef = if guc > 0.0 {
			let o = orta(iz[i - 1], iz[i + 1]);
			(iz[i].0 + (o.0 - iz[i].0) * guc, iz[i].1 + (o.1 - iz[i].1) * guc)
		} else {
			let t = (i as f64 / son as f64).powf(d.s("ivme").max(0.01));
			(iz[0].0 + (iz[son].0 - iz[0].0) * t, iz[0].1 + (iz[son].1 - iz[0].1) * t)
		};
		Ok(metinle(s, koy(&sil(&s.metin, &["move"]), "pos", cift((if d.a("x") { hedef.0 } else { iz[i].0 }, if d.a("y") { hedef.1 } else { iz[i].1 })))))
	})
}

fn salinim(b: &Baglam, satirlar: &[Satir], d: &Degerler, yumusak: bool) -> Sonuc {
	let (yon, ivme) = (d.s("kare").round().max(1.0) as i64, d.s("ivme").max(0.01));
	satirlar.iter().map(|s| {
		let p = b.konum(s);
		Ok(hareket::karelere(b, &Satir { metin: b.konumlu(s), ..s.clone() }, 1)?.into_iter().map(|(k, i)| {
			let f = (i as i64) % (2 * yon);
			let t = (if f > yon { 2 * yon - f } else { f }) as f64 / yon as f64;
			let t = if !yumusak { t.powf(ivme) } else if t < 0.5 { (2.0 * t).powf(ivme) / 2.0 } else { 1.0 - (2.0 - 2.0 * t).powf(ivme) / 2.0 };
			metinle(&k, koy(&k.metin, "pos", cift((p.0 + d.s("x") * t, p.1 + d.s("y") * t))))
		}).collect())
	}).collect()
}

fn golge_katmani(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	satirlar.iter().map(|s| {
		let (x, y) = if d.s("x") != 0.0 || d.s("y") != 0.0 { (d.s("x"), d.s("y")) } else { golge(b, s) };
		if x == 0.0 && y == 0.0 { return Err("Gölge yok".into()); }
		let (stil, m) = (b.stil(s), Metin::oku(&b.konumlu(s)));
		let (renk, alfa) = (m.durum(0, "4c", &stil), m.durum(0, "4a", &stil));
		let ust = koy(&sil(&m.yaz(), &["xshad", "yshad", "shad"]), "shad", "0");
		let mut alt = sil(&nokta_cevir(&ust, &["pos", "move"], |p| (p.0 + x, p.1 + y)), &["c", "3c", "4c", "1a", "3a", "4a", "alpha"]);
		for (ad, deger) in [("c", &renk), ("3c", &renk), ("1a", &alfa), ("3a", &alfa)] { alt = koy(&alt, ad, deger.as_str()); }
		Ok(vec![metinle(s, alt), Satir { katman: s.katman + 1, ..metinle(s, ust) }])
	}).collect()
}

fn cogalt(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let adet = d.n("adet").max(1);
	if adet > 5000 { return Err("5000 kopyadan çok olur".into()); }
	satirlar.iter().map(|s| {
		let mut metin = b.konumlu(s);
		let (mut x, mut y) = (d.s("x"), d.s("y"));
		if d.a("move") {
			let n = move_al(&metin).ok_or("Satırda \\move yok")?;
			(x, y) = (n[2] - n[0], n[3] - n[1]);
			metin = koy(&sil(&metin, &["move"]), "pos", cift((n[0], n[1])));
		}
		Ok((0..=adet).map(|i| {
			let t = i as f64 / adet as f64;
			let f = (x * t.powf(d.s("xivme").max(0.01)), y * t.powf(d.s("yivme").max(0.01)));
			let g = (d.s("gecikme") * i as f64) as i64;
			let bas = s.bas + g;
			Satir { bas, son: if d.a("son") { s.son.max(bas + 10) } else { s.son + g }, ..metinle(s, nokta_cevir(&metin, &["pos", "move"], |p| (p.0 + f.0, p.1 + f.1))) }
		}).collect())
	}).collect()
}

fn donustur_tasi(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	if satirlar.is_empty() || satirlar.len() % 2 != 0 { return Err("Satırları ikişer ikişer seç: başlangıç, bitiş".into()); }
	let mut cikti = Vec::new();
	for cift_ in satirlar.chunks(2) {
		let (a, z) = (&cift_[0], &cift_[1]);
		let (pa, pz, stil) = (b.konum(a), b.konum(z), b.stil(a));
		let (mut m, mz) = (Metin::oku(&b.konumlu(a)), Metin::oku(&z.metin));
		let zaman = if d.a("zaman") { format!("0,{},", a.son - a.bas) } else { String::new() };
		let mut ic = String::new();
		for ad in ["fs", "fsp", "fscx", "fscy", "blur", "be", "bord", "shad", "xshad", "yshad", "fax", "fay", "c", "2c", "3c", "4c", "1a", "2a", "3a", "4a", "alpha", "frz", "frx", "fry"] {
			let Some(hedef) = mz.al(ad) else { continue };
			let simdi = m.durum(0, ad, &stil);
			let hedef = match (simdi.parse::<f64>(), hedef.parse::<f64>()) { (Ok(x), Ok(y)) if d.a("kisa") && ad.starts_with("fr") => sayi(kisa_yon(x, y)), _ => hedef.to_string() };
			if simdi != hedef { ic += &format!("\\{ad}{hedef}"); }
		}
		if pa != pz {
			m.bas_sil(&["pos", "move"]);
			let t = if d.a("zaman") { format!(",0,{}", a.son - a.bas) } else { String::new() };
			m.koy("move", format!("({},{},{},{}{t})", sayi(pa.0), sayi(pa.1), sayi(pz.0), sayi(pz.1)));
		}
		if !ic.is_empty() { m.birimler[0].koy(Etk::yeni("t", format!("({zaman}{ic})"))); }
		cikti.push(vec![metinle(a, m.yaz())]);
		cikti.push(if d.a("tut") { vec![z.clone()] } else { Vec::new() });
	}
	Ok(cikti)
}

fn hareket_cevir(satirlar: &[Satir], f: impl Fn(&mut Vec<f64>)) -> Sonuc {
	her_biri(satirlar, |_, s| { let mut n = move_al(&s.metin).ok_or("Satırda \\move yok")?; f(&mut n); Ok(metinle(s, move_koy(&s.metin, &n))) })
}

fn hareket_ver(b: &Baglam, satirlar: &[Satir], d: &Degerler, mutlak: bool) -> Sonuc {
	her_biri(satirlar, |_, s| {
		let p = b.konum(s);
		let (mut hedef, mut zaman) = ((p.0, p.1), Vec::new());
		if let Some(n) = move_al(&s.metin) { hedef = (n[2], n[3]); zaman = n[4..].to_vec(); }
		let hedef = if mutlak { (d.s("x"), d.s("y")) } else { (hedef.0 + d.s("x"), hedef.1 + d.s("y")) };
		if d.a("kare") {
			let t = b.zaman()?.simdi - s.bas;
			if t <= 0 || s.bas + t > s.son { return Err("Videodaki kare satırın dışında".into()); }
			zaman = vec![zaman.first().copied().unwrap_or(0.0), t as f64];
		}
		Ok(metinle(s, move_koy(&s.metin, &[&[p.0, p.1, hedef.0, hedef.1], zaman.as_slice()].concat())))
	})
}

fn zamanlari(satirlar: &[Satir], donusum: bool, yeni: Option<(f64, f64)>) -> Sonuc {
	her_biri(satirlar, |_, s| {
		let sure = (s.son - s.bas) as f64;
		let yeni = yeni.map(|(a, z)| (if a < 0.0 { sure + a } else { a }, if z <= 0.0 { sure + z } else { z }));
		if !donusum {
			return hareket_cevir(std::slice::from_ref(s), |n| { n.truncate(4); if let Some((a, z)) = yeni { n.extend([a, z]); } }).map(|mut v| v.remove(0).remove(0));
		}
		Ok(metinle(s, her_etiket(&s.metin, |e| {
			if e.ad != "t" { return; }
			let Some((on, ic)) = donusum_coz(&e.deger) else { return };
			let n: Vec<&str> = on.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
			let ivme = if n.len() % 2 == 1 { format!("{},", n[n.len() - 1]) } else { String::new() };
			let zaman = yeni.map_or(String::new(), |(a, z)| format!("{},{},", sayi(a), sayi(z)));
			e.deger = format!("({zaman}{ivme}{})", blok_yaz(&ic));
		})))
	})
}

fn zikzak(b: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let aralik = d.s("aralik").max(10.0) as i64;
	satirlar.iter().map(|s| {
		if s.son - s.bas <= aralik { return Err("Satır verilen aralıktan uzun olmalı".into()); }
		let a = b.konum(s);
		let z = (a.0 + d.s("x"), a.1 + d.s("y"));
		let adet = (s.son - s.bas + aralik - 1) / aralik;
		Ok((0..adet).map(|i| {
			let (p, q) = if (i % 2 == 1) != d.a("b") { (z, a) } else { (a, z) };
			let bas = s.bas + i * aralik;
			Satir { bas, son: (bas + aralik).min(s.son), ..metinle(s, move_koy(&s.metin, &[p.0, p.1, q.0, q.1, 0.0, aralik as f64])) }
		}).collect())
	}).collect()
}

fn aci_cevir(b: &Baglam, satirlar: &[Satir], d: &Degerler, f: impl Fn(f64) -> f64) -> Sonuc {
	her_biri(satirlar, |_, s| {
		let mut metin = s.metin.clone();
		for ad in ["frz", "frx", "fry"] {
			if !d.a(ad) { continue; }
			let (eski, yeni) = (b.sayi(s, ad), f(b.sayi(s, ad)));
			if eski != yeni { metin = koy(&metin, ad, sayi(yeni)); }
		}
		Ok(metinle(s, metin))
	})
}

fn klip_bicimi(satirlar: &[Satir], vektor: bool) -> Sonuc {
	her_biri(satirlar, |_, s| {
		if al(&s.metin, "clip").is_none() && al(&s.metin, "iclip").is_none() { return Err("Satırda \\clip yok".into()); }
		Ok(metinle(s, her_etiket(&s.metin, |e| {
			if e.ad != "clip" && e.ad != "iclip" { return; }
			let dikdortgen = sayilar(&e.deger).filter(|n| n.len() == 4);
			if let (true, Some(n)) = (vektor, &dikdortgen) {
				let [a, b, c, d] = [n[0], n[1], n[2], n[3]].map(sayi);
				e.deger = format!("(m {a} {b} l {c} {b} {c} {d} {a} {d})");
			} else if !vektor && dikdortgen.is_none() {
				if let Some(k) = klip_kutusu(&format!("{{\\clip{}}}", e.deger)) { e.deger = format!("({})", k.map(sayi).join(",")); }
			}
		})))
	})
}

fn ayrac(satirlar: &[Satir], kelime: bool) -> Sonuc {
	her_biri(satirlar, |_, s| {
		let mut m = Metin::oku(&s.metin);
		if m.cizim_mi() { return Err("Çizim satırı bölünmez".into()); }
		if kelime {
			for b in m.birimler.iter_mut().filter(|b| b.yazi == " ") { b.yazi = "\\N".into(); }
		} else {
			m.birimler.retain(|b| !b.satir_sonu());
			let son = m.birimler.iter().rposition(|b| !b.yazi.is_empty()).unwrap_or(0);
			for b in &mut m.birimler[..son] { b.yazi += "\\N"; }
		}
		Ok(metinle(s, m.yaz()))
	})
}

fn yorum_cevir(metin: &str, karsilikli: bool) -> String {
	let (mut cikti, mut acik) = (String::new(), String::new());
	let bosalt = |cikti: &mut String, acik: &mut String| {
		if !acik.is_empty() { *cikti += &if karsilikli { format!("{{{acik}}}") } else { acik.clone() }; acik.clear(); }
	};
	for b in Metin::oku(metin).birimler {
		for blok in b.bloklar {
			bosalt(&mut cikti, &mut acik);
			let ham = blok_yaz(&blok);
			// "\N" içeren yorum da yorumdur; gerçek etiket yoksa metne döner.
			cikti += &if blok.iter().all(|e| e.ad.is_empty() || e.ad.starts_with('N')) { ham } else { format!("{{{ham}}}") };
		}
		acik += &b.yazi;
	}
	bosalt(&mut cikti, &mut acik);
	cikti
}

/// Bir bloğun eksik ya da fazla yazılmış renk ve saydamlıklarını düzeltir.
fn bicim_duzelt(metin: &str) -> String {
	her_etiket(metin, |e| {
		let hane = match kok(&e.ad) { "c" | "2c" | "3c" | "4c" => 6, "alpha" | "1a" | "2a" | "3a" | "4a" => 2, _ => return };
		let ham: String = e.deger.trim().chars().filter(|c| !matches!(c, '&' | 'H' | 'h')).collect();
		if ham.is_empty() || !ham.chars().all(|c| c.is_ascii_hexdigit()) { return; }
		let duz = format!("{ham:0>hane$}");
		// Sekiz haneli renkte baştaki iki hane saydamlıktır; \alpha'da fazlalık sondadır.
		let duz = if hane == 6 { &duz[duz.len() - 6..] } else { &duz[..2] };
		e.deger = format!("&H{}&", duz.to_uppercase());
	})
}

fn etiketleri_toparla(metin: &str) -> String {
	let mut m = Metin::oku(metin);
	let son = m.birimler.len() - 1;
	for (i, birim) in m.birimler.iter_mut().enumerate() {
		let mut bloklar: Vec<Vec<Etk>> = Vec::new();
		for blok in std::mem::take(&mut birim.bloklar) {
			match bloklar.last_mut() { Some(o) if etiketli(o) && etiketli(&blok) => o.extend(blok), _ => bloklar.push(blok) }
		}
		for blok in bloklar.iter_mut().filter(|b| etiketli(b)) {
			// \r'den önceki etiketlerin etkisi kalmaz (konum türleri dışında).
			if let Some(r) = blok.iter().rposition(|e| e.ad == "r") { let mut n = 0; blok.retain(|e| { n += 1; n > r || ilk_gecerli(&e.ad) || matches!(e.ad.as_str(), "clip" | "iclip") }); }
			blok.retain(|e| !(e.deger == "()" || (e.ad == "fad" && sayilar(&e.deger).is_some_and(|n| n.iter().all(|v| *v == 0.0)))
				|| (e.ad == "t" && donusum_coz(&e.deger).is_some_and(|(_, ic)| !etiketli(&ic)))));
			for e in blok.iter_mut().filter(|e| e.ad != "fn" && e.ad != "r") { if let Ok(v) = e.deger.trim().parse::<f64>() { e.deger = sayi(v); } }
			tekillestir(blok);
		}
		// Metnin arkasında kalan etiketin görünür etkisi yoktur.
		if i == son && i > 0 && birim.yazi.is_empty() { bloklar.retain(|b| !etiketli(b)); }
		bloklar.retain(|b| !b.is_empty());
		birim.bloklar = bloklar;
	}
	m.yaz()
}

fn temizle(_: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let mut cikti: Vec<Vec<Satir>> = satirlar.iter().map(|s| {
		if (d.a("yorumsatir") && s.yorum) || (d.a("bossatir") && s.metin.trim().is_empty()) { return Vec::new(); }
		let mut m = Metin::oku(&s.metin);
		let cizim = m.cizim_mi();
		if d.a("yorum") || d.a("ts") {
			let hepsi = d.a("yorum");
			for b in &mut m.birimler { b.bloklar.retain(|b| etiketli(b) || !(hepsi || b.first().is_some_and(|e| e.deger.starts_with("TS")))); }
		}
		if d.a("butun") { m.ele(|_| false); }
		if d.a("ic") { for b in &mut m.birimler[1..] { b.bloklar.retain(|b| !etiketli(b)); } }
		if d.a("hbosluk") { for b in m.birimler.iter_mut().filter(|b| b.yazi == "\\h") { b.yazi = " ".into(); } }
		if d.a("sirasiz") { for b in m.birimler.iter_mut().filter(|b| b.satir_sonu()) { b.yazi = " ".into(); } }
		if (d.a("bosluk") || d.a("sirasiz")) && !cizim {
			let mut onceki = true;
			for b in &mut m.birimler {
				if b.yazi == " " && onceki { b.yazi.clear(); } else if !b.yazi.is_empty() { onceki = b.yazi == " " || b.satir_sonu(); }
			}
			for b in m.birimler.iter_mut().rev() { if b.yazi == " " { b.yazi.clear(); } if !b.yazi.is_empty() { break; } }
		}
		let mut metin = m.yaz();
		if d.a("bicim") { metin = bicim_duzelt(&metin); }
		if d.a("etiket") { metin = etiketleri_toparla(&metin); }
		let mut y = metinle(s, metin);
		if d.a("oyuncu") { y.oyuncu.clear(); }
		if d.a("efekt") { y.etki.clear(); }
		if d.a("katman") && y.katman < 5 && ["Defa", "Alt", "Main"].iter().any(|k| y.stil.contains(k)) { y.katman += 5; }
		vec![y]
	}).collect();
	if d.a("ara") {
		let mut onceki: Option<usize> = None;
		for i in 0..cikti.len() {
			let Some(bas) = cikti[i].first().filter(|s| !s.yorum).map(|s| s.bas) else { continue };
			if let Some(o) = onceki.map(|j| &mut cikti[j][0]) { if o.son != bas && (o.son - bas).abs() <= 50 && bas > o.bas { o.son = bas; } }
			onceki = Some(i);
		}
	}
	Ok(cikti)
}

fn etiketleri_sil(_: &Baglam, satirlar: &[Satir], d: &Degerler) -> Sonuc {
	let adlar = d.adlar("adlar");
	if adlar.is_empty() { return Err("Silinecek etiketi seç".into()); }
	let ters = d.a("ters");
	let silinsin = |ad: &str| adlar.iter().any(|a| kok(a) == kok(ad) || (*a == "fad" && ad == "fade") || (*a == "k" && matches!(ad, "K" | "kf" | "ko"))) != ters;
	her_biri(satirlar, |_, s| {
		let mut m = Metin::oku(&s.metin);
		for (i, birim) in m.birimler.iter_mut().enumerate() {
			if !d.a(if i == 0 { "bas" } else { "ic" }) { continue; }
			for blok in &mut birim.bloklar {
				if d.a("yalnizt") {
					blok.retain_mut(|e| {
						if e.ad != "t" { return true; }
						let Some((on, mut ic)) = donusum_coz(&e.deger) else { return true };
						ic.retain(|x| !silinsin(&x.ad));
						e.deger = format!("({on}{})", blok_yaz(&ic));
						etiketli(&ic)
					});
				} else {
					// \t'nin kendisi seçilmediyse yalnız içindekiler elenir.
					blok_ele(blok, &mut |ad| if ad == "t" { ters || !silinsin("t") } else { !silinsin(ad) });
				}
			}
		}
		Ok(metinle(s, m.yaz()))
	})
}

#[cfg(test)]
mod testler {
	use super::sinama::*;
	use super::*;

	fn y(v: &str) -> Deger { Deger::Yazi(v.into()) }
	fn s(v: f64) -> Deger { Deger::Sayi(v) }
	fn a(v: bool) -> Deger { Deger::Acik(v) }

	#[test]
	fn bolme_yazinin_yerini_korur() {
		// Harf 10, satır 20 birim; hiza 7 sol üst.
		assert_eq!(metinler(calistir("Harflere böl", &[r"{\pos(100,50)}a{\b1}b c"], &[])), [r"{\pos(100,50)}a", r"{\pos(110,50)\b1}b", r"{\pos(130,50)\b1}c"]);
		assert_eq!(metinler(calistir("Kelimelere böl", &[r"{\an2\pos(100,50)}ab cde\Nf"], &[])), [r"{\an2\pos(80,30)}ab", r"{\an2\pos(115,30)}cde", r"{\an2\pos(100,50)}f"]);
		assert_eq!(metinler(calistir("\\N yerlerinden böl", &[r"{\an5\pos(100,50)\frz90}ab\Nc"], &[])), [r"{\an5\pos(100,40)\frz90\org(100,50)}ab", r"{\an5\pos(100,60)\frz90\org(100,50)}c"]);
		assert_eq!(metinler(calistir("Kelimelere böl", &[r"{\move(0,0,5,5)}a b"], &[])), [r"{\move(0,0,5,5)}a", r"{\move(20,0,25,5)}b"]);
		assert_eq!(metinler(calistir("İşaretten böl", &[r"{\pos(0,0)}a|b"], &[])), [r"{\pos(0,0)}a", r"{\pos(20,0)}b"]);
	}

	#[test]
	fn yerlestirme() {
		assert_eq!(metinler(calistir("Taşı", &[r"{\pos(1,2)\org(3,4)\clip(m 0 0 l 5 5)\t(\clip(1,1,2,2))}a"], &[("x", s(10.0))])), [r"{\pos(11,2)\org(13,4)\clip(m 10 0 l 15 5)\t(\clip(11,1,12,2))}a"]);
		assert_eq!(metinler(calistir("X'te hizala", &[r"{\pos(1,2)}a", r"{\move(5,6,7,8)}b"], &[])), [r"{\pos(1,2)}a", r"{\move(1,6,3,8)}b"]);
		assert_eq!(metinler(calistir("Yatay ayna", &[r"{\an4\pos(100,5)}a"], &[("tut", a(false)), ("eksen", s(200.0))])), [r"{\an6\pos(300,5)}a"]);
		assert_eq!(metinler(calistir("Klip ile taşı", &[r"{\pos(1,2)\clip(m 0 0 l 5 7)}a"], &[])), [r"{\pos(6,9)}a"]);
		// 90° dönüş merkezin sağındaki yazıyı yukarı taşır.
		assert_eq!(metinler(calistir("\\frz + \\org → \\pos", &[r"{\pos(110,100)\org(100,100)\frz90}a"], &[])), [r"{\pos(100,90)\frz90}a"]);
		assert_eq!(metinler(calistir("Klip boyunca izle", &[r"{\pos(10,10)\clip(m 0 0 l 5 5 9 9)}a"], &[])), [r"{\pos(10,10)}a", r"{\pos(15,15)}a", r"{\pos(19,19)}a"]);
		let m = metinler(calistir("Çoğalt", &[r"{\pos(0,0)}a"], &[("adet", s(2.0))]));
		assert_eq!(m, [r"{\pos(0,0)}a", r"{\pos(50,0)}a", r"{\pos(100,0)}a"]);
		let m = metinler(calistir("Trambolin", &[r"{\pos(0,0)}a"], &[("kare", s(2.0)), ("y", s(40.0))]));
		assert_eq!(m[..5], [r"{\pos(0,0)}a", r"{\pos(0,10)}a", r"{\pos(0,40)}a", r"{\pos(0,10)}a", r"{\pos(0,0)}a"]);
		assert_eq!(m.len(), 10);
		assert_eq!(metinler(calistir("Yazıyı bük", &[r"{\pos(0,0)}a", r"{\pos(50,0)}b", r"{\pos(100,0)}c"], &[])), [r"{\pos(0,0)}a", r"{\pos(50,-50)}b", r"{\pos(100,0)}c"]);
	}

	#[test]
	fn hareketler() {
		let m = metinler(calistir("İki satırı \\move yap", &[r"{\pos(0,0)\frz350}a", r"{\pos(9,9)\frz10\bord5}a"], &[]));
		assert_eq!(m, [r"{\frz350\move(0,0,9,9)\t(\bord5\frz370)}a"]);
		assert_eq!(metinler(calistir("Zamanları yaz", &[r"{\move(0,0,1,1)}a"], &[("t2", s(-100.0))])), [r"{\move(0,0,1,1,0,900)}a"]);
		assert_eq!(metinler(calistir("Zamanları sil", &[r"{\t(1,2,3,\frz5)}a"], &[("t", a(true))])), [r"{\t(3,\frz5)}a"]);
		// Yan kenarlar (50,50)'de buluşur.
		assert_eq!(metinler(calistir("Klipten \\org hesapla", &[r"{\clip(m 0 100 l 10 90 90 90 100 105)}a"], &[])).len(), 1);
		assert_eq!(metinler(calistir("Zikzak", &["a"], &[("aralik", s(400.0))])).len(), 3);
	}

	#[test]
	fn golgeler_ve_katmanlar() {
		let sonuc = calistir("3B gölge", &[r"{\shad2}a"], &[]).unwrap().remove(0);
		assert_eq!(sonuc.iter().map(|s| (s.katman, s.metin.as_str())).collect::<Vec<_>>(), [(0, r"{\xshad2\yshad2\3a&HFF&\1a&HFE&}a"), (1, r"{\xshad1\yshad1}a")]);
		let sonuc = calistir("Gölge katmanı", &[r"{\pos(0,0)\shad3}a"], &[]).unwrap().remove(0);
		assert_eq!(sonuc[0].metin, r"{\pos(3,3)\shad0\c&H000000&\3c&H000000&\1a&H80&\3a&H80&}a");
		assert_eq!((sonuc[1].metin.as_str(), sonuc[1].katman), (r"{\pos(0,0)\shad0}a", 1));
	}

	#[test]
	fn temizlik() {
		let t = |m: &str, d: &[(&'static str, Deger)]| metinler(calistir("Satırları temizle", &[m], d));
		assert_eq!(t(r"{\fad(0,0)\fs20}{\fs30.004\t()}  iki   söz {\b1}", &[]), [r"{\fs30}iki söz"]);
		assert_eq!(t(r"{\alphaFF\c&H00FF00FF&\1a&H0&}a{\pos(1,1)\bord1\rAlt}b", &[]), [r"{\alpha&HFF&\c&HFF00FF&\1a&H00&}a{\pos(1,1)\rAlt}b"]);
		assert_eq!(t(r"a {not}\N b", &[("yorum", a(true)), ("sirasiz", a(true))]), ["a b"]);
		assert_eq!(t("", &[("bossatir", a(true))]), Vec::<String>::new());
		let sil = |m: &str, d: &[(&'static str, Deger)]| metinler(calistir("Etiket sil", &[m], d)).remove(0);
		assert_eq!(sil(r"{\1c&HFF&\bord1\t(\c&H00&)}a{\c&H11&}b", &[("adlar", y("c"))]), r"{\bord1}ab");
		assert_eq!(sil(r"{\bord1\t(\bord2\blur1)}a", &[("adlar", y("bord")), ("yalnizt", a(true))]), r"{\bord1\t(\blur1)}a");
		assert_eq!(sil(r"{\bord1\blur1\t(\bord2\blur1)}a", &[("adlar", y("bord")), ("ters", a(true))]), r"{\bord1\t(\bord2)}a");
	}

	#[test]
	fn significance() {
		assert_eq!(metinler(calistir("Metni ters çevir", &[r"{\b1}abc"], &[])), [r"{\b1}cba"]);
		assert_eq!(metinler(calistir("Yorum ↔ görünen metin", &[r"{\b1}a{b}"], &[])), [r"{\b1}{a}b"]);
		assert_eq!(metinler(calistir("Dönüşümleri ters çevir", &[r"{\bord1\t(\bord5)}a"], &[])), [r"{\bord5\t(\bord1)}a"]);
		assert_eq!(metinler(calistir("\\k → \\t\\alpha", &[r"{\k10}a{\k20}b"], &[])), [r"{\alpha&HFF&\t(0,1,\alpha&H00&)}a{\alpha&HFF&\t(100,101,\alpha&H00&)}b"]);
		assert_eq!(metinler(calistir("Saydamlıkla harflere böl", &["ab"], &[])), [r"{\alpha&H00&}a{\alpha&HFF&}b", r"{\alpha&HFF&}a{\alpha&H00&}b"]);
		let sonuc = calistir("Kare hızını dönüştür", &["a"], &[]).unwrap();
		assert_eq!(sonuc[0][0].son, 1043);
		assert_eq!(metinler(calistir("İzi sürdür", &[r"{\pos(0,0)}a", r"{\pos(2,1)}a", "a"], &[("ornek", s(2.0))]))[2], r"{\pos(4,2)}a");
	}
}

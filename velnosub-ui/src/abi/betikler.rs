//! Kullanıcının Aegisub eklentilerinden uygulamaya alınan araçlar: kendi üç
//! betiği (kenarlık ekleyici, satır sallama, oyuncuyu stile eşleme) ile
//! HYDRA/Relocator/Shapery'nin klip dönüşümleri.

use super::komutlar::{satir_koy, satir_yaz};
use super::*;
use crate::ass_tags::{cizim_bul, etiket_al, etiket_sil, etiket_yaz};
use crate::islemler::Satir;

type Nokta = (f64, f64);

/// En çok iki ondalıklı, sondaki sıfırları atılmış sayı.
fn sayi(v: f64) -> String {
	let v = (v * 100.0).round() / 100.0;
	if v == 0.0 { "0".into() } else { format!("{v}") }
}

/// Çizim komutlarındaki her koordinat çiftini dönüştürür.
fn cizim_donustur(cizim: &str, mut donustur: impl FnMut(Nokta) -> Nokta) -> String {
	let mut cikti = Vec::new();
	let mut x = None;
	for parca in cizim.split_whitespace() {
		match (parca.parse::<f64>(), x.take()) {
			(Ok(y), Some(ilk)) => {
				let (a, b) = donustur((ilk, y));
				cikti.push(sayi(a));
				cikti.push(sayi(b));
			}
			(Ok(v), None) => x = Some(v),
			(Err(_), _) => cikti.push(parca.to_string()),
		}
	}
	cikti.join(" ")
}

fn cizim_noktalari(cizim: &str) -> Vec<Nokta> {
	let mut noktalar = Vec::new();
	cizim_donustur(cizim, |n| { noktalar.push(n); n });
	noktalar
}

/// Metindeki `\clip`/`\iclip`: etiket adı ve çizim olarak içeriği.
fn klip(metin: &str) -> Result<(&'static str, String), String> {
	let (ad, deger) = ["clip", "iclip"].into_iter().find_map(|ad| etiket_al(metin, ad).map(|d| (ad, d)))
		.ok_or("Satırda \\clip yok")?;
	let ic = deger.trim().trim_start_matches('(').trim_end_matches(')');
	let alanlar: Vec<&str> = ic.split(',').map(str::trim).collect();
	let cizim = match alanlar.as_slice() {
		[cizim] => cizim.to_string(),
		[olcek, cizim] => {
			let bol = f64::from(1u32 << (olcek.parse::<u32>().map_err(|_| "Klip ölçeği okunamadı")?.clamp(1, 20) - 1));
			cizim_donustur(cizim, |(x, y)| (x / bol, y / bol))
		}
		[x1, y1, x2, y2] => format!("m {x1} {y1} l {x2} {y1} {x2} {y2} {x1} {y2}"),
		_ => return Err("Klip okunamadı".into()),
	};
	Ok((ad, cizim))
}

/// Relocator "clip to frz": klibin ilk iki (varsa dört) noktasından dönüş açısı.
pub(super) fn klipten_frz(metin: &str) -> Result<String, String> {
	let n = cizim_noktalari(&klip(metin)?.1);
	if n.len() < 2 { return Err("Klipte en az iki nokta gerekir".into()); }
	let aci = |a: Nokta, b: Nokta| {
		let derece = ((a.1 - b.1) / (b.0 - a.0)).atan().to_degrees();
		if b.0 < a.0 { derece - 180.0 } else { derece }
	};
	let ilk = aci(n[0], n[1]);
	let ikinci = if n.len() >= 4 { aci(n[2], n[3]) } else { ilk };
	let metin = etiket_sil(&etiket_sil(metin, "clip"), "iclip");
	Ok(etiket_yaz(&metin, "frz", &sayi((ilk + ikinci) / 2.0)))
}

/// Relocator "clip to fax": iki nokta tek eğim, dört nokta harf harf geçiş verir.
pub(super) fn klipten_fax(metin: &str, stil_aci: f64, olcek: (f64, f64)) -> Result<String, String> {
	let n = cizim_noktalari(&klip(metin)?.1);
	if n.len() < 2 { return Err("Klipte en az iki nokta gerekir".into()); }
	let donus = etiket_al(metin, "frz").and_then(|d| d.trim().parse().ok()).unwrap_or(stil_aci);
	let egim = |a: Nokta, b: Nokta| (((a.0 - b.0) / (a.1 - b.1)).atan().to_degrees() - donus).to_radians().tan();
	let fax = egim(n[0], n[1]) / (olcek.0 / olcek.1);
	if !fax.is_finite() { return Err("Klip çizgisi yatay olamaz".into()); }
	let metin = etiket_sil(&etiket_sil(metin, "clip"), "iclip");
	let metin = etiket_yaz(&metin, "fax", &sayi(fax));
	if n.len() < 4 { return Ok(metin); }
	let son = egim(n[2], n[3]);
	if !son.is_finite() { return Err("Klip çizgisi yatay olamaz".into()); }
	// Etiket bloklarının dışındaki her harf sıradaki eğimi alır.
	let mut icte = false;
	let harfler = metin.chars().filter(|&c| {
		match c { '{' => icte = true, '}' => { icte = false; return false }, _ => {} }
		!icte
	}).count();
	let adim = (son - fax) / (harfler.max(2) - 1) as f64;
	let (mut cikti, mut icte, mut sira) = (String::new(), false, 0);
	for c in metin.chars() {
		if c == '{' { icte = true; }
		if !icte {
			if sira > 0 && c != ' ' { cikti += &format!("{{\\fax{}}}", sayi(fax + adim * f64::from(sira))); }
			sira += 1;
		}
		cikti.push(c);
		if c == '}' { icte = false; }
	}
	Ok(cikti)
}

/// `\an` hizasında çizim kutusunun konum noktasına göre kayması.
fn hiza_kaymasi(noktalar: &[Nokta], hiza: i32) -> Nokta {
	let boy = |f: fn(&Nokta) -> f64| noktalar.iter().map(f).fold(None, |k: Option<(f64, f64)>, v| Some(k.map_or((v, v), |k| (k.0.min(v), k.1.max(v))))).map_or(0.0, |k| k.1 - k.0);
	let sira = (hiza.clamp(1, 9) - 1) as u32;
	(boy(|n| n.0) * f64::from(sira % 3) / 2.0, boy(|n| n.1) * f64::from(2 - sira / 3) / 2.0)
}

/// Shapery "Clip to shape": klip aynı yerde duran bir çizim satırı olur.
pub(super) fn klipten_sekil(metin: &str, konum: Nokta) -> Result<String, String> {
	let cizim = cizim_donustur(&klip(metin)?.1, |(x, y)| (x - konum.0, y - konum.1));
	let mut blok = if let Some(son) = metin.strip_prefix('{').and_then(|kalan| kalan.find('}')) {
		metin[..son + 2].to_string()
	} else {
		"{}".into()
	};
	blok = crate::betik::sil(&blok, &["clip", "iclip", "fn", "fs", "fax", "fay", "frx", "fry"]);
	if !blok.starts_with('{') { blok = "{}".into(); }
	for (ad, deger) in [("pos", format!("({},{})", sayi(konum.0), sayi(konum.1))), ("an", "7".into()),
		("fscx", "100".into()), ("fscy", "100".into()), ("frz", "0".into()), ("p", "1".into())] {
		blok = etiket_yaz(&blok, ad, &deger);
	}
	Ok(format!("{blok}{cizim}"))
}

/// Shapery "Shape to clip": çizimin dış hattı satıra `\clip` olarak eklenir.
pub(super) fn sekilden_klip(metin: &str, konum: Nokta, hiza: i32, olcek: (f64, f64)) -> Result<String, String> {
	let (aralik, p) = cizim_bul(metin).ok_or("Satır bir çizim (\\p) içermiyor")?;
	let bol = f64::from(1u32 << (p.clamp(1, 20) - 1));
	let olcekli = cizim_donustur(&metin[aralik], |(x, y)| (x * olcek.0 / 100.0 / bol, y * olcek.1 / 100.0 / bol));
	let kayma = hiza_kaymasi(&cizim_noktalari(&olcekli), hiza);
	let cizim = cizim_donustur(&olcekli, |(x, y)| (x + konum.0 - kayma.0, y + konum.1 - kayma.1));
	let ad = if etiket_al(metin, "iclip").is_some() { "iclip" } else { "clip" };
	Ok(etiket_yaz(metin, ad, &format!("({cizim})")))
}

/// "Border ekleyici": özgün satır olduğu gibi kalır, altına kenarlıklı kopyası gelir.
pub(super) fn kenarlikli(satir: &Satir, deger: i64) -> Satir {
	let mut kopya = satir.clone();
	kopya.metin = format!("{{\\xbord{deger}\\ybord{deger}\\org(1440,1500)}}{}", satir.metin);
	if !kopya.oyuncu.is_empty() { kopya.stil = std::mem::take(&mut kopya.oyuncu); }
	kopya
}

/// "Satırları Salla" penceresinin değerleri; varsayılanlar betiktekilerdir.
#[derive(Clone, Copy)]
pub(super) struct Sallama {
	pub x: i64,
	pub y: i64,
	pub satir_suresi: bool,
	pub sure: i64,
	pub hiz: i64,
	pub ivme: f64,
}

impl Default for Sallama {
	fn default() -> Self { Sallama { x: 20, y: 20, satir_suresi: false, sure: 2000, hiz: 30, ivme: 1.0 } }
}

/// Sallanan parçalar; `rasgele` 0..1 arası değer verir.
pub(super) fn salla(satir: &Satir, merkez: Nokta, ayar: Sallama, mut rasgele: impl FnMut() -> f64) -> Vec<Satir> {
	let konum = etiket_al(&satir.metin, "pos").and_then(|d| {
		let (x, y) = d.trim_matches(|c| c == '(' || c == ')').split_once(',')?;
		Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
	}).unwrap_or(merkez);
	let temiz = etiket_sil(&satir.metin, "pos");
	let temiz = temiz.strip_prefix("{}").unwrap_or(&temiz);
	let toplam = satir.son - satir.bas;
	let sure = if ayar.satir_suresi { toplam } else { ayar.sure.min(toplam) };
	let adim = ayar.hiz.max(10);
	let parca = |bas: i64, son: i64, (x, y): Nokta| Satir {
		bas, son, metin: format!("{{\\pos({},{})}}{temiz}", x as i64, y as i64), yorum: false, ..satir.clone()
	};
	let mut cikti: Vec<Satir> = (0..sure.max(0)).step_by(adim as usize).map(|t| {
		let ilerleme = t as f64 / sure as f64;
		let carpan = if ayar.ivme > 1.0 {
			ilerleme.powf(ayar.ivme)
		} else if ayar.ivme < 1.0 {
			(1.0 - ilerleme).powf(1.0 / ayar.ivme.max(0.01))
		} else {
			1.0
		};
		let dx = (rasgele() * 2.0 - 1.0) * ayar.x as f64 * carpan;
		let dy = (rasgele() * 2.0 - 1.0) * ayar.y as f64 * carpan;
		parca(satir.bas + t, satir.bas + (t + adim).min(sure), (konum.0 + dx, konum.1 + dy))
	}).collect();
	if sure < toplam { cikti.push(parca(satir.bas + sure.max(0), satir.son, konum)); }
	cikti
}

/// Açık olan betik penceresi.
#[derive(Clone, Copy)]
pub(super) enum BetikPenceresi { Kenarlik(i64), Salla(Sallama) }

#[derive(Clone, Copy)]
pub(super) enum KlipIslemi { Frz, Fax, Sekle, Klibe }

impl GridApp {
	/// `\pos` yoksa hiza, kenar boşlukları ve betik çözünürlüğünden konum.
	fn satir_konumu(&self, i: usize, hiza: i32) -> Nokta {
		let satir = self.satir_al(i);
		if let Some(konum) = etiket_al(&satir.metin, "pos").and_then(|d| {
			let (x, y) = d.trim_matches(|c| c == '(' || c == ')').split_once(',')?;
			Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
		}) {
			return konum;
		}
		let (gen, yuk) = self.betik_boyutu();
		let [sol, sag, dikey] = satir.kenarlar.map(f64::from);
		let sira = (hiza.clamp(1, 9) - 1) as u32;
		let x = match sira % 3 { 0 => sol, 1 => (gen + sol - sag) / 2.0, _ => gen - sag };
		let y = match sira / 3 { 0 => yuk - dikey, 1 => yuk / 2.0, _ => dikey };
		(x, y)
	}

	fn betik_boyutu(&self) -> Nokta {
		let oku = |ad| self.handle.and_then(|h| super::pencereler::bilgi_al(h, ad).trim().parse().ok());
		(oku("PlayResX").unwrap_or(1280.0), oku("PlayResY").unwrap_or(720.0))
	}

	pub(super) fn klip_islemi(&mut self, islem: KlipIslemi) {
		let satirlar = self.selected_rows();
		if satirlar.is_empty() { self.note = "Önce bir satır seç".into(); return; }
		let mut yeni = std::collections::BTreeMap::new();
		for &i in &satirlar {
			let metin = self.rows[i].text.clone();
			let hiza = etiket_al(&metin, "an").and_then(|d| d.trim().parse().ok()).unwrap_or_else(|| self.satir_hiza(i));
			let (sx, sy) = self.satir_olcek(i);
			let etiket = |ad: &str, yoksa: f64| etiket_al(&metin, ad).and_then(|d| d.trim().parse().ok()).unwrap_or(yoksa);
			let olcek = (etiket("fscx", sx), etiket("fscy", sy));
			let sonuc = match islem {
				KlipIslemi::Frz => klipten_frz(&metin),
				KlipIslemi::Fax => klipten_fax(&metin, self.satir_acisi(i), olcek),
				KlipIslemi::Sekle => klipten_sekil(&metin, self.satir_konumu(i, hiza)),
				KlipIslemi::Klibe => sekilden_klip(&metin, self.satir_konumu(i, hiza), hiza, olcek),
			};
			match sonuc {
				Ok(metin) => { yeni.insert(i, metin); }
				Err(hata) => { self.note = format!("Satır {}: {hata}", i + 1); return; }
			}
		}
		let etiket = match islem {
			KlipIslemi::Frz => "Klipten \\frz",
			KlipIslemi::Fax => "Klipten \\fax",
			KlipIslemi::Sekle => "Klipten şekle",
			KlipIslemi::Klibe => "Şekilden klibe",
		};
		self.satirlari_duzenle(satirlar, etiket, |i, satir| if let Some(metin) = yeni.get(&i) { satir.metin = metin.clone(); });
	}

	/// "Aktörü Stile Eşle": oyuncu adında bir stil olan her satıra o stili verir.
	pub(super) fn oyuncuyu_stile_esle(&mut self) {
		let stiller: std::collections::BTreeSet<String> = self.stiller.iter().map(|s| s.name.clone()).collect();
		let satirlar: Vec<usize> = (0..self.rows.len()).filter(|&i| {
			let ad = self.rows[i].oyuncu.trim();
			stiller.contains(ad) && self.rows[i].stil != ad
		}).collect();
		if satirlar.is_empty() {
			self.note = "Değiştirilecek satır yok; stil ve oyuncu adları birebir aynı olmalı".into();
			return;
		}
		let etiket = format!("{} satırın stili oyuncuya göre değişti", satirlar.len());
		self.satirlari_duzenle(satirlar, &etiket, |_, satir| satir.stil = satir.oyuncu.trim().to_string());
	}

	pub(super) fn kenarlik_ekle(&mut self, deger: i64) {
		let satirlar = self.selected_rows();
		let ciftler: Vec<(usize, Satir)> = satirlar.iter().map(|&i| (i, self.satir_al(i))).collect();
		if ciftler.is_empty() { self.note = "Önce bir satır seç".into(); return; }
		self.apply_document_edit("Kenarlık eklendi", |h| {
			for (i, satir) in ciftler.iter().rev() {
				satir_yaz(h, *i, &kenarlikli(satir, deger))?;
				satir_koy(h, *i, satir)?;
			}
			Ok(())
		});
	}

	pub(super) fn satirlari_salla(&mut self, ayar: Sallama) {
		let satirlar = self.selected_rows();
		if satirlar.is_empty() { self.note = "Önce bir satır seç".into(); return; }
		let (gen, yuk) = self.betik_boyutu();
		let mut durum = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
			.map_or(1, |s| s.as_nanos() as u64) | 1;
		let mut rasgele = move || {
			durum ^= durum << 13;
			durum ^= durum >> 7;
			durum ^= durum << 17;
			(durum >> 11) as f64 / (1u64 << 53) as f64
		};
		let isler: Vec<(usize, Satir, Vec<Satir>)> = satirlar.iter().map(|&i| {
			let satir = self.satir_al(i);
			let parcalar = salla(&satir, (gen / 2.0, yuk / 2.0), ayar, &mut rasgele);
			(i, satir, parcalar)
		}).collect();
		self.apply_document_edit("Satırlar sallandı", |h| {
			for (i, satir, parcalar) in isler.iter().rev() {
				satir_yaz(h, *i, &Satir { yorum: true, ..satir.clone() })?;
				for parca in parcalar.iter().rev() { satir_koy(h, i + 1, parca)?; }
			}
			Ok(())
		});
	}

	pub(super) fn betik_penceresi(&mut self, ctx: &egui::Context) {
		let Some(mut pencere_durumu) = self.ek.betik.take() else { return };
		let (mut acik, mut uygula) = (true, false);
		let baslik = match pencere_durumu {
			BetikPenceresi::Kenarlik(_) => "Kenarlık ekleyici",
			BetikPenceresi::Salla(_) => "Satırları salla",
		};
		super::pencereler::pencere(ctx, baslik, &mut acik).resizable(false).show(ctx, |ui| {
			egui::Grid::new("betik-alanlari").num_columns(2).show(ui, |ui| match &mut pencere_durumu {
				BetikPenceresi::Kenarlik(deger) => {
					ui.label("Kenarlık değeri");
					ui.add(egui::DragValue::new(deger).range(0..=500));
					ui.end_row();
				}
				BetikPenceresi::Salla(a) => {
					ui.label("X sapması (en çok px)"); ui.add(egui::DragValue::new(&mut a.x).range(0..=2000)); ui.end_row();
					ui.label("Y sapması (en çok px)"); ui.add(egui::DragValue::new(&mut a.y).range(0..=2000)); ui.end_row();
					ui.label("Süre"); ui.checkbox(&mut a.satir_suresi, "Satır boyunca"); ui.end_row();
					ui.label("Özel süre (ms)");
					ui.add_enabled(!a.satir_suresi, egui::DragValue::new(&mut a.sure).range(10..=600_000)); ui.end_row();
					ui.label("Hız (ms / hareket)"); ui.add(egui::DragValue::new(&mut a.hiz).range(10..=10_000)); ui.end_row();
					ui.label("İvme (1 sabit, <1 azalan, >1 artan)");
					ui.add(egui::DragValue::new(&mut a.ivme).range(0.01..=10.0).speed(0.05)); ui.end_row();
				}
			});
			uygula = ui.button("Uygula").clicked();
		});
		match pencere_durumu {
			BetikPenceresi::Kenarlik(deger) if uygula => self.kenarlik_ekle(deger),
			BetikPenceresi::Salla(ayar) if uygula => self.satirlari_salla(ayar),
			_ if acik => self.ek.betik = Some(pencere_durumu),
			_ => {}
		}
	}
}

#[cfg(test)]
mod testler {
	use super::*;

	#[test]
	fn klipten_aci_ve_egim() {
		let m = klipten_frz("{\\pos(5,5)\\clip(m 0 100 l 100 0)}a").unwrap();
		assert_eq!(m, "{\\pos(5,5)\\frz45}a");
		assert!(klipten_frz("{\\pos(5,5)}a").is_err());
		assert_eq!(klipten_fax("{\\clip(m 50 0 l 0 100)}ab", 0.0, (100.0, 100.0)).unwrap(), "{\\fax-0.5}ab");
		let gecis = klipten_fax("{\\clip(m 0 0 l 0 100 100 0 0 100)}ab c", 0.0, (100.0, 100.0)).unwrap();
		assert_eq!(gecis, "{\\fax0}a{\\fax-0.33}b {\\fax-1}c");
	}

	#[test]
	fn klip_ve_sekil_birbirine_doner() {
		let sekil = klipten_sekil("{\\clip(10,20,30,40)}yazı", (10.0, 20.0)).unwrap();
		assert!(sekil.ends_with("}m 0 0 l 20 0 20 20 0 20"), "{sekil}");
		assert!(sekil.contains("\\an7") && sekil.contains("\\p1") && !sekil.contains("clip"), "{sekil}");
		let klipli = sekilden_klip(&sekil, (10.0, 20.0), 7, (100.0, 100.0)).unwrap();
		assert!(klipli.contains("\\clip(m 10 20 l 30 20 30 40 10 40)"), "{klipli}");
		// Orta hizada çizim kutusu konumun çevresine yayılır.
		let orta = sekilden_klip("{\\p1}m 0 0 l 20 0 20 10", (100.0, 100.0), 5, (100.0, 100.0)).unwrap();
		assert!(orta.contains("\\clip(m 90 95 l 110 95 110 105)"), "{orta}");
	}

	#[test]
	fn kenarlik_ve_sallama_betikteki_gibi() {
		let satir = Satir { bas: 1000, son: 1100, metin: "{\\pos(50,60)}a".into(), stil: "Default".into(),
			oyuncu: "Ryo".into(), ..Default::default() };
		let kopya = kenarlikli(&satir, 8);
		assert_eq!((kopya.stil.as_str(), kopya.oyuncu.as_str()), ("Ryo", ""));
		assert!(kopya.metin.starts_with("{\\xbord8\\ybord8\\org(1440,1500)}{\\pos(50,60)}"));
		let ayar = Sallama { sure: 70, hiz: 30, ..Default::default() };
		let parcalar = salla(&satir, (0.0, 0.0), ayar, || 0.5);
		let zamanlar: Vec<_> = parcalar.iter().map(|p| (p.bas, p.son)).collect();
		assert_eq!(zamanlar, [(1000, 1030), (1030, 1060), (1060, 1070), (1070, 1100)]);
		assert!(parcalar.iter().all(|p| p.metin == "{\\pos(50,60)}a"), "{:?}", parcalar[0].metin);
	}
}

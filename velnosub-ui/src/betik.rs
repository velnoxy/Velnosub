//! Aegisub eklentilerinden alınan araçların ortak çekirdeği: etiket çözümü,
//! stil değerleri, ara değerler ve araç tablosu. egui/ABI bağımsızdır.
//!
//! Her araç seçili satırları alır, her biri için yerine geçecek satırları
//! verir: boş liste satırı siler, birden çok satır onu böler.

mod gecis;
mod hareket;
mod satir;
mod sekil;

use crate::islemler::Satir;
use std::cell::Cell;
use std::collections::BTreeMap;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) type Nokta = (f64, f64);
pub(crate) type Sonuc = Result<Vec<Vec<Satir>>, String>;

/// En çok iki ondalıklı, sondaki sıfırları atılmış sayı.
pub(crate) fn sayi(v: f64) -> String {
	let v = (v * 100.0).round() / 100.0;
	if v == 0.0 { "0".into() } else { format!("{v}") }
}

pub(crate) fn cift((x, y): Nokta) -> String { format!("({},{})", sayi(x), sayi(y)) }

/// `\pos(1,2)` gibi değerlerdeki sayılar; sayı olmayan alan `None` yapar.
pub(crate) fn sayilar(deger: &str) -> Option<Vec<f64>> {
	deger.trim().trim_start_matches('(').trim_end_matches(')').split(',')
		.map(|p| p.trim().parse::<f64>().ok().filter(|v| v.is_finite())).collect()
}

/// Bir etiket. `ad` boşsa `deger` blokta duran düz yazıdır (yorum, `*`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Etk { pub ad: String, pub deger: String }

impl Etk {
	pub fn yeni(ad: &str, deger: impl Into<String>) -> Self { Etk { ad: ad.into(), deger: deger.into() } }
	pub fn mi(&self, ad: &str) -> bool { kok(&self.ad) == kok(ad) }
}

/// Aynı işi yapan yazımların ortak adı.
fn kok(ad: &str) -> &str { match ad { "1c" => "c", "fr" => "frz", ad => ad } }

/// Bloğun (süslü parantezsiz) etiketleri; yazım aynen korunur.
pub(crate) fn blok_coz(blok: &str) -> Vec<Etk> {
	let (mut cikti, mut kalan) = (Vec::new(), blok);
	while !kalan.is_empty() {
		let Some(govde) = kalan.strip_prefix('\\') else {
			let son = kalan.find('\\').unwrap_or(kalan.len());
			cikti.push(Etk::yeni("", &kalan[..son]));
			kalan = &kalan[son..];
			continue;
		};
		let b = govde.as_bytes();
		let boy = if b.len() > 1 && (b'1'..=b'4').contains(&b[0]) && matches!(b[1], b'a' | b'c') { 2 }
			else if govde.starts_with("fn") { 2 }
			else if govde.starts_with('r') { 1 }
			// Değeri `&H`siz yazılmış renk ve saydamlık: \alphaFF, \cFF00FF.
			else if govde.starts_with("alpha") { 5 }
			else if govde.starts_with('c') && !govde.starts_with("clip") { 1 }
			else { govde.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(govde.len()) };
		let (ad, deger) = govde.split_at(boy);
		if ad.is_empty() {
			cikti.push(Etk::yeni("", "\\"));
			kalan = govde;
			continue;
		}
		let mut derinlik = 0;
		let son = deger.char_indices().find(|&(_, c)| {
			match c { '(' => derinlik += 1, ')' => derinlik -= 1, _ => {} }
			c == '\\' && derinlik <= 0
		}).map_or(deger.len(), |(i, _)| i);
		cikti.push(Etk::yeni(ad, &deger[..son]));
		kalan = &deger[son..];
	}
	cikti
}

pub(crate) fn blok_yaz(blok: &[Etk]) -> String {
	blok.iter().map(|e| if e.ad.is_empty() { e.deger.clone() } else { format!("\\{}{}", e.ad, e.deger) }).collect()
}

fn etiketli(blok: &[Etk]) -> bool { blok.iter().any(|e| !e.ad.is_empty()) }

/// Metnin bir harfi (ya da `\N`, `\h`) ve önündeki bloklar. Sondaki bloklar
/// metni boş son birimde durur.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Birim { pub bloklar: Vec<Vec<Etk>>, pub yazi: String }

impl Birim {
	pub fn satir_sonu(&self) -> bool { self.yazi == "\\N" || self.yazi == "\\n" }
	pub fn bosluk(&self) -> bool { self.yazi.trim().is_empty() || self.yazi.starts_with('\\') }
	pub fn etiketler(&self) -> impl Iterator<Item = &Etk> { self.bloklar.iter().flatten().filter(|e| !e.ad.is_empty()) }
	/// Etiketi son etiket bloğuna koyar; aynısı varsa yerine geçer.
	pub fn koy(&mut self, etk: Etk) {
		if let Some(eski) = self.bloklar.iter_mut().flatten().rev().find(|e| !e.ad.is_empty() && e.mi(&etk.ad) && e.ad != "t") {
			eski.deger = etk.deger;
			return;
		}
		if !self.bloklar.last().is_some_and(|b| etiketli(b)) { self.bloklar.push(Vec::new()); }
		let blok = self.bloklar.last_mut().unwrap();
		// Satır değeri dönüşümden önce gelmeli; sonra gelirse dönüşümü ezer.
		let yer = if etk.ad == "t" { blok.len() } else { blok.iter().position(|e| e.ad == "t").unwrap_or(blok.len()) };
		blok.insert(yer, etk);
	}
}

/// Çözülmüş satır metni. `birimler` hiç boş olmaz; ilkinin blokları satır başıdır.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Metin { pub birimler: Vec<Birim> }

impl Metin {
	pub fn oku(metin: &str) -> Self {
		let (mut birimler, mut son, mut kalan) = (Vec::new(), Birim::default(), metin);
		while !kalan.is_empty() {
			if let Some(kapanis) = kalan.strip_prefix('{').and_then(|ic| ic.find('}')) {
				son.bloklar.push(blok_coz(&kalan[1..=kapanis]));
				kalan = &kalan[kapanis + 2..];
				continue;
			}
			let boy = if ["\\N", "\\n", "\\h"].iter().any(|k| kalan.starts_with(k)) { 2 }
				else { kalan.graphemes(true).next().map_or(1, str::len) };
			son.yazi = kalan[..boy].into();
			birimler.push(std::mem::take(&mut son));
			kalan = &kalan[boy..];
		}
		if !son.bloklar.is_empty() || birimler.is_empty() { birimler.push(son); }
		Metin { birimler }
	}

	pub fn yaz(&self) -> String {
		let mut cikti = String::new();
		for b in &self.birimler {
			for blok in b.bloklar.iter().filter(|blok| !blok.is_empty()) { cikti += &format!("{{{}}}", blok_yaz(blok)); }
			cikti += &b.yazi;
		}
		cikti
	}

	/// Satır başındaki etiketin değeri. Konum türü etiketlerde ilki, diğerlerinde sonuncusu geçerlidir.
	pub fn al(&self, ad: &str) -> Option<&str> {
		let mut hepsi = self.birimler[0].etiketler().filter(|e| e.mi(ad)).map(|e| e.deger.trim());
		if ilk_gecerli(ad) { hepsi.next() } else { hepsi.last() }
	}

	pub fn koy(&mut self, ad: &str, deger: impl Into<String>) { self.birimler[0].koy(Etk::yeni(ad, deger)); }

	/// Satırın her yerindeki (dönüşümlerin içindekiler dahil) etiketleri eler.
	pub fn ele(&mut self, mut kalsin: impl FnMut(&str) -> bool) {
		for blok in self.birimler.iter_mut().flat_map(|b| &mut b.bloklar) { blok_ele(blok, &mut kalsin); }
	}

	pub fn bas_sil(&mut self, adlar: &[&str]) {
		for blok in &mut self.birimler[0].bloklar { blok.retain(|e| e.ad.is_empty() || !adlar.iter().any(|ad| e.mi(ad))); }
	}

	/// `sira` numaralı birimde geçerli olan değer; satırda yoksa stilinki.
	pub fn durum(&self, sira: usize, ad: &str, stil: &Stil) -> String {
		self.birimler[..=sira.min(self.birimler.len() - 1)].iter().flat_map(Birim::etiketler)
			.filter(|e| e.mi(ad) || (e.ad == "alpha" && ad.len() == 2 && ad.ends_with('a'))).last()
			.map(|e| e.deger.trim().to_string()).filter(|d| !d.is_empty()).unwrap_or_else(|| stil.deger(ad))
	}

	/// Etiketsiz görünen metin; satır sonları boşluk sayılır.
	pub fn gorunen(&self) -> String {
		self.birimler.iter().map(|b| if b.yazi.starts_with('\\') { " " } else { b.yazi.as_str() }).collect()
	}

	pub fn cizim_mi(&self) -> bool {
		self.birimler.iter().flat_map(Birim::etiketler).any(|e| e.ad == "p" && e.deger.trim().parse::<i32>().is_ok_and(|p| p > 0))
	}
}

fn ilk_gecerli(ad: &str) -> bool { matches!(ad, "pos" | "move" | "org" | "fad" | "fade" | "an" | "a") }

fn blok_ele(blok: &mut Vec<Etk>, kalsin: &mut dyn FnMut(&str) -> bool) {
	blok.retain_mut(|e| {
		if e.ad.is_empty() { return true; }
		if e.ad == "t" {
			if !kalsin("t") { return false; }
			let Some((on, mut ic)) = donusum_coz(&e.deger) else { return true };
			blok_ele(&mut ic, kalsin);
			e.deger = format!("({on}{})", blok_yaz(&ic));
			return etiketli(&ic);
		}
		kalsin(kok(&e.ad))
	});
}

/// `\t(…)` değerini zaman bölümü (sondaki virgül dahil) ve etiketlerine ayırır.
pub(crate) fn donusum_coz(deger: &str) -> Option<(&str, Vec<Etk>)> {
	let ic = deger.trim().strip_prefix('(')?;
	let ic = ic.strip_suffix(')').unwrap_or(ic);
	let bolum = ic.find('\\').unwrap_or(ic.len());
	Some((&ic[..bolum], blok_coz(&ic[bolum..])))
}

pub(crate) fn al(metin: &str, ad: &str) -> Option<String> { Metin::oku(metin).al(ad).map(str::to_string) }

pub(crate) fn koy(metin: &str, ad: &str, deger: impl Into<String>) -> String {
	let mut m = Metin::oku(metin);
	m.koy(ad, deger);
	m.yaz()
}

pub(crate) fn sil(metin: &str, adlar: &[&str]) -> String {
	let mut m = Metin::oku(metin);
	m.ele(|ad| !adlar.contains(&ad));
	m.yaz()
}

/// Satırın bütün etiketlerini (dönüşüm içindekiler dahil) yerinde değiştirir.
pub(crate) fn her_etiket(metin: &str, mut f: impl FnMut(&mut Etk)) -> String {
	fn gez(blok: &mut [Etk], f: &mut dyn FnMut(&mut Etk)) {
		for e in blok.iter_mut().filter(|e| !e.ad.is_empty()) {
			if e.ad == "t" {
				if let Some((on, mut ic)) = donusum_coz(&e.deger) {
					gez(&mut ic, f);
					e.deger = format!("({on}{})", blok_yaz(&ic));
				}
			}
			f(e);
		}
	}
	let mut m = Metin::oku(metin);
	for blok in m.birimler.iter_mut().flat_map(|b| &mut b.bloklar) { gez(blok, &mut f); }
	m.yaz()
}

/// Çizim komutlarındaki her koordinat çiftini dönüştürür.
pub(crate) fn cizim_donustur(cizim: &str, mut f: impl FnMut(Nokta) -> Nokta) -> String {
	let (mut cikti, mut x) = (Vec::new(), None);
	for parca in cizim.split_whitespace() {
		match (parca.parse::<f64>(), x.take()) {
			(Ok(y), Some(ilk)) => { let (a, b) = f((ilk, y)); cikti.extend([sayi(a), sayi(b)]); }
			(Ok(v), None) => x = Some(v),
			(Err(_), _) => cikti.push(parca.to_string()),
		}
	}
	cikti.join(" ")
}

/// Adı verilen konum etiketlerinin (`pos`, `move`, `org`, `clip`) noktalarını dönüştürür.
pub(crate) fn nokta_cevir(metin: &str, adlar: &[&str], f: impl Fn(Nokta) -> Nokta) -> String {
	her_etiket(metin, |e| {
		let ad = if e.ad == "iclip" { "clip" } else { e.ad.as_str() };
		if !adlar.contains(&ad) || !matches!(ad, "pos" | "org" | "move" | "clip") { return; }
		if let Some(mut n) = sayilar(&e.deger) {
			let adet = if matches!(ad, "pos" | "org") { 2 } else { 4 };
			if n.len() < adet { return; }
			for i in (0..adet).step_by(2) { (n[i], n[i + 1]) = f((n[i], n[i + 1])); }
			e.deger = format!("({})", n.into_iter().map(sayi).collect::<Vec<_>>().join(","));
		} else if ad == "clip" {
			let ic = e.deger.trim().trim_start_matches('(').trim_end_matches(')');
			let (on, cizim, kat) = match ic.split_once(',') {
				Some((o, c)) => (format!("{},", o.trim()), c, crate::ass_tags::cizim_carpani(o.trim().parse().unwrap_or(1))),
				None => (String::new(), ic, 1.0),
			};
			let yeni = cizim_donustur(cizim, |(x, y)| { let (a, b) = f((x / kat, y / kat)); (a * kat, b * kat) });
			e.deger = format!("({on}{yeni})");
		}
	})
}

/// Klibin noktaları (dikdörtgende dört köşe) betik koordinatında.
pub(crate) fn klip_noktalari(metin: &str) -> Result<Vec<Nokta>, String> {
	let deger = al(metin, "clip").or_else(|| al(metin, "iclip")).ok_or("Satırda \\clip yok")?;
	if let Some(n) = sayilar(&deger).filter(|n| n.len() == 4) {
		return Ok(vec![(n[0], n[1]), (n[2], n[1]), (n[2], n[3]), (n[0], n[3])]);
	}
	let ic = deger.trim().trim_start_matches('(').trim_end_matches(')');
	let (kat, cizim) = ic.split_once(',').map_or((1.0, ic), |(o, c)| (crate::ass_tags::cizim_carpani(o.trim().parse().unwrap_or(1)), c));
	let mut n = Vec::new();
	cizim_donustur(cizim, |(x, y)| { n.push((x / kat, y / kat)); (x, y) });
	Ok(n)
}

pub(crate) fn klip_kutusu(metin: &str) -> Option<[f64; 4]> {
	let n = klip_noktalari(metin).ok().filter(|n| n.len() > 1)?;
	Some(n.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |k, p| [k[0].min(p.0), k[1].min(p.1), k[2].max(p.0), k[3].max(p.1)]))
}

/// Stilin etiket karşılıkları.
#[derive(Clone, Debug, Default)]
pub(crate) struct Stil {
	pub yazi: String,
	pub boyut: f64,
	/// `&HAABBGGRR` biçiminde dört renk.
	pub renkler: [String; 4],
	pub bicim: [bool; 4],
	pub hiza: i32,
	pub kenarlar: [i32; 3],
	/// Yatay ölçek, dikey ölçek, harf aralığı, açı.
	pub olcek: [f64; 4],
	pub dis: f64,
	pub golge: f64,
}

impl Stil {
	pub fn deger(&self, ad: &str) -> String {
		let renk = |i: usize| {
			let onlu = self.renkler[i].trim().trim_start_matches("&H").trim_end_matches('&');
			format!("{onlu:0>8}")
		};
		match kok(ad) {
			"c" => format!("&H{}&", &renk(0)[2..]),
			"2c" => format!("&H{}&", &renk(1)[2..]),
			"3c" => format!("&H{}&", &renk(2)[2..]),
			"4c" => format!("&H{}&", &renk(3)[2..]),
			"1a" => format!("&H{}&", &renk(0)[..2]),
			"2a" => format!("&H{}&", &renk(1)[..2]),
			"3a" => format!("&H{}&", &renk(2)[..2]),
			"4a" => format!("&H{}&", &renk(3)[..2]),
			"alpha" => "&H00&".into(),
			"fn" => self.yazi.clone(),
			"fs" => sayi(self.boyut),
			"fscx" => sayi(self.olcek[0]),
			"fscy" => sayi(self.olcek[1]),
			"fsp" => sayi(self.olcek[2]),
			"frz" => sayi(self.olcek[3]),
			"bord" | "xbord" | "ybord" => sayi(self.dis),
			"shad" | "xshad" | "yshad" => sayi(self.golge),
			"an" => self.hiza.to_string(),
			"b" => i32::from(self.bicim[0]).to_string(),
			"i" => i32::from(self.bicim[1]).to_string(),
			"u" => i32::from(self.bicim[2]).to_string(),
			"s" => i32::from(self.bicim[3]).to_string(),
			_ => "0".into(),
		}
	}
}

fn onalti(deger: &str) -> Option<u32> {
	let d = deger.trim().trim_start_matches('&').trim_start_matches(['H', 'h']).trim_end_matches('&');
	u32::from_str_radix(d, 16).ok()
}

/// `&HBBGGRR&` ↔ kırmızı, yeşil, mavi.
pub(crate) fn renk_coz(deger: &str) -> Option<[f64; 3]> {
	onalti(deger).map(|v| [f64::from(v & 255), f64::from(v >> 8 & 255), f64::from(v >> 16 & 255)])
}

pub(crate) fn renk_yaz([r, g, b]: [f64; 3]) -> String {
	let y = |v: f64| v.round().clamp(0.0, 255.0) as u8;
	format!("&H{:02X}{:02X}{:02X}&", y(b), y(g), y(r))
}

pub(crate) fn alfa_yaz(v: f64) -> String { format!("&H{:02X}&", v.round().clamp(0.0, 255.0) as u8) }

fn hsl([r, g, b]: [f64; 3]) -> [f64; 3] {
	let (r, g, b) = (r / 255.0, g / 255.0, b / 255.0);
	let (buyuk, kucuk) = (r.max(g).max(b), r.min(g).min(b));
	let (l, fark) = ((buyuk + kucuk) / 2.0, buyuk - kucuk);
	if fark < 1e-9 { return [0.0, 0.0, l]; }
	let s = fark / (1.0 - (2.0 * l - 1.0).abs());
	let h = if buyuk == r { ((g - b) / fark).rem_euclid(6.0) } else if buyuk == g { (b - r) / fark + 2.0 } else { (r - g) / fark + 4.0 };
	[h * 60.0, s, l]
}

fn hslden([h, s, l]: [f64; 3]) -> [f64; 3] {
	let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
	let x = c * (1.0 - ((h.rem_euclid(360.0) / 60.0) % 2.0 - 1.0).abs());
	let m = l - c / 2.0;
	let (r, g, b) = match (h.rem_euclid(360.0) / 60.0) as i32 { 0 => (c, x, 0.0), 1 => (x, c, 0.0), 2 => (0.0, c, x), 3 => (0.0, x, c), 4 => (x, 0.0, c), _ => (c, 0.0, x) };
	[(r + m) * 255.0, (g + m) * 255.0, (b + m) * 255.0]
}

/// Açı farkını en kısa yöne çeker.
fn kisa_yon(a: f64, b: f64) -> f64 { a + (b - a + 180.0).rem_euclid(360.0) - 180.0 }

#[derive(Clone, Copy, Default)]
pub(crate) struct AraKip { pub kisa: bool, pub hsl: bool }

/// İki etiket değerinin arası. Sayı, renk, saydamlık ve `(x,y)` konumları desteklenir.
pub(crate) fn ara(ad: &str, a: &str, b: &str, t: f64, kip: AraKip) -> Option<String> {
	let dogrusal = |a: f64, b: f64| a + (b - a) * t;
	match kok(ad) {
		"c" | "2c" | "3c" | "4c" => {
			let (a, b) = (renk_coz(a)?, renk_coz(b)?);
			if kip.hsl {
				let (mut x, mut y) = (hsl(a), hsl(b));
				// Gri tonun rengi yoktur; öbür ucun rengini alır.
				if x[1] == 0.0 { x[0] = y[0]; }
				if y[1] == 0.0 { y[0] = x[0]; }
				if kip.kisa { y[0] = kisa_yon(x[0], y[0]); }
				return Some(renk_yaz(hslden(std::array::from_fn(|i| dogrusal(x[i], y[i])))));
			}
			Some(renk_yaz(std::array::from_fn(|i| dogrusal(a[i], b[i]))))
		}
		"alpha" | "1a" | "2a" | "3a" | "4a" => Some(alfa_yaz(dogrusal(f64::from(onalti(a)?), f64::from(onalti(b)?)))),
		"pos" | "org" | "move" | "clip" | "iclip" => {
			let (a, b) = (sayilar(a)?, sayilar(b)?);
			(a.len() == b.len()).then(|| format!("({})", a.iter().zip(&b).map(|(a, b)| sayi(dogrusal(*a, *b))).collect::<Vec<_>>().join(",")))
		}
		ad => {
			let (a, mut b): (f64, f64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
			if kip.kisa && matches!(ad, "frx" | "fry" | "frz") { b = kisa_yon(a, b); }
			Some(sayi(dogrusal(a, b)))
		}
	}
}

/// Bloktaki yinelenen etiketleri teke indirir; dönüşümün iki yanı ayrı tutulur.
pub(crate) fn tekillestir(blok: &mut Vec<Etk>) {
	let mut i = 0;
	while i < blok.len() {
		let ad = blok[i].ad.clone();
		if ad.is_empty() || ad == "t" || ad.to_ascii_lowercase().starts_with('k') { i += 1; continue; }
		let sinir = if ilk_gecerli(&ad) { blok.len() } else { blok[i..].iter().position(|e| e.ad == "t" || e.ad == "r").map_or(blok.len(), |s| i + s) };
		let digeri = blok[i + 1..sinir.max(i + 1)].iter().position(|e| e.mi(&ad)).map(|s| i + 1 + s);
		match digeri {
			Some(d) if ilk_gecerli(&ad) => { blok.remove(d); }
			Some(_) => { blok.remove(i); }
			None => i += 1,
		}
	}
}

/// Kare ↔ zaman. `ms` satırın o karede başlaması için gereken zamandır.
pub(crate) struct Zaman<'a> { pub kare: &'a dyn Fn(i64) -> i64, pub ms: &'a dyn Fn(i64) -> i64, pub simdi: i64, pub adet: i64 }

/// Video karesi: boyut ve satır satır RGB.
pub(crate) struct Resim { pub gen: usize, pub yuk: usize, pub rgb: Vec<[u8; 3]> }

pub(crate) struct Baglam<'a> {
	pub stiller: BTreeMap<String, Stil>,
	pub boyut: Nokta,
	/// Seçimdeki `sira`. satır verilen metinle çizilince boyanan kutu.
	pub ciz: &'a dyn Fn(usize, &str) -> Option<[f64; 4]>,
	pub zaman: Option<Zaman<'a>>,
	pub resim: Option<&'a dyn Fn(i64) -> Result<Resim, String>>,
	pub tohum: Cell<u64>,
}

impl Baglam<'_> {
	pub fn stil(&self, s: &Satir) -> Stil {
		self.stiller.get(s.stil.trim()).or_else(|| self.stiller.get("Default")).cloned().unwrap_or(Stil {
			boyut: 20.0, hiza: 2, olcek: [100.0, 100.0, 0.0, 0.0],
			renkler: ["&H00FFFFFF".into(), "&H000000FF".into(), "&H00000000".into(), "&H00000000".into()], ..Default::default()
		})
	}

	pub fn zaman(&self) -> Result<&Zaman<'_>, String> { self.zaman.as_ref().ok_or_else(|| "Bu araç için video açık olmalı".into()) }

	pub fn hiza(&self, s: &Satir) -> i32 {
		al(&s.metin, "an").and_then(|d| d.parse().ok()).filter(|h| (1..=9).contains(h)).unwrap_or(self.stil(s).hiza.clamp(1, 9))
	}

	/// `\pos`, `\move` başlangıcı ya da kenar boşluklarından gelen yer.
	pub fn konum(&self, s: &Satir) -> Nokta {
		for ad in ["pos", "move"] {
			if let Some(n) = al(&s.metin, ad).and_then(|d| sayilar(&d)).filter(|n| n.len() >= 2) { return (n[0], n[1]); }
		}
		let stil = self.stil(s);
		let k: [f64; 3] = std::array::from_fn(|i| f64::from(if s.kenarlar[i] != 0 { s.kenarlar[i] } else { stil.kenarlar[i] }));
		let (sira, (gen, yuk)) = (self.hiza(s) - 1, self.boyut);
		(match sira % 3 { 0 => k[0], 1 => (gen + k[0] - k[1]) / 2.0, _ => gen - k[1] },
			match sira / 3 { 0 => yuk - k[2], 1 => yuk / 2.0, _ => k[2] })
	}

	/// Konum etiketi yoksa bulunduğu yeri `\pos` olarak yazar.
	pub fn konumlu(&self, s: &Satir) -> String {
		if al(&s.metin, "pos").is_some() || al(&s.metin, "move").is_some() { s.metin.clone() } else { koy(&s.metin, "pos", cift(self.konum(s))) }
	}

	pub fn sayi(&self, s: &Satir, ad: &str) -> f64 {
		al(&s.metin, ad).and_then(|d| d.parse().ok()).unwrap_or_else(|| self.stil(s).deger(ad).parse().unwrap_or(0.0))
	}

	/// 0..1 arası rasgele sayı.
	pub fn rasgele(&self) -> f64 {
		let mut d = self.tohum.get() | 1;
		d ^= d << 13; d ^= d >> 7; d ^= d << 17;
		self.tohum.set(d);
		(d >> 11) as f64 / (1u64 << 53) as f64
	}

	pub fn arasi(&self, az: f64, cok: f64) -> f64 { az + (cok - az) * self.rasgele() }
}

/// Aracın penceredeki alanları: anahtar, görünen ad, varsayılan.
#[derive(Clone, Copy)]
pub(crate) enum Alan {
	Sayi(&'static str, &'static str, f64),
	Acik(&'static str, &'static str, bool),
	Sec(&'static str, &'static str, &'static [&'static str]),
	Yazi(&'static str, &'static str, &'static str),
	/// Çok satırlı yapıştırma alanı.
	Uzun(&'static str, &'static str),
	Renk(&'static str, &'static str, &'static str),
	/// Değerleriyle etiketler: `\blur2\c&H…&`.
	Etiketler(&'static str),
	/// Yalnız etiket adları, boşlukla ayrılmış.
	EtiketSec(&'static str, &'static str, &'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Deger { Sayi(f64), Acik(bool), Yazi(String) }

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Degerler(pub BTreeMap<&'static str, Deger>);

impl Degerler {
	pub fn varsayilan(alanlar: &[Alan]) -> Self {
		Degerler(alanlar.iter().map(|a| match *a {
			Alan::Sayi(ad, _, v) => (ad, Deger::Sayi(v)),
			Alan::Acik(ad, _, v) => (ad, Deger::Acik(v)),
			Alan::Sec(ad, ..) => (ad, Deger::Sayi(0.0)),
			Alan::Yazi(ad, _, v) | Alan::Renk(ad, _, v) | Alan::EtiketSec(ad, _, v) => (ad, Deger::Yazi(v.into())),
			Alan::Uzun(ad, _) | Alan::Etiketler(ad) => (ad, Deger::Yazi(String::new())),
		}).collect())
	}
	pub fn s(&self, ad: &str) -> f64 { match self.0.get(ad) { Some(Deger::Sayi(v)) => *v, _ => 0.0 } }
	pub fn n(&self, ad: &str) -> usize { self.s(ad).max(0.0) as usize }
	pub fn a(&self, ad: &str) -> bool { matches!(self.0.get(ad), Some(Deger::Acik(true))) }
	pub fn y(&self, ad: &str) -> &str { match self.0.get(ad) { Some(Deger::Yazi(v)) => v, _ => "" } }
	pub fn etiketler(&self, ad: &str) -> Vec<Etk> { blok_coz(self.y(ad)).into_iter().filter(|e| !e.ad.is_empty()).collect() }
	pub fn adlar(&self, ad: &str) -> Vec<&str> { self.y(ad).split_whitespace().collect() }
}

pub(crate) struct Arac {
	pub kume: &'static str,
	pub ad: &'static str,
	pub aciklama: &'static str,
	pub alanlar: &'static [Alan],
	pub calis: fn(&Baglam, &[Satir], &Degerler) -> Sonuc,
}

pub(crate) const KUMELER: &[&str] = &["HYDRA", "Geçişler", "FadeWorks", "NecrosCopy", "Relocator", "Hareket", "Shapery", "Significance", "Temizlik", "Motion", "AutoClip"];

pub(crate) fn araclar() -> impl Iterator<Item = &'static Arac> {
	gecis::ARACLAR.iter().chain(satir::ARACLAR).chain(sekil::ARACLAR).chain(hareket::ARACLAR)
}

/// Her satırı tek başına değiştiren araçlar için kısayol.
fn her_biri(satirlar: &[Satir], mut f: impl FnMut(usize, &Satir) -> Result<Satir, String>) -> Sonuc {
	satirlar.iter().enumerate().map(|(i, s)| f(i, s).map(|s| vec![s]).map_err(|e| format!("Seçimin {}. satırı: {e}", i + 1))).collect()
}

fn metinle(s: &Satir, metin: String) -> Satir { Satir { metin, ..s.clone() } }

#[cfg(test)]
pub(crate) mod sinama {
	use super::*;

	pub fn satir(metin: &str) -> Satir { Satir { bas: 0, son: 1000, metin: metin.into(), stil: "Default".into(), ..Default::default() } }

	/// 100 ms'lik kareler; her harf 10 birim genişlik, satır yüksekliği 20.
	pub fn baglam<R>(f: impl FnOnce(&Baglam) -> R) -> R {
		let ciz = |_: usize, metin: &str| {
			let m = Metin::oku(metin);
			let p = sayilar(m.al("pos")?)?;
			let satirlar: Vec<usize> = m.yaz().split("{\\alpha&H00&").next()?.split("\\N").map(|s| Metin::oku(s).birimler.iter().filter(|b| !b.yazi.is_empty()).count()).collect();
			let (x, y) = (p[0] + *satirlar.last()? as f64 * 10.0, p[1] + (satirlar.len() - 1) as f64 * 20.0);
			Some(if metin.contains("\\p1") { [x, y, x + 8.0, y + 8.0] } else { [p[0], p[1], x, y + 20.0] })
		};
		let stil = Stil { yazi: "Arial".into(), boyut: 20.0, hiza: 7, olcek: [100.0, 100.0, 0.0, 0.0], dis: 2.0, golge: 1.0,
			renkler: ["&H00FFFFFF".into(), "&H000000FF".into(), "&H00000000".into(), "&H80000000".into()], ..Default::default() };
		f(&Baglam {
			stiller: [("Default".to_string(), stil)].into(), boyut: (1280.0, 720.0), ciz: &ciz,
			zaman: Some(Zaman { kare: &|ms| ms / 100, ms: &|k| k * 100, simdi: 500, adet: 100 }), resim: None, tohum: Cell::new(7),
		})
	}

	pub fn calistir(ad: &str, metinler: &[&str], degerler: &[(&'static str, Deger)]) -> Sonuc {
		let arac = araclar().find(|a| a.ad == ad).unwrap_or_else(|| panic!("{ad} yok"));
		let mut d = Degerler::varsayilan(arac.alanlar);
		for (k, v) in degerler { assert!(d.0.insert(k, v.clone()).is_some(), "{ad}: {k} alanı yok"); }
		baglam(|b| (arac.calis)(b, &metinler.iter().map(|m| satir(m)).collect::<Vec<_>>(), &d))
	}

	pub fn metinler(sonuc: Sonuc) -> Vec<String> { sonuc.unwrap().into_iter().flatten().map(|s| s.metin).collect() }

	#[test]
	fn metin_aynen_yazilir() {
		for m in ["", "düz", r"{\fnArial Black\1c&H0000FF&\t(0,100,\clip(1,2,3,4)\frz5)}a\Nb{not}c{\rBaşka\K20}", r"{*\c&HFF&}x{eksik", r"a{\i1}"] {
			assert_eq!(Metin::oku(m).yaz(), m);
		}
		assert_eq!(al(r"{\fnArial Black\1c&H0000FF&\t(\frz5)}a", "fn").unwrap(), "Arial Black");
		assert_eq!(al(r"{\t(\frz5)}a", "frz"), None);
		assert_eq!(koy(r"{\t(\frz5)}a", "frz", "1"), r"{\frz1\t(\frz5)}a");
		assert_eq!(sil(r"{\frz1\t(\frz5)\t(\frz5\bord1)}a", &["frz"]), r"{\t(\bord1)}a");
	}

	#[test]
	fn ara_degerler() {
		let k = AraKip::default();
		assert_eq!(ara("c", "&H000000&", "&HFFFFFF&", 0.5, k).unwrap(), "&H808080&");
		assert_eq!(ara("frz", "350", "10", 0.5, AraKip { kisa: true, hsl: false }).unwrap(), "360");
		assert_eq!(ara("c", "&H0000FF&", "&H00FF00&", 0.5, AraKip { kisa: true, hsl: true }).unwrap(), "&H00FFFF&");
		assert_eq!(ara("pos", "(0,0)", "(10,20)", 0.5, k).unwrap(), "(5,10)");
		let mut blok = blok_coz(r"\fs10\pos(1,1)\fs20\t(\fs30)\fs40\pos(2,2)");
		tekillestir(&mut blok);
		assert_eq!(blok_yaz(&blok), r"\pos(1,1)\fs20\t(\fs30)\fs40");
	}

	/// Her araç varsayılanlarıyla çökmeden bir sonuç ya da anlaşılır bir hata vermeli.
	#[test]
	fn butun_araclar_varsayilanlarla_calisir() {
		let ornekler = [r"{\pos(100,100)\clip(m 0 0 l 50 0 50 50 0 50)}İki söz\Nson", r"{\an7\pos(5,5)\p1}m 0 0 l 100 0 100 100 0 100", "", r"{\move(0,0,10,10)\frz10}a", "{not}"];
		let mut adlar = std::collections::BTreeSet::new();
		for arac in araclar() {
			assert!(adlar.insert(arac.ad), "{} iki kez var", arac.ad);
			assert!(KUMELER.contains(&arac.kume), "{} kümesi yok", arac.kume);
			let d = Degerler::varsayilan(arac.alanlar);
			for m in ornekler {
				let s = [satir(m), satir(m), satir(m)];
				if let Ok(cikti) = baglam(|b| (arac.calis)(b, &s, &d)) { assert_eq!(cikti.len(), 3, "{}", arac.ad); }
			}
		}
		assert!(adlar.len() > 80, "{}", adlar.len());
	}
}

//! Aegisub'ın satır, etiket ve dosya işlemlerinin saf (FFI'siz) çekirdeği.
//! Arayüz bu işlevlerin sonucunu ABI'ye yazar; bütün kurallar burada sınanır.

use regex::{NoExpand, Regex, RegexBuilder};
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use unicode_segmentation::UnicodeSegmentation;

/// Bir altyazı satırının bütün alanları (zamanlar ms).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Satir {
	pub bas: i64,
	pub son: i64,
	pub metin: String,
	pub stil: String,
	pub oyuncu: String,
	pub etki: String,
	pub yorum: bool,
	pub katman: i32,
	pub kenarlar: [i32; 3],
}

pub(crate) fn saat(ms: i64) -> String {
	let ms = ms.max(0);
	format!("{}:{:02}:{:02}.{:02}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000 / 10)
}

pub(crate) fn saat_coz(metin: &str) -> Option<i64> {
	let mut parcalar = metin.trim().split(':');
	let saat: i64 = parcalar.next()?.trim().parse().ok()?;
	let dakika: i64 = parcalar.next()?.parse().ok()?;
	let saniye: f64 = parcalar.next()?.replace(',', ".").parse().ok()?;
	if parcalar.next().is_some() || saat < 0 || dakika < 0 || !(0.0..60.0).contains(&saniye) {
		return None;
	}
	Some(saat * 3_600_000 + dakika * 60_000 + (saniye * 1000.0).round() as i64)
}

/// Arama için sadeleştirme: küçük harf, Türkçe harfler ASCII karşılığıyla.
/// `İ`nin `to_lowercase` sonucu iki karakterdir ve düz `i` ile eşleşmezdi.
pub(crate) fn ara_sade(metin: &str) -> String {
	metin.chars().flat_map(|c| match c {
		'İ' | 'I' | 'ı' => 'i', 'Ş' | 'ş' => 's', 'Ç' | 'ç' => 'c', 'Ğ' | 'ğ' => 'g', 'Ü' | 'ü' => 'u', 'Ö' | 'ö' => 'o', c => c,
	}.to_lowercase()).collect()
}

// ---- metin bölümleri -------------------------------------------------------

/// Metni `{...}` blokları ve düz metin olarak böler: (etiket mi, aralık).
/// Kapanmayan `{` düz metindir.
pub(crate) fn bolumler(metin: &str) -> Vec<(bool, Range<usize>)> {
	let mut cikti = Vec::new();
	let mut at = 0;
	while at < metin.len() {
		let acilis = metin[at..].find('{').map(|i| at + i);
		let blok = acilis.and_then(|bas| metin[bas..].find('}').map(|son| bas..bas + son + 1));
		let Some(blok) = blok else {
			cikti.push((false, at..metin.len()));
			break;
		};
		if blok.start > at {
			cikti.push((false, at..blok.start));
		}
		at = blok.end;
		cikti.push((true, blok));
	}
	cikti
}

pub(crate) struct Ipucu { pub metin: String, pub vurgu: Range<usize> }

/// Aegisub `calltip_provider`: aynı adlılar parametre sayısına göre sıralıdır.
const IPUCLARI: &[(&str, &str)] = &[
	("K", "süre"), ("a", "hiza"), ("b", "kalınlık"), ("c", "renk"), ("i", "1/0"), ("k", "süre"), ("p", "ölçek"),
	("q", "kaydırma biçimi"), ("r", "stil"), ("s", "1/0"), ("u", "1/0"),
	("t", "(hızlanma,etiketler)"), ("t", "(başlangıç,bitiş,etiketler)"), ("t", "(başlangıç,bitiş,hızlanma,etiketler)"),
	("1a", "saydamlık"), ("1c", "renk"), ("2a", "saydamlık"), ("2c", "renk"), ("3a", "saydamlık"), ("3c", "renk"),
	("4a", "saydamlık"), ("4c", "renk"), ("an", "hiza"), ("be", "yumuşatma"), ("fe", "kodlama"), ("fn", "yazı tipi"),
	("fr", "açı"), ("fs", "boyut"), ("kf", "süre"), ("ko", "süre"),
	("fax", "eğim"), ("fay", "eğim"), ("frx", "açı"), ("fry", "açı"), ("frz", "açı"), ("fsp", "harf aralığı"),
	("org", "(x,y)"), ("pbo", "kaydırma"), ("pos", "(x,y)"),
	("blur", "bulanıklık"), ("bord", "kalınlık"), ("clip", "(çizim)"), ("clip", "(ölçek,çizim)"), ("clip", "(x1,y1,x2,y2)"),
	("fad", "(belirme,kaybolma)"),
	("fade", "(ilk saydamlık,orta saydamlık,son saydamlık,belirme başı,belirme sonu,kaybolma başı,kaybolma sonu)"),
	("fscx", "ölçek"), ("fscy", "ölçek"), ("move", "(x1,y1,x2,y2)"), ("move", "(x1,y1,x2,y2,başlangıç,bitiş)"), ("shad", "uzaklık"),
	("alpha", "saydamlık"), ("iclip", "(çizim)"), ("iclip", "(ölçek,çizim)"), ("iclip", "(x1,y1,x2,y2)"),
	("xbord", "kalınlık"), ("xshad", "uzaklık"), ("ybord", "kalınlık"), ("yshad", "uzaklık"),
];

/// `konum`daki (bayt) etiketin parametreleri; imlecin olduğu parametre vurgulanır.
pub(crate) fn etiket_ipucu(metin: &str, konum: usize) -> Option<Ipucu> {
	let once = &metin[..konum];
	let blok = once.rfind('{')?;
	if once[blok..].contains('}') { return None; }
	let bas = blok + once[blok..].rfind('\\')?;
	let kalan = &metin[bas + 1..];
	let boy = IPUCLARI.iter().filter(|(ad, _)| kalan.starts_with(ad)).map(|(ad, _)| ad.len()).max()?;
	let ad = &kalan[..boy];
	let govde = &kalan[boy..];
	let virgul = once.get(bas + 1 + boy..).map_or(0, |yazilan| yazilan.matches(',').count());
	let yazilan = govde[..govde.find(['\\', ')', '}']).unwrap_or(govde.len())].matches(',').count() + 1;
	let mut uygun = IPUCLARI.iter().filter(|(aday, _)| *aday == ad).map(|(_, parametre)| *parametre).peekable();
	let mut parametre = uygun.next()?;
	while let Some(sonraki) = uygun.next_if(|_| yazilan > parametre.matches(',').count() + 1) { parametre = sonraki; }
	let ayri = if parametre.starts_with('(') { "" } else { " " };
	let on = boy + 1 + ayri.len();
	let vurgu = match parametre.strip_prefix('(').and_then(|ic| ic.strip_suffix(')')) {
		None => on..on + parametre.len(),
		Some(ic) => {
			let sol: usize = ic.split(',').take(virgul).map(|parca| parca.len() + 1).sum();
			let parca = ic.split(',').nth(virgul)?;
			on + 1 + sol..on + 1 + sol + parca.len()
		}
	};
	Some(Ipucu { metin: format!("\\{ad}{ayri}{parametre}"), vurgu })
}

pub(crate) fn etiketsiz(metin: &str) -> String {
	bolumler(metin).into_iter().filter(|(etiket, _)| !etiket).map(|(_, aralik)| &metin[aralik]).collect()
}

/// Izgarada etiket gösterimi: 0 olduğu gibi, 1 her bloğu `simge` ile değiştir, 2 gizle.
pub(crate) fn etiket_gizle<'a>(metin: &'a str, kip: i64, simge: &str) -> Cow<'a, str> {
	if kip == 0 || !metin.contains('{') {
		return Cow::Borrowed(metin);
	}
	Cow::Owned(bolumler(metin).into_iter().map(|(etiket, aralik)| match (etiket, kip) {
		(false, _) => &metin[aralik],
		(true, 1) => simge,
		_ => "",
	}).collect())
}

/// Okunan karakter sayısı (etiketler hariç).
pub(crate) fn karakter_say(metin: &str, bosluk_yoksay: bool, noktalama_yoksay: bool) -> usize {
	etiketsiz(metin).replace("\\N", " ").replace("\\n", " ").replace("\\h", " ")
		.graphemes(true)
		.filter(|harf| {
			let Some(ilk) = harf.chars().next() else { return false };
			!(bosluk_yoksay && ilk.is_whitespace()
				|| noktalama_yoksay && !ilk.is_alphanumeric() && !ilk.is_whitespace())
		})
		.count()
}

/// Biçim renklendirmesinde kullanılan parça türleri.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Parca { Normal, Ayrac, Ters, Etiket, Deger, SatirSonu, Aciklama, Hata }

pub(crate) fn renk_parcalari(metin: &str) -> Vec<(Range<usize>, Parca)> {
	let mut cikti: Vec<(Range<usize>, Parca)> = Vec::new();
	let mut ekle = |aralik: Range<usize>, tur| if !aralik.is_empty() { cikti.push((aralik, tur)) };
	for (etiket, aralik) in bolumler(metin) {
		if !etiket {
			let mut at = aralik.start;
			while at < aralik.end {
				let kalan = &metin[at..aralik.end];
				let sonraki = ["\\N", "\\n", "\\h"].iter().filter_map(|kacis| kalan.find(kacis)).min();
				let bas = sonraki.map_or(aralik.end, |i| at + i);
				for (konum, harf) in metin[at..bas].match_indices(['{', '}']) {
					let hata = at + konum;
					ekle(at.max(hata)..hata + harf.len(), Parca::Hata);
				}
				// Eşleşmeyen ayraç yoksa parça tek kalır.
				if !metin[at..bas].contains(['{', '}']) {
					ekle(at..bas, Parca::Normal);
				}
				if sonraki.is_none() { break; }
				ekle(bas..bas + 2, Parca::SatirSonu);
				at = bas + 2;
			}
			continue;
		}
		ekle(aralik.start..aralik.start + 1, Parca::Ayrac);
		let ic = aralik.start + 1..aralik.end - 1;
		let ilk = metin[ic.clone()].find('\\').map_or(ic.end, |i| ic.start + i);
		ekle(ic.start..ilk, Parca::Aciklama);
		for parca in etiket_parcalari(&metin[ilk..ic.end]) {
			let bas = ilk + parca.start;
			let son = ilk + parca.end;
			let ad = etiket_adi(&metin[bas..son]).len();
			ekle(bas..bas + 1, Parca::Ters);
			ekle(bas + 1..bas + 1 + ad, Parca::Etiket);
			ekle(bas + 1 + ad..son, Parca::Deger);
		}
		ekle(aralik.end - 1..aralik.end, Parca::Ayrac);
	}
	// Hata parçaları arasında kalan metin boşluklarını doldur.
	cikti.sort_by_key(|(aralik, _)| aralik.start);
	let mut tam = Vec::with_capacity(cikti.len());
	let mut at = 0;
	for (aralik, tur) in cikti {
		if aralik.start > at { tam.push((at..aralik.start, Parca::Normal)); }
		at = aralik.end;
		tam.push((aralik, tur));
	}
	if at < metin.len() { tam.push((at..metin.len(), Parca::Normal)); }
	tam
}

// ---- geçersiz kılma etiketleri --------------------------------------------

/// Blok içini üst düzey `\etiket` parçalarına böler; parantez içi bölünmez.
fn etiket_parcalari(blok: &str) -> Vec<Range<usize>> {
	let mut cikti: Vec<Range<usize>> = Vec::new();
	let mut derinlik = 0;
	for (at, bayt) in blok.bytes().enumerate() {
		match bayt {
			b'(' => derinlik += 1,
			b')' => derinlik = (derinlik - 1).max(0),
			b'\\' if derinlik == 0 => {
				if let Some(son) = cikti.last_mut() { son.end = at; }
				cikti.push(at..blok.len());
			}
			_ => {}
		}
	}
	cikti
}

/// `\bord2` → `bord`, `\1c&H..&` → `1c`, `\fnArial` → `fn`.
fn etiket_adi(parca: &str) -> &str {
	let govde = parca.strip_prefix('\\').unwrap_or(parca);
	if govde.starts_with("fn") { return &govde[..2]; }
	let rakam = usize::from(govde.starts_with(|harf: char| harf.is_ascii_digit()));
	let uzun = govde[rakam..].bytes().take_while(u8::is_ascii_alphabetic).count();
	if rakam == 0 && govde.starts_with('r') && !govde.starts_with("rnd") { return &govde[..1]; }
	&govde[..rakam + uzun]
}

/// `\c` ile `\1c` aynı etikettir.
fn ayni_etiket(a: &str, b: &str) -> bool {
	let asil = |ad: &str| if ad == "c" { "1c".to_owned() } else { ad.to_owned() };
	asil(a) == asil(b)
}

pub(crate) fn bayt_konumu(metin: &str, karakter: usize) -> usize {
	metin.char_indices().nth(karakter).map_or(metin.len(), |(at, _)| at)
}

/// Konumda geçerli etiket değeri; satırda yoksa (ya da `\r` sıfırladıysa) `None`.
pub(crate) fn etiket_degeri(metin: &str, karakter: usize, ad: &str) -> Option<String> {
	let konum = bayt_konumu(metin, karakter);
	let mut deger = None;
	for (etiket, aralik) in bolumler(metin) {
		if aralik.start > konum || (aralik.start == konum && konum != 0 && !etiket) { break; }
		if !etiket { continue; }
		let blok = &metin[aralik];
		for parca in etiket_parcalari(blok) {
			let parca = blok[parca].trim_end_matches('}');
			let bulunan = etiket_adi(parca);
			if bulunan == "r" {
				deger = None;
			} else if ayni_etiket(bulunan, ad) {
				deger = Some(parca[1 + bulunan.len()..].trim().to_owned());
			}
		}
	}
	deger.filter(|deger| !deger.is_empty())
}

/// Etiketi verilen karakter konumuna yazar. Konum bir bloğun içinde ya da
/// kenarındaysa o bloktaki aynı etiket değişir; değilse yeni blok açılır.
pub(crate) fn etiket_koy(metin: &str, karakter: usize, ad: &str, deger: &str) -> String {
	let konum = bayt_konumu(metin, karakter);
	let blok = bolumler(metin).into_iter()
		.find(|(etiket, aralik)| *etiket && aralik.start <= konum && konum <= aralik.end);
	let Some((_, aralik)) = blok else {
		return format!("{}{{\\{ad}{deger}}}{}", &metin[..konum], &metin[konum..]);
	};
	let ic = &metin[aralik.start + 1..aralik.end - 1];
	let mut yeni = String::new();
	let mut at = 0;
	for parca in etiket_parcalari(ic) {
		yeni.push_str(&ic[at..parca.start]);
		at = parca.end;
		if !ayni_etiket(etiket_adi(&ic[parca.clone()]), ad) {
			yeni.push_str(&ic[parca]);
		}
	}
	yeni.push_str(&ic[at..]);
	format!("{}{{{yeni}\\{ad}{deger}}}{}", &metin[..aralik.start], &metin[aralik.end..])
}

/// Seçime etiket uygular; seçimden sonraki metin eski görünümünü korur.
pub(crate) fn etiket_uygula(metin: &str, secim: Range<usize>, ad: &str, yeni: &str, varsayilan: &str) -> String {
	let mut cikti = metin.to_owned();
	if secim.end > secim.start {
		let eski = etiket_degeri(metin, secim.end, ad).unwrap_or_else(|| varsayilan.to_owned());
		cikti = etiket_koy(&cikti, secim.end, ad, &eski);
	}
	etiket_koy(&cikti, secim.start, ad, yeni)
}

// ---- birleştirme ve bölme --------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Birlestir { Karaoke, Ardarda, IlkiniTut }

/// Satırları sırasıyla birleştirir; alanlar ilk satırdan gelir.
pub(crate) fn birlestir(satirlar: &[Satir], kip: Birlestir) -> Option<Satir> {
	let mut sonuc = satirlar.first()?.clone();
	sonuc.son = satirlar.iter().map(|satir| satir.son).max()?.max(sonuc.bas);
	match kip {
		Birlestir::IlkiniTut => {}
		Birlestir::Ardarda => {
			sonuc.metin = satirlar.iter().map(|satir| satir.metin.as_str()).collect::<Vec<_>>().join(" ");
		}
		Birlestir::Karaoke => {
			sonuc.metin = satirlar.iter()
				.map(|satir| format!("{{\\k{}}}{}", ((satir.son - satir.bas) / 10).max(0), satir.metin)).collect();
		}
	}
	Some(sonuc)
}

pub(crate) fn imlecten_bol(metin: &str, karakter: usize) -> (String, String) {
	let (ilk, ikinci) = metin.split_at(bayt_konumu(metin, karakter));
	(ilk.trim_end().to_owned(), ikinci.trim_start().to_owned())
}

/// Karaoke hecelerinin her birini ayrı satıra böler; iki heceden azsa `None`.
pub(crate) fn hecelere_bol(satir: &Satir) -> Option<Vec<Satir>> {
	let mut heceler: Vec<(i64, String)> = Vec::new();
	let mut onek = String::new();
	for (etiket, aralik) in bolumler(&satir.metin) {
		let metin = &satir.metin[aralik];
		if !etiket {
			heceler.last_mut().map_or(&mut onek, |(_, hece)| hece).push_str(metin);
			continue;
		}
		let ic = &metin[1..metin.len() - 1];
		let parcalar = etiket_parcalari(ic);
		let mut diger = ic[..parcalar.first().map_or(ic.len(), |parca| parca.start)].to_owned();
		for parca in parcalar {
			let parca = &ic[parca];
			let ad = etiket_adi(parca);
			if matches!(ad, "k" | "K" | "kf" | "ko") {
				if !diger.is_empty() {
					heceler.last_mut().map_or(&mut onek, |(_, hece)| hece).push_str(&format!("{{{diger}}}"));
					diger.clear();
				}
				heceler.push((parca[1 + ad.len()..].trim().parse::<f64>().unwrap_or(0.0).round() as i64 * 10, String::new()));
			} else {
				diger.push_str(parca);
			}
		}
		if !diger.is_empty() {
			heceler.last_mut().map_or(&mut onek, |(_, hece)| hece).push_str(&format!("{{{diger}}}"));
		}
	}
	if heceler.len() < 2 { return None; }
	heceler[0].1.insert_str(0, &onek);
	let mut bas = satir.bas;
	Some(heceler.into_iter().map(|(sure, metin)| {
		let yeni = Satir { bas, son: bas + sure, metin, ..satir.clone() };
		bas += sure;
		yeni
	}).collect())
}

fn bosluk_kirp(metin: &str) -> String {
	let mut metin = metin;
	loop {
		let onceki = metin;
		metin = metin.trim();
		for kacis in ["\\N", "\\n", "\\h"] {
			metin = metin.strip_prefix(kacis).unwrap_or(metin);
			metin = metin.strip_suffix(kacis).unwrap_or(metin);
		}
		if metin == onceki { return metin.to_owned(); }
	}
}

/// Aegisub'ın "satırları yeniden birleştir" işlemi: 1, 1+2, 2 biçiminde
/// bindirilmiş satırları 1, 2'ye indirger. Silinecek satırlar `None` döner.
/// Girdi başlangıç zamanına göre sıralı olmalı.
pub(crate) fn yeniden_birlestir(satirlar: &[Satir]) -> Vec<Option<Satir>> {
	let mut cikti: Vec<Option<Satir>> = satirlar.iter()
		.map(|satir| Some(Satir { metin: bosluk_kirp(&satir.metin), ..satir.clone() })).collect();
	fn genislet(hedef: &mut Satir, kaynak: &Satir) {
		hedef.bas = hedef.bas.min(kaynak.bas);
		hedef.son = hedef.son.max(kaynak.son);
	}
	fn cikar(uzun: &mut Satir, kisa: &str, bastan: bool) -> bool {
		if kisa.is_empty() { return false; }
		let kalan = if bastan { uzun.metin.strip_prefix(kisa) } else { uzun.metin.strip_suffix(kisa) };
		let Some(kalan) = kalan.map(bosluk_kirp) else { return false };
		uzun.metin = kalan;
		true
	}
	let son = satirlar.len().saturating_sub(1);
	for i in 0..son {
		let mut simdiki = cikti[i].take().expect("satır bir kez işlenir");
		let sonraki = cikti[i + 1].as_mut().expect("sonraki satır henüz işlenmedi");
		if simdiki.metin == sonraki.metin {
			genislet(sonraki, &simdiki);
			continue;
		}
		if simdiki.metin.is_empty() { continue; }
		if i + 1 == son && sonraki.metin.is_empty() {
			cikti[i + 1] = None;
			cikti[i] = Some(simdiki);
			continue;
		}
		let mut j = i + 1;
		for bastan in [true, false] {
			while let Some(diger) = cikti.get_mut(j).and_then(Option::as_mut) {
				if !cikar(diger, &simdiki.metin, bastan) { break; }
				genislet(&mut simdiki, diger);
				j += 1;
			}
		}
		for bastan in [false, true] {
			while let Some(diger) = cikti.get_mut(j).and_then(Option::as_mut) {
				let kisa = diger.metin.clone();
				if !cikar(&mut simdiki, &kisa, bastan) { break; }
				genislet(diger, &simdiki);
				j += 1;
			}
		}
		cikti[i] = Some(simdiki);
	}
	if let Some(sonuncu) = cikti.last_mut() {
		if satirlar.len() > 1 && sonuncu.as_ref().is_some_and(|satir| satir.metin.is_empty()) { *sonuncu = None; }
	}
	cikti
}

// ---- sıra ------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sirala { Oyuncu, Etki, Bitis, Katman, Baslangic, Stil, Metin, YalinMetin }

/// `cikti[i]`: i. konuma gelecek eski sıra. `secili` verilirse yalnız o
/// satırlar kendi yerleri arasında sıralanır.
pub(crate) fn sirala(satirlar: &[Satir], alan: Sirala, secili: Option<&[usize]>) -> Vec<usize> {
	let tumu: Vec<usize> = (0..satirlar.len()).collect();
	let yerler = secili.unwrap_or(&tumu);
	let mut sirali = yerler.to_vec();
	let kucuk = |metin: &str| metin.to_lowercase();
	match alan {
		Sirala::Baslangic => sirali.sort_by_key(|&i| satirlar[i].bas),
		Sirala::Bitis => sirali.sort_by_key(|&i| satirlar[i].son),
		Sirala::Katman => sirali.sort_by_key(|&i| satirlar[i].katman),
		Sirala::Oyuncu => sirali.sort_by_key(|&i| kucuk(&satirlar[i].oyuncu)),
		Sirala::Etki => sirali.sort_by_key(|&i| kucuk(&satirlar[i].etki)),
		Sirala::Stil => sirali.sort_by_key(|&i| kucuk(&satirlar[i].stil)),
		Sirala::Metin => sirali.sort_by_key(|&i| kucuk(&satirlar[i].metin)),
		Sirala::YalinMetin => sirali.sort_by_key(|&i| kucuk(&etiketsiz(&satirlar[i].metin))),
	}
	let mut sonuc = tumu.clone();
	for (&yer, eski) in yerler.iter().zip(sirali) { sonuc[yer] = eski; }
	sonuc
}

/// Seçimi bir satır yukarı ya da aşağı taşır; kenardaysa `None`.
pub(crate) fn tasi(adet: usize, secili: &[usize], yukari: bool) -> Option<Vec<usize>> {
	let (ilk, son) = (*secili.first()?, *secili.last()?);
	if (yukari && ilk == 0) || (!yukari && son + 1 >= adet) { return None; }
	let mut sira: Vec<usize> = (0..adet).collect();
	if yukari {
		for &i in secili { sira.swap(i - 1, i); }
	} else {
		for &i in secili.iter().rev() { sira.swap(i, i + 1); }
	}
	Some(sira)
}

// ---- pano ------------------------------------------------------------------

/// Satırın ASS biçimi (`Dialogue: ...`). Alanlardaki virgül ayracı bozmasın
/// diye çekirdekteki gibi `;` yazılır.
pub(crate) fn ass_dizgesi(satir: &Satir) -> String {
	let alan = |metin: &str| metin.replace(',', ";");
	let [sol, sag, dikey] = satir.kenarlar;
	format!("{}: {},{},{},{},{},{sol},{sag},{dikey},{},{}",
		if satir.yorum { "Comment" } else { "Dialogue" }, satir.katman, saat(satir.bas), saat(satir.son),
		alan(&satir.stil), alan(&satir.oyuncu), alan(&satir.etki), satir.metin.replace(['\r', '\n'], ""))
}

/// Panodaki metni satırlara çevirir; ASS satırı olmayanlar yalnız metin taşır.
pub(crate) fn pano_coz(pano: &str, sablon: &Satir) -> Vec<Satir> {
	pano.lines().map(str::trim_end).filter(|satir| !satir.trim().is_empty()).map(|satir| {
		ass_coz(satir.trim_start()).unwrap_or_else(|| Satir { metin: satir.to_owned(), ..sablon.clone() })
	}).collect()
}

fn ass_coz(satir: &str) -> Option<Satir> {
	let (yorum, govde) = match satir.strip_prefix("Dialogue:") {
		Some(govde) => (false, govde),
		None => (true, satir.strip_prefix("Comment:")?),
	};
	let alanlar: Vec<&str> = govde.trim_start().splitn(10, ',').collect();
	let [katman, bas, son, stil, oyuncu, sol, sag, dikey, etki, metin] = alanlar.as_slice() else { return None };
	let sayi = |metin: &str| metin.trim().parse().unwrap_or(0);
	Some(Satir {
		bas: saat_coz(bas)?,
		son: saat_coz(son)?,
		metin: (*metin).to_owned(),
		stil: stil.trim().to_owned(),
		oyuncu: oyuncu.trim().to_owned(),
		etki: etki.trim().to_owned(),
		yorum,
		katman: sayi(katman),
		kenarlar: [sayi(sol), sayi(sag), sayi(dikey)],
	})
}

pub(crate) const UZERINE_ALANLAR: [&str; 11] = [
	"Yorum", "Katman", "Başlangıç", "Bitiş", "Stil", "Oyuncu", "Sol kenar", "Sağ kenar", "Dikey kenar", "Efekt", "Metin",
];

/// Seçilen alanları kaynaktan hedefe kopyalar (sıra: `UZERINE_ALANLAR`).
pub(crate) fn uzerine_yaz(hedef: &mut Satir, kaynak: &Satir, alanlar: &[bool; 11]) {
	if alanlar[0] { hedef.yorum = kaynak.yorum; }
	if alanlar[1] { hedef.katman = kaynak.katman; }
	if alanlar[2] { hedef.bas = kaynak.bas; }
	if alanlar[3] { hedef.son = kaynak.son; }
	if alanlar[4] { hedef.stil.clone_from(&kaynak.stil); }
	if alanlar[5] { hedef.oyuncu.clone_from(&kaynak.oyuncu); }
	for i in 0..3 { if alanlar[6 + i] { hedef.kenarlar[i] = kaynak.kenarlar[i]; } }
	if alanlar[9] { hedef.etki.clone_from(&kaynak.etki); }
	if alanlar[10] { hedef.metin.clone_from(&kaynak.metin); }
	hedef.son = hedef.son.max(hedef.bas);
}

// ---- arama -----------------------------------------------------------------

pub(crate) struct Arama { desen: Regex, duzenli: bool, etiket_atla: bool }

impl Arama {
	pub fn yeni(metin: &str, duzenli: bool, harf_duyarli: bool, etiket_atla: bool) -> Result<Self, String> {
		if metin.is_empty() { return Err("Aranacak metin boş".into()); }
		let desen = if duzenli { metin.to_owned() } else { regex::escape(metin) };
		RegexBuilder::new(&desen).case_insensitive(!harf_duyarli).build()
			.map(|desen| Self { desen, duzenli, etiket_atla })
			.map_err(|hata| format!("Düzenli ifade geçersiz: {hata}"))
	}

	pub fn var(&self, metin: &str) -> bool {
		if self.etiket_atla { self.desen.is_match(&etiketsiz(metin)) } else { self.desen.is_match(metin) }
	}

	pub fn tam(&self, metin: &str) -> bool {
		self.desen.find_iter(metin).any(|bulunan| bulunan.range() == (0..metin.len()))
	}

	/// Değişiklik yoksa `None`. Düz aramada `$` özel değildir.
	pub fn degistir(&self, metin: &str, yeni: &str) -> Option<String> {
		let uygula = |parca: &str| if self.duzenli {
			self.desen.replace_all(parca, yeni).into_owned()
		} else {
			self.desen.replace_all(parca, NoExpand(yeni)).into_owned()
		};
		let sonuc = if self.etiket_atla {
			bolumler(metin).into_iter().map(|(etiket, aralik)| {
				if etiket { metin[aralik].to_owned() } else { uygula(&metin[aralik]) }
			}).collect()
		} else {
			uygula(metin)
		};
		(sonuc != metin).then_some(sonuc)
	}
}

// ---- zaman dönüşümü --------------------------------------------------------

/// Kare hızı dönüşümü: satır zamanlarını ve satıra göreli etiket zamanlarını çevirir.
pub(crate) fn zamani_donustur(satir: &mut Satir, cevir: &dyn Fn(i64) -> i64) {
	let (bas, son) = (satir.bas, satir.son);
	let (yeni_bas, yeni_son) = (cevir(bas), cevir(son).max(cevir(bas)));
	let bastan = |ms: i64| cevir(bas + ms) - yeni_bas;
	let sondan = |ms: i64| yeni_son - cevir(son - ms);
	let mut metin = String::new();
	let mut hece = 0;
	for (etiket, aralik) in bolumler(&satir.metin) {
		let parca = &satir.metin[aralik];
		if !etiket { metin.push_str(parca); continue; }
		let ic = &parca[1..parca.len() - 1];
		let mut at = 0;
		metin.push('{');
		for sinir in etiket_parcalari(ic) {
			metin.push_str(&ic[at..sinir.start]);
			at = sinir.end;
			let parca = &ic[sinir];
			let ad = etiket_adi(parca);
			if matches!(ad, "k" | "K" | "kf" | "ko") {
				let sure = parca[1 + ad.len()..].trim().parse::<f64>().unwrap_or(0.0).round() as i64 * 10;
				let yeni = bastan(hece + sure) - bastan(hece);
				hece += sure;
				metin.push_str(&format!("\\{ad}{}", (yeni + 5) / 10));
				continue;
			}
			let yeni = parantez_zamanlari(parca, ad, &bastan, &sondan);
			metin.push_str(yeni.as_deref().unwrap_or(parca));
		}
		metin.push_str(&ic[at..]);
		metin.push('}');
	}
	satir.metin = metin;
	satir.bas = yeni_bas;
	satir.son = yeni_son;
}

fn parantez_zamanlari(parca: &str, ad: &str, bastan: &dyn Fn(i64) -> i64, sondan: &dyn Fn(i64) -> i64) -> Option<String> {
	let acilis = parca.find('(')?;
	let kapanis = parca.rfind(')')?;
	let mut alanlar: Vec<String> = parca.get(acilis + 1..kapanis)?.split(',').map(str::to_owned).collect();
	let zamanlar: &[usize] = match (ad, alanlar.len()) {
		("t", 3 | 4) => &[0, 1],
		("move", 6) => &[4, 5],
		("fade", 7) => &[3, 4, 5, 6],
		("fad", 2) => {
			alanlar[0] = bastan(alanlar[0].trim().parse().ok()?).to_string();
			alanlar[1] = sondan(alanlar[1].trim().parse().ok()?).to_string();
			&[]
		}
		_ => return None,
	};
	for &i in zamanlar { alanlar[i] = bastan(alanlar[i].trim().parse().ok()?).to_string(); }
	Some(format!("{}({}){}", &parca[..acilis], alanlar.join(","), &parca[kapanis + 1..]))
}

// ---- katlama ---------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Kat { pub bas: usize, pub son: usize, pub kapali: bool, pub kimlik: i32 }

/// Ham (satır, taraf, kapalı, kimlik) kayıtlarından geçerli grupları kurar.
pub(crate) fn katlari_kur(kayitlar: &[(usize, bool, bool, i32)]) -> Vec<Kat> {
	let mut acik: Vec<(usize, bool, i32)> = Vec::new();
	let mut katlar = Vec::new();
	for &(satir, bitis, kapali, kimlik) in kayitlar {
		if !bitis {
			acik.push((satir, kapali, kimlik));
		} else if let Some(yer) = acik.iter().rposition(|kat| kat.2 == kimlik) {
			let (bas, kapali, kimlik) = acik[yer];
			acik.truncate(yer); // iç içe geçmeyen bozuk gruplar yok sayılır
			katlar.push(Kat { bas, son: satir, kapali, kimlik });
		}
	}
	katlar.sort_by_key(|kat| (kat.bas, std::cmp::Reverse(kat.son)));
	katlar
}

pub(crate) fn gorunur_satirlar(adet: usize, katlar: &[Kat]) -> Vec<usize> {
	let mut gizli = vec![false; adet];
	for kat in katlar.iter().filter(|kat| kat.kapali) {
		for yer in gizli.iter_mut().take(kat.son + 1).skip(kat.bas + 1) { *yer = true; }
	}
	(0..adet).filter(|&i| !gizli[i]).collect()
}

/// Yeni grup var olanlarla iç içe olabilir ama onları kesemez.
pub(crate) fn kat_eklenebilir(katlar: &[Kat], bas: usize, son: usize) -> bool {
	son > bas && katlar.iter().all(|kat| {
		(kat.bas, kat.son) != (bas, son) && (son < kat.bas || bas > kat.son
			|| (bas >= kat.bas && son <= kat.son && bas != kat.bas && son != kat.son)
			|| (kat.bas > bas && kat.son < son))
	})
}

// ---- dosyalar --------------------------------------------------------------

/// Son kullanılanlar: en yeni başta, tekrarsız ve sınırlı.
pub(crate) fn son_kullanilan_ekle(liste: &mut Vec<String>, oge: &str, sinir: usize) {
	liste.retain(|diger| diger != oge);
	liste.insert(0, oge.to_owned());
	liste.truncate(sinir);
}

/// Dosya yerine geçen özel yollar (`?dummy:...`, `?video`, `dummy-audio:`).
fn ozel_yol(yol: &str) -> bool {
	yol.starts_with('?') || yol.starts_with("dummy-audio:")
}

/// Proje dosyalarına Aegisub gibi betiğe göreli yol yazılır.
pub(crate) fn goreli_yol(yol: &str, taban: &Path) -> String {
	if ozel_yol(yol) || yol.is_empty() { return yol.to_owned(); }
	let hedef: Vec<Component> = Path::new(yol).components().collect();
	let kok: Vec<Component> = taban.components().collect();
	if hedef.first() != kok.first() || !Path::new(yol).is_absolute() { return yol.to_owned(); }
	let ortak = hedef.iter().zip(&kok).take_while(|(a, b)| a == b).count();
	let mut sonuc = PathBuf::new();
	for _ in ortak..kok.len() { sonuc.push(".."); }
	for parca in &hedef[ortak..] { sonuc.push(parca); }
	sonuc.to_string_lossy().into_owned()
}

pub(crate) fn mutlak_yol(yol: &str, taban: &Path) -> String {
	if ozel_yol(yol) || yol.is_empty() || Path::new(yol).is_absolute() { return yol.to_owned(); }
	let mut sonuc = taban.to_path_buf();
	for parca in Path::new(yol).components() {
		match parca {
			Component::ParentDir => { sonuc.pop(); }
			Component::CurDir => {}
			diger => sonuc.push(diger),
		}
	}
	sonuc.to_string_lossy().into_owned()
}

fn crc32(veri: &[u8]) -> u32 {
	let mut crc = !0u32;
	for &bayt in veri {
		crc ^= u32::from(bayt);
		for _ in 0..8 { crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg()); }
	}
	!crc
}

/// Sıkıştırmasız ZIP. Yazı tipi dosyaları için bağımlılık gerektirmez.
pub(crate) fn zip_yaz(dosyalar: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
	let mut cikti = Vec::new();
	let mut dizin = Vec::new();
	let mut adlar = BTreeSet::new();
	for (ad, veri) in dosyalar {
		if !adlar.insert(ad.to_lowercase()) { continue; }
		let boy = u32::try_from(veri.len()).map_err(|_| "ZIP için dosya çok büyük")?;
		let konum = u32::try_from(cikti.len()).map_err(|_| "ZIP 4 GB sınırını aşıyor")?;
		let ad_boyu = u16::try_from(ad.len()).map_err(|_| "Dosya adı çok uzun")?;
		// sürüm, UTF-8 bayrağı, yöntem 0, saat, tarih (1980-01-01), CRC, boylar, ad, ek
		let mut ortak = Vec::new();
		for deger in [20u16, 0x0800, 0, 0, 0x0021] { ortak.extend(deger.to_le_bytes()); }
		for deger in [crc32(veri), boy, boy] { ortak.extend(deger.to_le_bytes()); }
		for deger in [ad_boyu, 0] { ortak.extend(deger.to_le_bytes()); }
		cikti.extend(b"PK\x03\x04");
		cikti.extend(&ortak);
		cikti.extend(ad.as_bytes());
		cikti.extend(veri);
		dizin.extend(b"PK\x01\x02");
		dizin.extend(20u16.to_le_bytes());
		dizin.extend(&ortak);
		dizin.extend([0u8; 10]); // açıklama, disk, iç ve dış öznitelikler
		dizin.extend(konum.to_le_bytes());
		dizin.extend(ad.as_bytes());
	}
	let konum = u32::try_from(cikti.len()).map_err(|_| "ZIP 4 GB sınırını aşıyor")?;
	let adet = u16::try_from(adlar.len()).map_err(|_| "ZIP için çok fazla dosya")?;
	let boy = dizin.len() as u32;
	cikti.extend(dizin);
	cikti.extend(b"PK\x05\x06\0\0\0\0");
	cikti.extend(adet.to_le_bytes());
	cikti.extend(adet.to_le_bytes());
	cikti.extend(boy.to_le_bytes());
	cikti.extend(konum.to_le_bytes());
	cikti.extend([0, 0]);
	Ok(cikti)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn satir(bas: i64, son: i64, metin: &str) -> Satir {
		Satir { bas, son, metin: metin.into(), stil: "Default".into(), ..Default::default() }
	}

	#[test]
	fn etiketler_yerinde_degisir_ve_benzer_adlar_karismaz() {
		assert_eq!(etiket_koy("abc", 1, "b", "1"), "a{\\b1}bc");
		assert_eq!(etiket_koy("{\\bord2\\b0\\be1}abc", 15, "b", "1"), "{\\bord2\\be1\\b1}abc");
		assert_eq!(etiket_koy("{\\c&HFF&\\clip(1,2,3,4)}a", 0, "1c", "&H00&"), "{\\clip(1,2,3,4)\\1c&H00&}a");
		assert_eq!(etiket_uygula("bir iki", 0..3, "i", "1", "0"), "{\\i1}bir{\\i0} iki");
		assert_eq!(etiket_uygula("{\\b1}a{\\b0}b", 5..6, "b", "0", "0"), "{\\b0}a{\\b0}b");
		assert_eq!(etiket_degeri("{\\b1}a{\\b0}b", 5, "b").as_deref(), Some("1"));
		assert_eq!(etiket_degeri("{\\b1\\r}a", 8, "b"), None);
		assert_eq!(etiket_degeri("{\\fnÇok Güzel}a", 13, "fn").as_deref(), Some("Çok Güzel"));
	}

	#[test]
	fn metin_bolumleri_ve_renk_parcalari_metni_eksiksiz_kaplar() {
		assert_eq!(etiketsiz("{\\b1}ş{açık"), "ş{açık");
		assert_eq!(etiket_gizle("a{\\b1}b", 1, "☀"), "a☀b");
		assert_eq!(etiket_gizle("a{\\b1}b", 2, "☀"), "ab");
		assert_eq!(karakter_say("{\\b1}Ne, var?\\Nİyi", true, true), 8);
		for metin in ["", "düz", "{not\\b1\\t(0,1,\\fs2)}a\\Nb}c{", "{}", "\\N"] {
			let mut at = 0;
			for (aralik, _) in renk_parcalari(metin) {
				assert_eq!(aralik.start, at, "{metin}");
				at = aralik.end;
			}
			assert_eq!(at, metin.len(), "{metin}");
		}
	}

	#[test]
	fn satirlar_birlesir_ve_bolunur() {
		let ikili = [satir(0, 500, "bir"), satir(400, 1200, "iki")];
		assert_eq!(birlestir(&ikili, Birlestir::Ardarda).unwrap(), satir(0, 1200, "bir iki"));
		assert_eq!(birlestir(&ikili, Birlestir::Karaoke).unwrap().metin, "{\\k50}bir{\\k80}iki");
		assert_eq!(birlestir(&ikili, Birlestir::IlkiniTut).unwrap().metin, "bir");
		assert_eq!(imlecten_bol("şu an", 2), ("şu".into(), "an".into()));
		let heceler = hecelere_bol(&satir(1000, 2000, "{\\an8\\k20}a{\\kf30\\b1}b")).unwrap();
		assert_eq!(heceler, [satir(1000, 1200, "{\\an8}a"), satir(1200, 1500, "{\\b1}b")]);
		assert!(hecelere_bol(&satir(0, 1, "a")).is_none());
	}

	#[test]
	fn bindirilmis_satirlar_ayrilir() {
		let girdi = [satir(0, 1000, "A"), satir(1000, 2000, "A\\NB"), satir(2000, 3000, "B")];
		let cikti: Vec<_> = yeniden_birlestir(&girdi).into_iter().flatten().collect();
		assert_eq!(cikti, [satir(0, 2000, "A"), satir(1000, 3000, "B")]);
		let ayni = [satir(0, 1000, "A"), satir(1000, 2000, "A")];
		assert_eq!(yeniden_birlestir(&ayni), [None, Some(satir(0, 2000, "A"))]);
		assert_eq!(yeniden_birlestir(&[satir(0, 1, "")]), [Some(satir(0, 1, ""))]);
	}

	#[test]
	fn siralama_ve_tasima_permutasyon_verir() {
		let satirlar = [satir(30, 40, "c"), satir(10, 90, "{\\b1}b"), satir(20, 30, "a")];
		assert_eq!(sirala(&satirlar, Sirala::Baslangic, None), [1, 2, 0]);
		assert_eq!(sirala(&satirlar, Sirala::YalinMetin, None), [2, 1, 0]);
		assert_eq!(sirala(&satirlar, Sirala::Baslangic, Some(&[0, 2])), [2, 1, 0]);
		assert_eq!(tasi(4, &[1, 2], true).unwrap(), [1, 2, 0, 3]);
		assert_eq!(tasi(4, &[1, 2], false).unwrap(), [0, 3, 1, 2]);
		assert!(tasi(4, &[0], true).is_none());
	}

	#[test]
	fn pano_satirlari_gidip_gelir() {
		let mut kaynak = satir(1230, 65_000, "Merhaba, {\\b1}dünya");
		kaynak.yorum = true;
		kaynak.katman = 3;
		kaynak.kenarlar = [1, 2, 3];
		kaynak.oyuncu = "Ali".into();
		assert_eq!(pano_coz(&ass_dizgesi(&kaynak), &Satir::default()), [kaynak.clone()]);
		let duz = pano_coz("bir\r\n\r\nDialogue: bozuk", &satir(5, 6, ""));
		assert_eq!(duz, [satir(5, 6, "bir"), satir(5, 6, "Dialogue: bozuk")]);
		let mut hedef = satir(0, 10, "eski");
		let mut alanlar = [false; 11];
		alanlar[10] = true;
		uzerine_yaz(&mut hedef, &kaynak, &alanlar);
		assert_eq!(hedef, satir(0, 10, "Merhaba, {\\b1}dünya"));
	}

	#[test]
	fn arama_etiketlere_dokunmaz() {
		let arama = Arama::yeni("b", false, false, true).unwrap();
		assert_eq!(arama.degistir("{\\b1}Bab", "$1").unwrap(), "{\\b1}$1a$1");
		assert!(arama.degistir("{\\b1}a", "x").is_none());
		let duzenli = Arama::yeni("(\\w+) (\\w+)", true, true, false).unwrap();
		assert_eq!(duzenli.degistir("bir iki", "$2 $1").unwrap(), "iki bir");
		assert!(Arama::yeni("(", true, true, false).is_err());
		assert!(Arama::yeni("A", false, false, false).unwrap().tam("a"));
	}

	#[test]
	fn zaman_donusumu_etiketleri_kapsar() {
		let mut girdi = satir(1000, 3000, "{\\move(0,0,1,1,100,200)\\t(0,500,\\fs20)\\fad(100,300)\\k50}a{\\k150}b");
		zamani_donustur(&mut girdi, &|ms| ms * 2);
		assert_eq!(girdi, satir(2000, 6000,
			"{\\move(0,0,1,1,200,400)\\t(0,1000,\\fs20)\\fad(200,600)\\k100}a{\\k300}b"));
	}

	#[test]
	fn katlar_ic_ice_gecer() {
		let katlar = katlari_kur(&[(0, false, false, 1), (1, false, true, 2), (3, true, true, 2), (4, true, false, 1), (5, true, false, 9)]);
		assert_eq!(katlar.len(), 2);
		assert_eq!(gorunur_satirlar(6, &katlar), [0, 1, 4, 5]);
		assert!(kat_eklenebilir(&katlar, 5, 6));
		assert!(!kat_eklenebilir(&katlar, 3, 5));
		assert!(!kat_eklenebilir(&katlar, 0, 4));
	}

	#[test]
	fn yollar_goreli_yazilip_geri_cozulur() {
		let kok = std::env::temp_dir().join("proje");
		let video = std::env::temp_dir().join("video").join("a.mkv");
		let goreli = goreli_yol(&video.to_string_lossy(), &kok);
		assert!(goreli.starts_with(".."));
		assert_eq!(Path::new(&mutlak_yol(&goreli, &kok)), video);
		assert_eq!(goreli_yol("?dummy:24:1", &kok), "?dummy:24:1");
		let mut liste = vec!["a".into(), "b".into()];
		son_kullanilan_ekle(&mut liste, "b", 2);
		son_kullanilan_ekle(&mut liste, "c", 2);
		assert_eq!(liste, ["c", "b"]);
	}

	#[test]
	fn etiket_ipucu_parametreyi_vurgular() {
		// `|` imleçtir; beklenen: ipucu metni ve vurgulanan parça.
		let ipucu = |metin: &str| {
			let konum = metin.find('|').unwrap();
			etiket_ipucu(&metin.replace('|', ""), konum).map(|ipucu| (ipucu.metin.clone(), ipucu.metin[ipucu.vurgu].to_owned()))
		};
		let bekle = |metin: &str, vurgu: &str| Some((metin.to_owned(), vurgu.to_owned()));
		assert_eq!(ipucu("{\\pos(10,|20)}a"), bekle("\\pos(x,y)", "y"));
		assert_eq!(ipucu("{\\b1\\fs4|0}a"), bekle("\\fs boyut", "boyut"));
		assert_eq!(ipucu("{\\move(1,2,3,4,|"), bekle("\\move(x1,y1,x2,y2,başlangıç,bitiş)", "başlangıç"));
		assert_eq!(ipucu("{\\clip(1,|m 0 0)}"), bekle("\\clip(ölçek,çizim)", "çizim"));
		assert_eq!(ipucu("{\\t(0,100,\\blur|3)}"), bekle("\\blur bulanıklık", "bulanıklık"));
		assert_eq!(ipucu("{\\fad(1,2,|"), None);
		assert_eq!(ipucu("{\\b1}düz| metin"), None);
		assert_eq!(ipucu("düz|"), None);
		assert_eq!(ipucu("{açıklama|"), None);
	}

	#[test]
	fn zip_basliklari_dogru() {
		assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
		let zip = zip_yaz(&[("a.ttf".into(), b"abc".to_vec()), ("A.TTF".into(), b"x".to_vec())]).unwrap();
		// 30+5+3 yerel kayıt, 46+5 dizin, 22 kapanış
		assert_eq!(zip.len(), 38 + 51 + 22);
		assert_eq!(&zip[38..42], b"PK\x01\x02");
		if let Ok(yol) = std::env::var("VELNOSUB_ZIP_SINAMA") { std::fs::write(yol, zip).unwrap(); }
	}

	#[test]
	fn arama_turkce_harfleri_esler() {
		assert_eq!(ara_sade("İlkinin AÇIK Işığı"), "ilkinin acik isigi");
		assert_eq!(ara_sade("ILK"), ara_sade("ilk"));
	}

	#[test]
	fn saat_gidis_donus() {
		assert_eq!(saat_coz("1:02:03.45"), Some(3_723_450));
		assert_eq!(saat(3_723_450), "1:02:03.45");
		assert_eq!(saat_coz("0:00:61.00"), None);
	}
}

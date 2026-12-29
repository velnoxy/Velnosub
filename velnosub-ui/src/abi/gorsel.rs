//! Görsel araçların satır düzeyindeki işlemleri: artı imleç, çoklu seçim,
//! `\move`/`\org` tutamaçları, vektör kırpma kipleri ve video en-boy oranı.

use super::pencereler::pencere;
use super::*;
use crate::yol::{self, Dugum};

/// Aegisub'ın vektör kırpma alt araçları.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum VektorKip { #[default] Surukle, Cizgi, Egri, Donustur, Ekle, Sil, Serbest, SerbestYumusak }

pub(super) const VEKTOR_KIPLERI: [(VektorKip, &str, &str); 8] = [
	(VektorKip::Surukle, "Sürükle", "Noktaları sürükle; kenara tıklamak nokta ekler, sağ tık siler"),
	(VektorKip::Cizgi, "Çizgi", "Tıklanan yere düz çizgi ekle"),
	(VektorKip::Egri, "Eğri", "Tıklanan yere Bézier eğrisi ekle"),
	(VektorKip::Donustur, "Dönüştür", "Çizgiyi eğriye, eğriyi çizgiye çevir"),
	(VektorKip::Ekle, "Nokta ekle", "Tıklanan kenara nokta ekle"),
	(VektorKip::Sil, "Nokta sil", "Tıklanan noktayı sil"),
	(VektorKip::Serbest, "Serbest", "Basılı tutup serbestçe çiz"),
	(VektorKip::SerbestYumusak, "Yumuşak serbest", "Basılı tutup çiz; köşeler yuvarlanır"),
];

/// Taşı aracında tek başına sürüklenebilen noktalar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum TasiUc { Bas, Son, Merkez }

fn sayi(v: f64) -> String {
	let metin = format!("{v:.2}");
	match metin.trim_end_matches('0').trim_end_matches('.') { "-0" => "0".into(), kisa => kisa.into() }
}

fn cift(p: (f64, f64)) -> String { format!("({},{})", sayi(p.0), sayi(p.1)) }

/// `\move` değerleri: başlangıç, bitiş ve varsa zaman çifti.
pub(super) fn move_oku(metin: &str) -> Option<([(f64, f64); 2], Option<[f64; 2]>)> {
	let s = sayilar_al(&ass_tags::etiket_al(metin, "move")?);
	(s.len() >= 4).then(|| ([(s[0], s[1]), (s[2], s[3])], (s.len() >= 6).then(|| [s[4], s[5]])))
}

fn move_yaz(metin: &str, uc: [(f64, f64); 2], zaman: Option<[f64; 2]>) -> String {
	let zaman = zaman.map(|t| format!(",{},{}", sayi(t[0]), sayi(t[1]))).unwrap_or_default();
	ass_tags::etiket_yaz(metin, "move", &format!("({},{},{},{}{zaman})", sayi(uc[0].0), sayi(uc[0].1), sayi(uc[1].0), sayi(uc[1].1)))
}

pub(super) fn nokta_oku(metin: &str, ad: &str) -> Option<(f64, f64)> {
	match sayilar_al(&ass_tags::etiket_al(metin, ad)?)[..] { [x, y, ..] => Some((x, y)), _ => None }
}

/// Küçük bileşeni sıfırlar.
pub(super) fn tek_eksen(d: egui::Vec2) -> egui::Vec2 {
	if d.x.abs() >= d.y.abs() { egui::vec2(d.x, 0.0) } else { egui::vec2(0.0, d.y) }
}

pub(super) fn adima_otur(deger: f64, adim: f64) -> f64 { (deger / adim).round() * adim }

/// Verilen eksenleri yazar; `otur` %25'lik adıma yuvarlar.
pub(super) fn olcek_yaz(metin: &str, eksenler: [Option<f64>; 2], otur: bool) -> String {
	let mut metin = metin.to_owned();
	for (ad, deger) in ["fscx", "fscy"].into_iter().zip(eksenler) {
		let Some(deger) = deger else { continue };
		let deger = if otur { adima_otur(deger, 25.0).max(25.0) } else { deger.max(10.0) };
		metin = ass_tags::etiket_yaz(&metin, ad, &format!("{deger:.1}"));
	}
	metin
}

/// `\\move` satırını başlangıç noktasında sabitler; diğerini yerinde duran `\\move` yapar.
pub(super) fn move_cevir(metin: &str, yer: (f64, f64), sure: i64) -> String {
	match move_oku(metin) {
		Some((uc, _)) => ass_tags::etiket_yaz(&ass_tags::etiket_sil(metin, "move"), "pos", &cift(uc[0])),
		None => move_yaz(&ass_tags::etiket_sil(metin, "pos"), [yer, yer], Some([0.0, sure as f64])),
	}
}

/// Satırı `d` kadar taşır: `\move` iki ucuyla, diğerleri `\pos` ile.
/// `yer`, konum etiketi olmayan satırın olağan yeridir.
pub(super) fn konum_kaydir(metin: &str, d: (f64, f64), yer: (f64, f64), merkez: bool) -> String {
	let ileri = |p: (f64, f64)| (p.0 + d.0, p.1 + d.1);
	let mut yeni = match move_oku(metin) {
		Some((uc, zaman)) => move_yaz(metin, uc.map(ileri), zaman),
		None => ass_tags::etiket_yaz(metin, "pos", &cift(ileri(nokta_oku(metin, "pos").unwrap_or(yer)))),
	};
	if let Some(org) = nokta_oku(metin, "org").filter(|_| merkez) { yeni = ass_tags::etiket_yaz(&yeni, "org", &cift(ileri(org))); }
	yeni
}

/// Tek ucu verilen noktaya koyar.
pub(super) fn uc_tasi(metin: &str, hangi: TasiUc, p: (f64, f64)) -> String {
	match (hangi, move_oku(metin)) {
		(TasiUc::Merkez, _) => ass_tags::etiket_yaz(metin, "org", &cift(p)),
		(TasiUc::Bas, Some((uc, zaman))) => move_yaz(metin, [p, uc[1]], zaman),
		(TasiUc::Son, Some((uc, zaman))) => move_yaz(metin, [uc[0], p], zaman),
		(_, None) => ass_tags::etiket_yaz(metin, "pos", &cift(p)),
	}
}

/// Taşı aracının tutamaçları. Düz `\pos` satırında gövde yeterlidir.
pub(super) fn tasi_uclari(metin: &str) -> Vec<(TasiUc, (f64, f64))> {
	let mut uclar = Vec::new();
	if let Some((uc, _)) = move_oku(metin) { uclar.extend([(TasiUc::Bas, uc[0]), (TasiUc::Son, uc[1])]); }
	if let Some(org) = nokta_oku(metin, "org") { uclar.push((TasiUc::Merkez, org)); }
	uclar
}

/// `kaynak`ta aracın yazdığı etiketleri `hedef` satıra aynen geçirir.
pub(super) fn etiketleri_yay(arac: Arac, kaynak: &str, hedef: &str) -> String {
	let adlar: &[&str] = match arac {
		Arac::Olcek => &["fscx", "fscy"],
		Arac::ZDondur => &["frz"],
		Arac::XY => &["frx", "fry"],
		Arac::Clip | Arac::Vektor => &["clip", "iclip"],
		Arac::Tasi | Arac::Perspektif => &[],
	};
	let mut yeni = hedef.to_owned();
	for ad in adlar {
		match ass_tags::etiket_al(kaynak, ad) {
			Some(deger) => yeni = ass_tags::etiket_yaz(&yeni, ad, &deger),
			None if matches!(arac, Arac::Clip | Arac::Vektor) => yeni = ass_tags::etiket_sil(&yeni, ad),
			None => {}
		}
	}
	yeni
}

/// Satırdaki vektör yolu; kırpma yoksa boş yol. Dikdörtgen kırpma dört köşeye açılır.
pub(super) fn yol_oku(metin: &str) -> Result<Vec<Dugum>, String> {
	let Some(deger) = ass_tags::etiket_al(metin, "clip").or_else(|| ass_tags::etiket_al(metin, "iclip")) else { return Ok(Vec::new()) };
	if let Ok(Some((r, _))) = clip_dik_oku(metin) {
		return Ok(vec![Dugum::Tasi((r.0, r.1)), Dugum::Cizgi((r.2, r.1)), Dugum::Cizgi((r.2, r.3)), Dugum::Cizgi((r.0, r.3))]);
	}
	yol::coz(&deger).ok_or_else(|| "Bu kırpma yolu yalnız Sürükle kipinde düzenlenebilir".into())
}

pub(super) fn yol_yaz(metin: &str, dugumler: &[Dugum], iclip: bool) -> String {
	let yalin = ass_tags::etiket_sil(&ass_tags::etiket_sil(metin, "clip"), "iclip");
	if dugumler.is_empty() { return yalin; }
	ass_tags::etiket_yaz(&yalin, if iclip { "iclip" } else { "clip" }, &yol::yaz(dugumler))
}

/// Tıklama kipleri. `yakin` betik biriminde isabet payıdır; `None`: değişiklik yok.
pub(super) fn vektor_tikla(metin: &str, kip: VektorKip, p: (f64, f64), yakin: f64, iclip: bool) -> Result<Option<String>, String> {
	let mut dugumler = yol_oku(metin)?;
	Ok(vektor_isle(&mut dugumler, kip, p, yakin).then(|| yol_yaz(metin, &dugumler, iclip)))
}

/// Tıklamayı yola uygular (vektör kırpma ve ASSDraw ortak); `false`: isabet yok.
pub(super) fn vektor_isle(dugumler: &mut Vec<Dugum>, kip: VektorKip, p: (f64, f64), yakin: f64) -> bool {
	match kip {
		VektorKip::Cizgi | VektorKip::Egri => yol::ekle(dugumler, p, kip == VektorKip::Egri),
		VektorKip::Donustur | VektorKip::Ekle => {
			let Some((sira, t, _)) = yol::en_yakin(dugumler, p).filter(|&(.., d)| d <= yakin) else { return false };
			if kip == VektorKip::Ekle { yol::araya_ekle(dugumler, sira, t); } else { yol::donustur(dugumler, sira); }
		}
		VektorKip::Sil => {
			let uzaklik = |d: &Dugum| { let q = d.son(); (q.0 - p.0).hypot(q.1 - p.1) };
			let Some((i, _)) = dugumler.iter().map(uzaklik).enumerate().filter(|&(_, d)| d <= yakin).min_by(|a, b| a.1.total_cmp(&b.1)) else { return false };
			yol::sil(dugumler, i);
		}
		VektorKip::Surukle | VektorKip::Serbest | VektorKip::SerbestYumusak => return false,
	}
	true
}

/// `16:9`, `1920x1080` ya da `2.39`.
pub(super) fn oran_coz(metin: &str) -> Option<f32> {
	let metin = metin.trim().replace(',', ".");
	let oran = match metin.split_once([':', '/', 'x', 'X']) {
		Some((g, y)) => g.trim().parse::<f32>().ok()? / y.trim().parse::<f32>().ok()?,
		None => metin.parse().ok()?,
	};
	(0.5..=5.0).contains(&oran).then_some(oran)
}

impl GridApp {
	/// Satırın betik koordinatındaki yeri (Aegisub `GetLinePosition`).
	fn satir_yeri(&self, i: usize) -> (f64, f64) {
		let satir = &self.rows[i];
		if let Some(p) = nokta_oku(&satir.text, "pos").or_else(|| nokta_oku(&satir.text, "move")) { return p; }
		let (gen, yuk) = self.script_size().unwrap_or((384, 288));
		let stil: Vec<i32> = self.stiller.iter().find(|stil| stil.name.trim() == satir.stil.trim())
			.map(|stil| stil.margins.split(',').map(|k| k.trim().parse().unwrap_or(0)).collect()).unwrap_or_default();
		let kenar = |k: usize| f64::from(if satir.kenarlar[k] != 0 { satir.kenarlar[k] } else { stil.get(k).copied().unwrap_or(0) });
		let hiza = ass_tags::etiket_al(&satir.text, "an").and_then(|v| v.trim().parse().ok())
			.filter(|h| (1..=9).contains(h)).unwrap_or_else(|| self.satir_hiza(i));
		let (gen, yuk) = (f64::from(gen), f64::from(yuk));
		(match (hiza - 1) % 3 { 0 => kenar(0), 1 => (gen + kenar(0) - kenar(1)) / 2.0, _ => gen - kenar(1) },
			match (hiza - 1) / 3 { 0 => yuk - kenar(2), 1 => yuk / 2.0, _ => kenar(2) })
	}

	/// Artı imleçte çift tık: etkin satır tıklanan yere gelir, diğer seçililer aynı kadar kayar.
	pub(super) fn satirlari_konumla(&mut self, hedef: (f64, f64)) {
		let Some(aktif) = self.secili else { self.note = "Önce bir satır seç".into(); return };
		let yer = self.satir_yeri(aktif);
		let d = (hedef.0 - yer.0, hedef.1 - yer.1);
		let yerler: Vec<_> = (0..self.rows.len()).map(|i| self.satir_yeri(i)).collect();
		self.secilileri_duzenle("Konum değişti", |i, satir| satir.metin = konum_kaydir(&satir.metin, d, yerler[i], true));
	}

	/// Seçili satırlarda `\pos` ile `\move` arasında geçer; araç açık kalır.
	pub(super) fn secilide_move_cevir(&mut self) {
		let yerler: Vec<_> = (0..self.rows.len()).map(|i| self.satir_yeri(i)).collect();
		if !self.secilileri_duzenle("\\pos ↔ \\move", |i, satir| satir.metin = move_cevir(&satir.metin, yerler[i], satir.son - satir.bas)) { return; }
		if let (Some(i), Some(arac)) = (self.secili, self.typeset.as_ref().map(|t| t.arac)) {
			let (sw, sh) = self.script_size().unwrap_or((384, 288));
			let mut yeni = Typeset::yeni(i, self.rows[i].text.clone(), sw, sh);
			yeni.arac = arac;
			self.typeset = Some(yeni);
		}
	}

	/// Görsel aracın sonucunu yazar; birden çok satır seçiliyse hepsine uygular.
	pub(super) fn typeset_yay(&mut self, aktif: usize, yeni: String) {
		let satirlar = self.selected_rows();
		let arac = self.typeset.as_ref().map(|t| t.arac);
		let Some(arac) = arac.filter(|&arac| satirlar.len() > 1 && satirlar.contains(&aktif) && arac != Arac::Perspektif) else {
			self.typeset_uygula(aktif, yeni);
			return;
		};
		let eski = self.rows[aktif].text.clone();
		let yer = |metin: &str| nokta_oku(metin, "pos").or_else(|| nokta_oku(metin, "move"));
		let once = self.satir_yeri(aktif);
		let sonra = yer(&yeni).unwrap_or(once);
		// Yalnız bitiş ya da merkez sürüklendiyse diğer satırlar yerinde kalır.
		let d = (sonra.0 - yer(&eski).unwrap_or(once).0, sonra.1 - yer(&eski).unwrap_or(once).1);
		let yerler: Vec<_> = (0..self.rows.len()).map(|i| self.satir_yeri(i)).collect();
		let kip = self.typeset.as_ref().map(|t| t.vektor_kip).unwrap_or_default();
		let tamam = self.secilileri_duzenle("Görsel araç uygulandı", |i, satir| {
			if i == aktif { satir.metin.clone_from(&yeni); }
			else if arac != Arac::Tasi { satir.metin = etiketleri_yay(arac, &yeni, &satir.metin); }
			else if d != (0.0, 0.0) { satir.metin = konum_kaydir(&satir.metin, d, yerler[i], false); }
		});
		if !tamam { return; }
		// Toplu düzenleme belgeyi yeniler; araç açık kalsın.
		let (sw, sh) = self.script_size().unwrap_or((384, 288));
		let mut yeni_durum = Typeset::yeni(aktif, yeni, sw, sh);
		yeni_durum.arac = arac;
		yeni_durum.vektor_kip = kip;
		self.typeset = Some(yeni_durum);
	}

	/// Araç kapalıyken videonun üstündeki artı imleç ve koordinatı.
	pub(super) fn arti_imlec(&mut self, ui: &mut egui::Ui, yanit: &egui::Response, kare: egui::Rect, betik: (i32, i32)) {
		let Some(fare) = yanit.hover_pos() else { return };
		let oran = (fare - kare.min) / kare.size();
		let nokta = (f64::from(oran.x) * f64::from(betik.0), f64::from(oran.y) * f64::from(betik.1));
		let ciz = ui.painter().with_clip_rect(kare.intersect(ui.clip_rect()));
		for (kalinlik, renk) in [(3.0, Color32::from_black_alpha(120)), (1.0, Color32::WHITE)] {
			ciz.hline(kare.x_range(), fare.y, egui::Stroke::new(kalinlik, renk));
			ciz.vline(fare.x, kare.y_range(), egui::Stroke::new(kalinlik, renk));
		}
		let yazi = ciz.layout_no_wrap(format!("{:.0},{:.0}", nokta.0, nokta.1), egui::FontId::proportional(13.0), Color32::WHITE);
		// Etiket görünen alandan taşacaksa imlecin öbür yanına geçer.
		let alan = ciz.clip_rect();
		let x = if fare.x + yazi.size().x + 14.0 > alan.right() { fare.x - yazi.size().x - 8.0 } else { fare.x + 8.0 };
		let y = if fare.y - yazi.size().y - 8.0 < alan.top() { fare.y + 8.0 } else { fare.y - yazi.size().y - 6.0 };
		let kutu = egui::Rect::from_min_size(egui::pos2(x, y), yazi.size());
		ciz.rect_filled(kutu.expand(3.0), 3.0, Color32::from_black_alpha(170));
		ciz.galley(kutu.min, yazi, Color32::WHITE);
		if yanit.double_clicked() { self.satirlari_konumla(nokta); }
	}

	pub(super) fn arti_sec(&mut self) {
		self.ek.arti_gizli = self.typeset.is_none() && !self.ek.arti_gizli;
		self.typeset = None;
	}

	pub(super) fn vektor_kipi_sec(&mut self, kip: VektorKip) {
		self.gorsel_arac(Arac::Vektor);
		if let Some(t) = self.typeset.as_mut() { t.vektor_kip = kip; }
	}

	pub(super) fn oran_ac(&mut self) {
		let Some(video) = &self.video else { return };
		let oran = video.preview_ratio.unwrap_or(video.w as f32 / video.hgt.max(1) as f32);
		self.ek.oran = Some(format!("{oran:.3}"));
	}

	pub(super) fn oran_penceresi(&mut self, ctx: &egui::Context) {
		let Some(mut metin) = self.ek.oran.take() else { return };
		let (mut acik, mut uygula) = (true, false);
		let oran = oran_coz(&metin);
		pencere(ctx, "Özel en-boy oranı", &mut acik).resizable(false).show(ctx, |ui| {
			ui.label("Oran ya da boyut yaz: 2.39, 16:9, 1920x1080");
			let yanit = ui.add(TextEdit::singleline(&mut metin).desired_width(160.0));
			pencereler::ilk_odak(ui, &yanit);
			uygula = yanit.lost_focus() && ui.input(|girdi| girdi.key_pressed(egui::Key::Enter));
			if oran.is_none() { ui.colored_label(ui.visuals().error_fg_color, "0.5 ile 5 arasında bir oran gerekli"); }
			uygula |= ui.add_enabled(oran.is_some(), egui::Button::new("Uygula")).clicked();
		});
		match (uygula, oran, self.video.as_mut()) {
			(true, Some(oran), Some(video)) => video.preview_ratio = Some(oran),
			_ if acik => self.ek.oran = Some(metin),
			_ => {}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn yardimci_tuslar_ve_move_cevirme() {
		assert_eq!(tek_eksen(egui::vec2(5.0, -9.0)), egui::vec2(0.0, -9.0));
		assert_eq!(adima_otur(44.0, 30.0), 30.0);
		assert_eq!(olcek_yaz("a", [Some(110.0), None], true), r"{\fscx100.0}a");
		let hareketli = move_cevir(r"{\pos(10,20)}a", (10.0, 20.0), 1500);
		assert_eq!(hareketli, r"{\move(10,20,10,20,0,1500)}a");
		assert_eq!(move_cevir(&hareketli, (0.0, 0.0), 1), r"{\pos(10,20)}a");
	}

	#[test]
	fn konum_pos_move_ve_merkezi_kaydirir() {
		assert_eq!(konum_kaydir("a", (5.0, -5.0), (100.0, 200.0), true), r"{\pos(105,195)}a");
		assert_eq!(konum_kaydir(r"{\move(0,0,10,10,100,500)\org(5,5)}a", (1.0, 2.0), (0.0, 0.0), true), r"{\move(1,2,11,12,100,500)\org(6,7)}a");
		assert_eq!(konum_kaydir(r"{\pos(1.5,2)\org(5,5)}a", (1.0, 0.0), (0.0, 0.0), false), r"{\pos(2.5,2)\org(5,5)}a");
		assert_eq!(uc_tasi(r"{\move(0,0,10,10)}a", TasiUc::Son, (7.0, 8.0)), r"{\move(0,0,7,8)}a");
		assert_eq!(tasi_uclari(r"{\move(0,0,10,10)\org(1,2)}a").len(), 3);
	}

	#[test]
	fn arac_diger_satirlara_yayilir() {
		assert_eq!(etiketleri_yay(Arac::Olcek, r"{\fscx50\fscy60\pos(1,1)}a", r"{\fscx10}b"), r"{\fscx50\fscy60}b");
		assert_eq!(etiketleri_yay(Arac::Clip, r"{\iclip(1,2,3,4)}a", r"{\clip(0,0,9,9)}b"), r"{\iclip(1,2,3,4)}b");
	}

	#[test]
	fn vektor_kipleri() {
		let tikla = |metin: &str, kip, p| vektor_tikla(metin, kip, p, 2.0, false).unwrap();
		let a = tikla("x", VektorKip::Cizgi, (0.0, 0.0)).unwrap();
		let b = tikla(&a, VektorKip::Cizgi, (10.0, 0.0)).unwrap();
		let c = tikla(&b, VektorKip::Cizgi, (10.0, 10.0)).unwrap();
		assert_eq!(c, r"{\clip(m 0 0 l 10 0 10 10)}x");
		assert_eq!(tikla(&c, VektorKip::Ekle, (5.0, 1.0)).unwrap(), r"{\clip(m 0 0 l 5 0 10 0 10 10)}x");
		assert_eq!(tikla(&c, VektorKip::Sil, (10.0, 1.0)).unwrap(), r"{\clip(m 0 0 l 10 10)}x");
		assert_eq!(tikla(&c, VektorKip::Donustur, (50.0, 50.0)), None);
		assert_eq!(tikla(r"{\clip(0,0,9,9)}x", VektorKip::Sil, (0.0, 0.0)).unwrap(), r"{\clip(m 9 0 l 9 9 0 9)}x");
	}

	#[test]
	fn oran_yazimlari() {
		assert_eq!(oran_coz("2,35"), Some(2.35));
		assert_eq!(oran_coz("1920x1080"), Some(16.0 / 9.0));
		assert_eq!(oran_coz("4:3"), Some(4.0 / 3.0));
		for bozuk in ["", "4:0", "9", "abc"] { assert_eq!(oran_coz(bozuk), None); }
	}
}

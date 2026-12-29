//! Perspektif aracının kipleri: dış düzlem, kilit, 3B ızgara ve `\org` seçimi.

use super::*;
use crate::perspective::{solve_quad, Izdusum, Merkez, Sekil, Transform, Tuslar, Tut};
use crate::visual_geom::{ass_to_ekran, Esleme};

type Nokta = (f64, f64);

/// ASS'nin kamera uzaklığı.
pub(super) const EKRAN_Z: f64 = 312.5;
const DIS: &str = "Tool/Visual/Perspective/Outer";
const KILIT: &str = "Tool/Visual/Perspective/Outer Locked";
const IZGARA: &str = "Tool/Visual/Perspective/Grid";
const MERKEZ: &str = "Tool/Visual/Perspective/Org Mode";

/// (ayardaki değer, ad, açıklama); değerler Aegisub ile aynıdır.
const MERKEZLER: [(i64, &str, &str); 3] = [
	(0, "\\org ortada", "\\org dörtgenin ortasına konur"),
	(16, "\\fax'sız", "Olabildiğince \\fax gerektirmeyen \\org yeri seçilir"),
	(32, "\\org'u koru", "Satırdaki \\org korunur; üçgen tutamaçla taşınır"),
];

pub(super) struct PerspectiveEdit {
	pub sekil: Sekil,
	pub org: Nokta,
	pub size: Nokta,
	pub anchor: Nokta,
	/// Metnin ölçeği; ızgara aralığı satır yüksekliğine göre seçilir.
	pub olcek: Nokta,
	pub text: String,
	/// Tutulan nokta ile sürükleme başındaki şekil ve merkez.
	pub drag: Option<(Tut, Nokta, Sekil, Nokta)>,
}

fn kilit() -> Option<bool> { ayarlar::acik(DIS).then(|| ayarlar::acik(KILIT)) }

impl PerspectiveEdit {
	/// `p`ye (ekran) en yakın tutamaç.
	fn bul(&self, p: egui::Pos2, e: &Esleme) -> Option<Tut> {
		self.tutamaclar(e).into_iter().map(|(tut, yer)| (tut, yer.distance(p))).filter(|&(_, d)| d <= 24.0)
			.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(tut, _)| tut)
	}

	fn tutamaclar(&self, e: &Esleme) -> Vec<(Tut, egui::Pos2)> {
		let mut hepsi: Vec<Tut> = (0..4).map(Tut::Ic).collect();
		if ayarlar::acik(DIS) { hepsi.extend((0..4).map(Tut::Dis)); }
		if ayarlar::sayi(MERKEZ) == 32 { hepsi.push(Tut::Merkez); }
		hepsi.push(Tut::Orta);
		hepsi.into_iter().filter_map(|tut| Some((tut, ekranda(self.sekil.tutamac(tut, self.org)?, e)))).collect()
	}

	/// Düzlem sonradan açılınca eski pay ufku aşıyorsa sığana kadar daraltılır.
	pub fn duzlemi_sigdir(&mut self) {
		if self.drag.is_none() && ayarlar::acik(DIS) && self.sekil.dis().is_none() { self.sekil = Sekil::yeni(self.sekil.ic, None); }
	}

	pub fn basla(&mut self, p: egui::Pos2, e: &Esleme) {
		self.drag = self.bul(p, e).map(|tut| (tut, crate::visual_geom::ekran_to_ass(p.x, p.y, e), self.sekil, self.org));
	}

	/// İmleç `p`deyken satırın yeni metni. `Some(None)`: şekil değişti, metin aynı.
	pub fn surukle(&mut self, p: Nokta, tuslar: egui::Modifiers, metin: &str) -> Option<Option<String>> {
		let (tut, tutulan, sekil, org) = self.drag?;
		let d = (p.0 - tutulan.0, p.1 - tutulan.1);
		let tus = Tuslar { shift: tuslar.shift, ctrl: tuslar.command, alt: tuslar.alt };
		let yeni = sekil.surukle(tut, d, kilit(), tus)?;
		let org = if tut == Tut::Merkez { (org.0 + d.0, org.1 + d.1) } else { org };
		// Kilitli düzlemin boyu değişince metne dokunulmaz.
		if yeni.ic == sekil.ic && tut != Tut::Merkez {
			self.sekil = yeni;
			return Some(None);
		}
		let merkez = match ayarlar::sayi(MERKEZ) { 16 => Merkez::Faxsiz, 32 => Merkez::Koru(org), _ => Merkez::Orta };
		let donusum = solve_quad(yeni.ic, self.size, self.anchor, EKRAN_Z, merkez)?;
		self.sekil = yeni;
		self.org = donusum.origin;
		self.olcek = donusum.scale;
		Some(Some(perspective_text(metin, donusum)))
	}

	/// Çift tık: etkin dörtgenin en yakın köşesi imlece gelir.
	pub fn cift_tik(&mut self, p: Nokta, metin: &str) -> Option<String> {
		let dista = kilit() == Some(false);
		let (tut, yer) = (0..4).map(|i| if dista { Tut::Dis(i) } else { Tut::Ic(i) })
			.filter_map(|tut| Some((tut, self.sekil.tutamac(tut, self.org)?)))
			.min_by(|a, b| (a.1.0 - p.0).hypot(a.1.1 - p.1).total_cmp(&(b.1.0 - p.0).hypot(b.1.1 - p.1)))?;
		self.drag = Some((tut, yer, self.sekil, self.org));
		let yeni = self.surukle(p, egui::Modifiers::NONE, metin);
		self.drag = None;
		yeni.flatten()
	}

	/// Hatırlanacak dış düzlem.
	pub fn duzlem(&self) -> Option<[Nokta; 4]> { self.sekil.dis().filter(|_| ayarlar::acik(DIS)) }

	pub fn ciz(&self, ciz: &egui::Painter, e: &Esleme) {
		let renk = Color32::from_rgb(110, 190, 255);
		if ayarlar::acik(IZGARA) { self.izgara(ciz, e); }
		let ic = self.sekil.ic.map(|q| ekranda(q, e));
		for i in 0..4 { ciz.line_segment([ic[i], ic[(i + 1) % 4]], egui::Stroke::new(1.5, renk)); }
		if let Some(dis) = self.duzlem() {
			let dis = dis.map(|q| ekranda(q, e));
			for i in 0..4 { ciz.extend(egui::Shape::dashed_line(&[dis[i], dis[(i + 1) % 4]], egui::Stroke::new(1.5, renk), 6.0, 5.0)); }
		}
		for (tut, yer) in self.tutamaclar(e) {
			match tut {
				Tut::Ic(_) => { ciz.circle_filled(yer, 6.0, renk); }
				Tut::Dis(_) => { ciz.circle(yer, 5.0, Color32::from_black_alpha(140), egui::Stroke::new(2.0, renk)); }
				Tut::Orta | Tut::Merkez => {
					let dolgu = if tut == Tut::Orta { renk } else { Color32::from_rgb(255, 200, 90) };
					let ucgen = [(0.0, -8.0), (7.5, 5.0), (-7.5, 5.0)].map(|(x, y)| yer + egui::vec2(x, y));
					ciz.add(egui::Shape::convex_polygon(ucgen.to_vec(), dolgu, egui::Stroke::new(1.0, Color32::BLACK)));
				}
			}
		}
	}

	/// Metnin düzleminde, ortadan dışa solan ızgara; aralık satır yüksekliğinin dörtte biridir.
	fn izgara(&self, ciz: &egui::Painter, e: &Esleme) {
		const YARI: i32 = 15;
		const PARCA: i32 = 8;
		let Some(duzlem) = Izdusum::yeni(self.sekil.ic) else { return };
		let (g, y) = (self.size.0 * self.olcek.0, self.size.1 * self.olcek.1);
		let adim = (y / 4.0 / g.max(1e-6), 0.25);
		for i in -YARI..=YARI {
			let kenar = 1.0 - 0.9 * i.abs() as f32 / YARI as f32;
			for yatay in [false, true] {
				let nokta = |k: i32| {
					let (sabit, giden) = (f64::from(i), f64::from(k) * f64::from(YARI + 1) / f64::from(PARCA));
					let (a, b) = if yatay { (giden, sabit) } else { (sabit, giden) };
					duzlem.ekrana((0.5 + a * adim.0, 0.5 + b * adim.1)).map(|q| ekranda(q, e))
				};
				for k in -PARCA..PARCA {
					let (Some(a), Some(b)) = (nokta(k), nokta(k + 1)) else { continue };
					let solma = 1.0 - (k as f32 + 0.5).abs() / PARCA as f32;
					let kalinlik = if i == 0 { 1.8 } else { 1.0 };
					ciz.line_segment([a, b], egui::Stroke::new(kalinlik, Color32::WHITE.gamma_multiply(0.75 * kenar * solma)));
				}
			}
		}
	}
}

fn ekranda(p: Nokta, e: &Esleme) -> egui::Pos2 { ass_to_ekran(p.0, p.1, e).into() }

pub(super) fn perspective_text(text: &str, transform: Transform) -> String {
	let mut result = text.to_owned();
	let yaz = |deger: f64, hane: usize| {
		let metin = format!("{deger:.hane$}");
		// `-0.0000` yazılmasın.
		if metin.trim_start_matches(['-', '0', '.']).is_empty() { "0".into() } else { metin }
	};
	let pos = transform.position;
	let org = transform.origin;
	for (name, value) in [
		("pos", format!("({:.3},{:.3})", pos.0, pos.1)),
		("org", format!("({:.3},{:.3})", org.0, org.1)),
		("fscx", format!("{:.4}", transform.scale.0 * 100.0)),
		("fscy", format!("{:.4}", transform.scale.1 * 100.0)),
		("frx", yaz(transform.rotation[0], 4)),
		("fry", yaz(transform.rotation[1], 4)),
		("frz", yaz(transform.rotation[2], 4)),
		("fax", yaz(transform.shear, 6)),
		("fay", "0".into()),
	] {
		result = ass_tags::etiket_yaz(&result, name, &value);
	}
	result
}

/// Araç çubuğundaki kip düğmeleri; hata metni döner.
pub(super) fn kip_cubugu(ui: &mut egui::Ui) -> Option<String> {
	let mut sonuc = Ok(());
	let acik = ayarlar::acik(DIS);
	for (ad, etiket, aciklama, etkin) in [
		(DIS, "Dış düzlem", "Metnin çevresindeki düzlemi de göster", true),
		(KILIT, "Dışı kilitle", "Kapalıyken metin düzlemin içinde boyutlanır. Açıkken dış dörtgen metne uyar, köşeleri yalnız kendi boyunu değiştirir", acik),
		(IZGARA, "Izgara", "Metnin düzleminde 3B ızgara göster", true),
	] {
		let dugme = egui::Button::selectable(ayarlar::acik(ad), etiket);
		if ui.add_enabled(etkin, dugme).on_hover_text(aciklama).clicked() { sonuc = ayarlar::cevir(ad).map(|_| ()); }
	}
	let onceki = ayarlar::sayi(MERKEZ);
	let mut kip = onceki;
	let adi = MERKEZLER.iter().find(|m| m.0 == kip).map_or("", |m| m.1);
	egui::ComboBox::from_id_salt("perspektif-merkez").selected_text(adi).show_ui(ui, |ui| {
		for (deger, ad, aciklama) in MERKEZLER { ui.selectable_value(&mut kip, deger, ad).on_hover_text(aciklama); }
	});
	if kip != onceki { sonuc = ayarlar::yaz(MERKEZ, &kip.to_string()).and_then(|()| ayarlar::kaydet()); }
	ui.weak("?").on_hover_text("Shift: düzlemin eksenine uy · Ctrl: ortaya göre bakışık · Ctrl+Alt: köşegende\nÇift tık: en yakın köşeyi imlece getir");
	sonuc.err()
}

impl GridApp {
	/// Menü/kısayol: kipi değiştirir ve aracı açar.
	pub(super) fn perspektif_kipi(&mut self, kip: PerspektifKip) {
		self.gorsel_arac(Arac::Perspektif);
		if self.typeset.is_none() { return; }
		let (ad, etiket) = match kip {
			PerspektifKip::Dis => (DIS, "Dış düzlem"),
			PerspektifKip::Kilit => (KILIT, "Dış düzlem kilidi"),
			PerspektifKip::Izgara => (IZGARA, "Perspektif ızgarası"),
			PerspektifKip::Merkez(_) | PerspektifKip::Sonraki => {
				let simdi = ayarlar::sayi(MERKEZ);
				let sira = match kip {
					PerspektifKip::Merkez(sira) => sira,
					_ => (MERKEZLER.iter().position(|m| m.0 == simdi).unwrap_or(0) + 1) % MERKEZLER.len(),
				};
				let (deger, ad, _) = MERKEZLER[sira];
				self.note = match ayarlar::yaz(MERKEZ, &deger.to_string()).and_then(|()| ayarlar::kaydet()) {
					Ok(()) => format!("Perspektif: {ad}"),
					Err(hata) => hata,
				};
				return;
			}
		};
		self.ayar_cevir(ad, etiket);
	}
}

#[derive(Clone, Copy)]
pub(super) enum PerspektifKip { Dis, Kilit, Izgara, Merkez(usize), Sonraki }

extern "C" {
	fn velnosub_abi_extradata_get(h: c_int, satir: c_int, ad: *const c_char, veri: *mut std::ffi::c_void,
		al: unsafe extern "C" fn(*mut std::ffi::c_void, *const c_char)) -> c_int;
	fn velnosub_abi_extradata_set(h: c_int, satir: c_int, ad: *const c_char, deger: *const c_char) -> c_int;
}

/// Aegisub ile aynı ek veri adı; iki düzenleyici birbirinin düzlemini okur.
const DUZLEM_ADI: &CStr = c"_aegi_perspective_ambient_plane";

fn duzlem_metni(duzlem: [Nokta; 4]) -> String {
	duzlem.map(|(x, y)| format!("{x:.2};{y:.2}")).join("|")
}

fn duzlem_coz(metin: &str) -> Option<[Nokta; 4]> {
	let koseler: Vec<Nokta> = metin.split('|').map_while(|kose| {
		let (x, y) = kose.split_once(';')?;
		let (x, y) = (x.parse::<f64>().ok()?, y.parse::<f64>().ok()?);
		(x.is_finite() && y.is_finite()).then_some((x, y))
	}).collect();
	(metin.split('|').count() == 4).then(|| koseler.try_into().ok()).flatten()
}

/// Dosyada satıra kayıtlı dış düzlem.
pub(super) fn duzlem_oku(h: c_int, satir: usize) -> Option<[Nokta; 4]> {
	unsafe extern "C" fn al(veri: *mut std::ffi::c_void, metin: *const c_char) {
		*veri.cast::<String>() = CStr::from_ptr(metin).to_string_lossy().into_owned();
	}
	let mut metin = String::new();
	unsafe { velnosub_abi_extradata_get(h, satir as c_int, DUZLEM_ADI.as_ptr(), (&mut metin as *mut String).cast(), al) };
	duzlem_coz(&metin)
}

pub(super) fn duzlem_yaz(h: c_int, satir: usize, duzlem: [Nokta; 4]) -> Result<(), String> {
	let metin = CString::new(duzlem_metni(duzlem)).map_err(|hata| hata.to_string())?;
	super::komutlar::abi(unsafe { velnosub_abi_extradata_set(h, satir as c_int, DUZLEM_ADI.as_ptr(), metin.as_ptr()) })
}

#[cfg(test)]
mod duzlem_testleri {
	use super::*;

	#[test]
	fn duzlem_aegisub_bicimiyle_gidip_gelir() {
		let duzlem = [(10.0, 20.5), (300.25, 20.0), (310.0, 200.0), (-5.0, 210.0)];
		let metin = duzlem_metni(duzlem);
		assert_eq!(metin, "10.00;20.50|300.25;20.00|310.00;200.00|-5.00;210.00");
		assert_eq!(duzlem_coz(&metin), Some(duzlem));
		for bozuk in ["", "1;2|3;4|5;6", "1;2|3;4|5;6|7", "1;2|3;4|5;6|7;8|9;10"] {
			assert_eq!(duzlem_coz(bozuk), None, "{bozuk}");
		}
	}
}

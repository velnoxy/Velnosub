//! Dokunmatik klavye köprüsü: klavye metni düzenler (imleci taşır, parçayı
//! değiştirir), egui ise tuş olayı bekler. İkisi arasındaki çeviri buradadır.

use std::collections::VecDeque;

use eframe::egui::{self, text::{CCursor, CCursorRange}, Id, TextEdit};

/// Klavyenin tek düzenlemesi. Konumlar Unicode karakter sayısıdır.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Is {
	/// Değişecek parça; `None`: alan bilinmiyor, imlecin yerine yazılır.
	pub parca: Option<(usize, usize)>,
	pub metin: String,
	pub secim: (usize, usize),
	pub sira: i32,
}

#[derive(Default)]
pub(crate) struct Kuyruk {
	/// Java'dan harf harf gelen, sıradaki işin metni.
	#[cfg_attr(not(target_os = "android"), allow(dead_code))]
	pub yazi: String,
	pub isler: VecDeque<Is>,
	/// Metin olayı işlendikten sonra konacak seçim.
	sonra: Option<(Id, (usize, usize))>,
	/// Uygulanan son işin sırası; Java bundan eski durumu yok sayar.
	islenen: i32,
}

/// Klavyeye bildirilen durum.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Durum {
	pub alan: i32,
	pub metin: String,
	pub secim: (usize, usize),
	pub sira: i32,
}

fn sec(ctx: &egui::Context, id: Id, (bas, son): (usize, usize)) {
	if let Some(mut durum) = TextEdit::load_state(ctx, id) {
		durum.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(bas), CCursor::new(son))));
		durum.store(ctx, id);
	}
}

impl Kuyruk {
	/// Kare başında çağrılır; karede en çok bir metin değişikliği uygulanır,
	/// çünkü imleç egui'ye yalnız kareler arasında verilebilir. `true`: yeni kare gerekir.
	pub fn uygula(&mut self, ctx: &egui::Context, olaylar: &mut Vec<egui::Event>) -> bool {
		let odak = ctx.memory(|bellek| bellek.focused()).filter(|&id| TextEdit::load_state(ctx, id).is_some());
		if let Some((id, secim)) = self.sonra.take() {
			if odak == Some(id) { sec(ctx, id, secim); }
		}
		while let Some(is) = self.isler.pop_front() {
			self.islenen = is.sira;
			let Some(id) = odak else { continue };
			let Some((bas, son)) = is.parca else {
				super::pencereler::klavye_olaylari(&is.metin, olaylar);
				break;
			};
			if bas == son && is.metin.is_empty() {
				sec(ctx, id, is.secim);
				continue;
			}
			sec(ctx, id, (bas, son));
			if is.metin.is_empty() {
				olaylar.extend([true, false].map(|pressed| egui::Event::Key {
					key: egui::Key::Backspace, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE,
				}));
			} else {
				super::pencereler::klavye_olaylari(&is.metin, olaylar);
			}
			let uc = bas + is.metin.chars().count();
			// Satır sonu `\N`ye dönüşüp uzar; imlecin yerini orada metin kutusu belirler.
			if is.secim != (uc, uc) && !is.metin.contains('\n') { self.sonra = Some((id, is.secim)); }
			break;
		}
		!self.isler.is_empty() || self.sonra.is_some()
	}

	/// Kare sonunda odaktaki metin alanı; ara durumda `None`.
	pub fn durum(&self, ctx: &egui::Context) -> Option<Durum> {
		if self.sonra.is_some() { return None; }
		let bos = Durum { sira: self.islenen, ..Durum::default() };
		let odak = ctx.memory(|bellek| bellek.focused());
		let olay = ctx.output(|cikti| cikti.events.iter().rev().find_map(|olay| olay.widget_info().current_text_value.clone()));
		let Some(id) = odak else { return Some(bos) };
		let Some(secim) = TextEdit::load_state(ctx, id).and_then(|durum| durum.cursor.char_range()) else { return Some(bos) };
		let anahtar = Id::unique("klavye-metni");
		if let Some(metin) = olay {
			// `metin_bildir` aynı karede kesin metni yazdıysa o geçerlidir.
			let kare = ctx.cumulative_pass_nr();
			ctx.data_mut(|veri| {
				let kesin = veri.get_temp::<(Id, String, u64)>(anahtar).is_some_and(|(eski, _, no)| eski == id && no == kare);
				if !kesin { veri.insert_temp(anahtar, (id, metin, kare)); }
			});
		}
		let metin = ctx.data(|veri| veri.get_temp::<(Id, String, u64)>(anahtar)).filter(|(eski, ..)| *eski == id);
		let Some((_, metin, _)) = metin else { return Some(bos) };
		let uzunluk = metin.chars().count();
		let aralik = secim.as_sorted_char_range();
		Some(Durum {
			alan: (id.value() as i32).max(1), metin, sira: self.islenen,
			secim: (aralik.start.0.min(uzunluk), aralik.end.0.min(uzunluk)),
		})
	}
}

/// Klavye geri tuşuyla kapatılınca kutu odakta kalır; egui klavyeyi yeniden
/// istemez. Odaktaki metin kutusuna her dokunuşta `true`.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn klavye_istensin(ctx: &egui::Context) -> bool {
	// `ime` yalnız odakta yazılabilir bir metin kutusu varken doludur.
	if ctx.output(|cikti| cikti.ime.is_none()) { return false; }
	ctx.memory(|bellek| bellek.focused()).and_then(|id| ctx.read_response(id)).is_some_and(|yanit| yanit.clicked())
}

/// egui her odak isteğinde (metne basılı tutarken her karede) klavyenin yeniden
/// başlatılmasını ister; Android'de bu, klavyeyi kapatıp açmaktır ve ekranı zıplatır.
/// Klavyeye alan değişikliğini `klavyeye_bildir` haber verdiği için istek silinir.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) struct YenidenBaslatma;

impl egui::Plugin for YenidenBaslatma {
	fn debug_name(&self) -> &'static str { "klavye yeniden başlatma" }

	fn output_hook(&mut self, _ctx: &egui::Context, cikti: &mut egui::FullOutput) {
		if let Some(ime) = &mut cikti.platform_output.ime { ime.should_interrupt_composition = false; }
	}
}

/// Metni olay dışında da değişebilen kutu (etiket düğmesi, `\N`) kesin metnini bildirir.
pub(super) fn metin_bildir(ctx: &egui::Context, id: Id, metin: &str) {
	let kare = ctx.cumulative_pass_nr();
	ctx.data_mut(|veri| veri.insert_temp(Id::unique("klavye-metni"), (id, metin.to_owned(), kare)));
}

/// `konum`daki sözcüğün karakter aralığı; sözcük yoksa yanındaki tek karakter.
pub(super) fn sozcuk(metin: &str, konum: usize) -> (usize, usize) {
	let harfler: Vec<char> = metin.chars().collect();
	// `\N`, `\n` ve `\h` satır sonu ve boşluktur; harfleri sözcüğe katılırsa silince yalın `\` kalır.
	let kacis = |i: usize| i > 0 && harfler[i - 1] == '\\' && matches!(harfler[i], 'N' | 'n' | 'h');
	let harf = |i: usize| harfler.get(i).is_some_and(|h| h.is_alphanumeric() || matches!(h, '\'' | '’' | '_')) && !kacis(i);
	if konum < harfler.len() && kacis(konum) { return (konum - 1, konum + 1); }
	let ic = if harf(konum) || konum == 0 { konum } else { konum - 1 };
	if !harf(ic) { return (ic.min(harfler.len()), (ic + 1).min(harfler.len())); }
	let bas = (0..ic).rev().take_while(|&i| harf(i)).last().unwrap_or(ic);
	let son = (ic..harfler.len()).take_while(|&i| harf(i)).last().unwrap_or(ic) + 1;
	(bas, son)
}

#[cfg(test)]
mod testler {
	use super::*;

	fn kare(ctx: &egui::Context, kuyruk: &mut Kuyruk, metin: &mut String) -> Option<Durum> {
		let mut events = Vec::new();
		kuyruk.uygula(ctx, &mut events);
		let mut durum = None;
		ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
			ui.text_edit_multiline(metin).request_focus();
			durum = kuyruk.durum(ui.ctx());
		}).textures_delta.clear();
		durum
	}

	fn is(parca: (usize, usize), metin: &str, secim: (usize, usize), sira: i32) -> Is {
		Is { parca: Some(parca), metin: metin.into(), secim, sira }
	}

	#[test]
	fn klavye_imleci_tasir_ve_parcayi_degistirir() {
		let (ctx, mut kuyruk, mut metin) = (egui::Context::default(), Kuyruk::default(), String::from("şığ metin"));
		for _ in 0..3 { kare(&ctx, &mut kuyruk, &mut metin); }
		// Boşlukta kaydırma: yalnız imleç; ardından yazılan harf oraya girer.
		kuyruk.isler.extend([is((0, 0), "", (3, 3), 1), is((3, 3), "X", (4, 4), 2)]);
		let durum = kare(&ctx, &mut kuyruk, &mut metin).unwrap();
		assert_eq!((metin.as_str(), durum.secim, durum.sira), ("şığX metin", (4, 4), 2));
		assert_eq!(durum.metin, metin);
		// Sözcük silme ve ortasına imleç konan değişiklik.
		kuyruk.isler.extend([is((4, 10), "", (4, 4), 3), is((0, 4), "abcd", (2, 2), 4)]);
		assert_eq!(kare(&ctx, &mut kuyruk, &mut metin).unwrap().secim, (4, 4));
		assert_eq!(metin, "şığX");
		assert_eq!(kare(&ctx, &mut kuyruk, &mut metin), None, "seçim konmadan durum bildirilmez");
		let durum = kare(&ctx, &mut kuyruk, &mut metin).unwrap();
		assert_eq!((metin.as_str(), durum.secim, durum.sira), ("abcd", (2, 2), 4));
	}

	/// Odaksız kutuda da: sözcük seçilir, parmak kayınca ve kalkınca seçim kalır.
	#[test]
	fn basili_tutmak_odaksiz_kutuda_sozcuk_secer() {
		let (ctx, mut metin, mut saat) = (egui::Context::default(), String::from("bir iğne var"), 0.0);
		let kimlik = super::super::komutlar::metin_kimligi(0);
		let mut yer = egui::Pos2::ZERO;
		let mut kare = |olaylar: Vec<egui::Event>, gecen: f64| {
			saat += gecen;
			let girdi = egui::RawInput { time: Some(saat), events: olaylar,
				screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
			ctx.run_ui(girdi, |ui| {
				let cikis = super::super::pencereler::metin_duzenle(ui, &mut metin, 0, None, |kutu| kutu);
				yer = cikis.galley_pos + cikis.galley.pos_from_cursor(CCursor::new(6)).center().to_vec2();
			}).textures_delta.clear();
			yer
		};
		let yer = { kare(vec![], 0.0); kare(vec![], 0.1) };
		let dokun = |phase, pos| egui::Event::Touch {
			device_id: egui::TouchDeviceId(0), id: egui::TouchId(0), phase, pos, force: None };
		let dugme = |pos, pressed| egui::Event::PointerButton {
			pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
		kare(vec![dokun(egui::TouchPhase::Start, yer), egui::Event::PointerMoved(yer), dugme(yer, true)], 0.1);
		for _ in 0..4 { kare(vec![], 0.4); }
		let kaymis = yer - egui::vec2(20.0, 0.0);
		kare(vec![dokun(egui::TouchPhase::Move, kaymis), egui::Event::PointerMoved(kaymis)], 0.1);
		kare(vec![dokun(egui::TouchPhase::End, kaymis), dugme(kaymis, false), egui::Event::PointerGone], 0.1);
		kare(vec![], 0.1);
		assert_eq!(ctx.memory(|bellek| bellek.focused()), Some(kimlik));
		let secim = TextEdit::load_state(&ctx, kimlik).unwrap().cursor.char_range().unwrap().as_sorted_char_range();
		assert_eq!((secim.start.0, secim.end.0), (4, 8));
	}

	#[test]
	fn odaktaki_kutuya_her_dokunus_klavyeyi_ister() {
		let (ctx, mut metin, mut saat) = (egui::Context::default(), String::from("deneme"), 0.0);
		let mut kare = |olaylar: Vec<egui::Event>| {
			saat += 0.1;
			let girdi = egui::RawInput { time: Some(saat), events: olaylar,
				screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
			let (mut yer, mut istek) = (egui::Pos2::ZERO, false);
			ctx.run_ui(girdi, |ui| {
				yer = ui.text_edit_singleline(&mut metin).rect.center();
				istek = klavye_istensin(ui.ctx());
			}).textures_delta.clear();
			(yer, istek)
		};
		let dugme = |pos, pressed| egui::Event::PointerButton {
			pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
		kare(vec![]);
		let (yer, _) = kare(vec![]);
		// İlk dokunuş odağı verir; klavyeyi o sırada eframe açar.
		kare(vec![egui::Event::PointerMoved(yer), dugme(yer, true)]);
		kare(vec![dugme(yer, false)]);
		for _ in 0..3 {
			kare(vec![egui::Event::PointerMoved(yer), dugme(yer, true)]);
			assert!(kare(vec![dugme(yer, false)]).1);
			assert!(!kare(vec![]).1, "dokunuş yokken klavye istenmez");
		}
		let disari = egui::pos2(390.0, 290.0);
		kare(vec![egui::Event::PointerMoved(disari), dugme(disari, true)]);
		assert!(!kare(vec![dugme(disari, false)]).1);
	}

	#[test]
	fn odak_istegi_klavyeyi_yeniden_baslatmaz() {
		let (ctx, mut metin) = (egui::Context::default(), String::new());
		let mut kare = || {
			let mut cikti = ctx.run_ui(egui::RawInput::default(), |ui| { ui.text_edit_singleline(&mut metin).request_focus(); });
			cikti.textures_delta.clear();
			cikti.platform_output.ime.map(|ime| ime.should_interrupt_composition)
		};
		kare();
		assert_eq!(kare(), Some(true), "egui davranışı değişti; eklenti gerekmeyebilir");
		ctx.add_plugin(YenidenBaslatma);
		for _ in 0..3 { assert_eq!(kare(), Some(false)); }
	}

	#[test]
	fn basili_tutulan_sozcuk() {
		assert_eq!(sozcuk("bir iğne var", 6), (4, 8));
		assert_eq!(sozcuk("bir iğne", 8), (4, 8));
		assert_eq!(sozcuk("bir", 0), (0, 3));
		assert_eq!(sozcuk("a  b", 2), (1, 2));
		assert_eq!(sozcuk("", 0), (0, 0));
		assert_eq!(sozcuk("bir\\Niki", 6), (5, 8));
		assert_eq!(sozcuk("bir\\Niki", 4), (3, 5));
	}
}

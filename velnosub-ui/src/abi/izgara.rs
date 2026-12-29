//! Altyazı satır listesi: Aegisub seçim kuralları, gruplar, etiket gizleme,
//! CPS sütunu ve ayarlardaki renkler.

use super::komutlar::{komut_bul, Komut};
use super::*;
use crate::islemler;

/// Sağ tık menüsündeki komutlar; `None` ayraçtır.
const SAG_TIK: &[Option<&str>] = &[
	Some("subtitle/insert/before"), Some("subtitle/insert/after"),
	Some("subtitle/insert/before/videotime"), Some("subtitle/insert/after/videotime"), None,
	Some("edit/line/duplicate"), Some("edit/line/split/before"), Some("edit/line/split/after"),
	Some("edit/line/split/by_karaoke"), None,
	Some("grid/swap"), Some("edit/line/join/concatenate"), Some("edit/line/join/keep_first"), Some("edit/line/join/as_karaoke"), None,
	Some("time/continuous/start"), Some("time/continuous/end"), Some("edit/line/recombine"), None,
	Some("grid/fold/create"), Some("grid/fold/toggle"), Some("grid/fold/clear"), None,
	Some("audio/save/clip"), None,
	Some("edit/line/cut"), Some("edit/line/copy"), Some("edit/line/paste"), Some("edit/line/paste/over"), None,
	Some("edit/line/comment"), Some("edit/line/delete"),
];

const SUTUN: usize = 13;
/// Sıra Aegisub ile aynıdır; `Subtitle/Grid/Column` bu sırayla yazılır.
const SUTUNLAR: [(&str, f32); SUTUN] = [
	("#", 50.0), (">", 24.0), ("Katman", 56.0), ("Başlangıç", 87.0), ("Bitiş", 87.0), ("CPS", 40.0),
	("Stil", 94.0), ("Oyuncu", 84.0), ("Efekt", 80.0), ("Sol", 40.0),
	("Sağ", 40.0), ("Dikey", 48.0), ("Metin", 220.0),
];

/// Tıklama anındaki değiştirici tuşlar. `input.modifiers` karenin sonundaki
/// durumdur; tuş aynı karede bırakılırsa Shift/Ctrl kaybolurdu.
fn tik_tuslari(ui: &egui::Ui) -> egui::Modifiers {
	ui.input(|girdi| girdi.events.iter().rev().find_map(|olay| match olay {
		egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: false, modifiers, .. } => Some(*modifiers),
		_ => None,
	}).unwrap_or(girdi.modifiers))
}

/// Sağ tık menüsünde üst menü adı görünmediğinden gereken yerde öne eklenir.
fn sag_tik_etiketi(komut: &Komut) -> String {
	if komut.kimlik == "edit/line/recombine" { return komut.etiket.to_owned(); }
	match komut.menu.split_once('|') {
		Some((_, ust @ ("Böl" | "Birleştir" | "Kesintisiz yap"))) => format!("{ust}: {}", komut.etiket),
		_ => komut.etiket.to_owned(),
	}
}

/// Görünen sütunlar (`Subtitle/Grid/Column`); listede olmayan sütun açıktır.
fn acik_sutunlar() -> [bool; SUTUN] {
	let kayit = ayarlar::metin("Subtitle/Grid/Column");
	let mut acik = [true; SUTUN];
	for (sutun, deger) in acik.iter_mut().zip(kayit.lines()) { *sutun = deger != "0"; }
	acik[SUTUN - 1] = true; // Metin gizlenmez.
	acik
}

/// Aegisub gibi: her sütunun genişliğini belirleyen en uzun içerik. `None` olan
/// sütun bütün satırlarda boştur ve gösterilmez; `#`, ok ve Metin burada yoktur.
fn sutun_icerikleri(rows: &[Row]) -> [Option<String>; SUTUN] {
	let mut en_uzun: [Option<String>; SUTUN] = Default::default();
	let mut aday = |sira: usize, metin: &str| {
		if !metin.is_empty() && en_uzun[sira].as_ref().is_none_or(|eski| eski.chars().count() < metin.chars().count()) {
			en_uzun[sira] = Some(metin.to_owned());
		}
	};
	for row in rows {
		if row.katman != 0 { aday(2, &row.katman.to_string()); }
		aday(3, &row.bas);
		aday(4, &row.son);
		aday(5, "99");
		aday(6, &row.stil);
		aday(7, &row.oyuncu);
		aday(8, &row.etki);
		for (kenar, sira) in row.kenarlar.into_iter().zip(9..) {
			if kenar != 0 { aday(sira, &kenar.to_string()); }
		}
	}
	en_uzun
}

/// Satırın hücrelerini çizer; `renkler` hücre başına yazı rengidir.
fn hucreler(ui: &egui::Ui, alan: egui::Rect, metinler: [&str; SUTUN], renkler: [Color32; SUTUN], genislikler: &[f32; SUTUN]) {
	let font = egui::TextStyle::Body.resolve(ui.style());
	let mut sol = alan.left();
	for (sira, (&genislik, metin)) in genislikler.iter().zip(metinler).enumerate() {
		if genislik == 0.0 { continue; }
		let genislik = if sira + 1 == SUTUNLAR.len() { alan.right() - sol } else { genislik };
		let hucre = egui::Rect::from_min_size(egui::pos2(sol, alan.top()), egui::vec2(genislik, alan.height()));
		ui.painter().with_clip_rect(ui.clip_rect().intersect(hucre.shrink2(egui::vec2(3.0, 0.0))))
			.text(egui::pos2(sol + 5.0, alan.center().y), egui::Align2::LEFT_CENTER, metin, font.clone(), renkler[sira]);
		sol += genislik;
	}
}

impl GridApp {
	pub(super) fn grid_icerik(&mut self, ui: &mut egui::Ui, mobil: bool) {
		let coklu = self.multi_select || self.ek.coklu_kip;
		ui.horizontal_wrapped(|ui| {
			let height = if mobil { 44.0 } else { 24.0 };
			if ui.add(egui::Button::selectable(coklu, "Çoklu seç").min_size(egui::vec2(0.0, height)))
				.on_hover_text("Ctrl ve Shift ile de birden çok satır seçilir").clicked() {
				if coklu {
					self.ek.coklu_kip = false;
					self.clear_grid_selection();
				} else {
					self.ek.coklu_kip = true;
					self.multi_select = true;
					self.marked_rows.extend(self.secili);
				}
			}
			if coklu {
				if ui.button("Tümünü seç").clicked() {
					self.multi_select = true;
					self.marked_rows = (0..self.rows.len()).collect();
				}
				ui.label(format!("{} seçili", self.selected_rows().len()));
				ui.add_enabled_ui(!self.selected_rows().is_empty(), |ui| {
					if ui.button("Çoğalt").clicked() { self.satir_ekle_tetik(true); }
					if ui.button("Sil").clicked() { self.satir_sil_tetik(); }
					if ui.button("Yorum").clicked() { self.toggle_selected_comments(); }
				});
			}
		});
		if !mobil {
			self.classic_grid(ui);
			return;
		}
		let mut edits = Vec::new();
		let mut tiklanan = None;
		let row_height = ui.text_style_height(&egui::TextStyle::Body) * 3.2;
		ScrollArea::vertical().auto_shrink(false).show_rows(ui, row_height, self.ek.gorunur.len(), |ui, visible| {
			for sira in visible {
				let Some(&i) = self.ek.gorunur.get(sira) else { break };
				if coklu {
					let row = &self.rows[i];
					let secili = self.marked_rows.contains(&i) || (!self.multi_select && self.secili == Some(i));
					if ui.add(egui::Button::selectable(secili, format!("{}  {}", i + 1, row.text))
						.min_size(egui::vec2(0.0, 44.0))).clicked() {
						tiklanan = Some(i);
					}
					continue;
				}
				let secili = self.secili == Some(i);
				let gorsel = ui.visuals();
				let zemin = if secili { gorsel.text_edit_bg_color().lerp_to_gamma(gorsel.selection.bg_fill, 0.3) } else { gorsel.text_edit_bg_color() };
				let row = &mut self.rows[i];
				let zaman = RichText::new(format!("{} → {}", row.bas, row.son));
				ui.label(if secili { zaman.strong() } else { zaman });
				let response = ui.add(TextEdit::singleline(&mut row.text).background_color(zemin).desired_width(f32::INFINITY));
				if response.clicked() || response.gained_focus() { self.secili = Some(i); }
				if response.changed() { edits.push(Yazi::Metin(i)); }
			}
		});
		if let Some(i) = tiklanan { self.satir_tikla(i, egui::Modifiers::NONE); }
		self.yazlari_uygula(edits);
	}

	/// Tıklama kuralları: yalın tık tek seçim, Ctrl ekle/çıkar, Shift aralık.
	pub(super) fn satir_tikla(&mut self, i: usize, tuslar: egui::Modifiers) {
		if tuslar.shift {
			let capa = self.ek.capa.or(self.secili).filter(|&capa| capa < self.rows.len()).unwrap_or(i);
			let (bas, son) = (capa.min(i), capa.max(i));
			if !tuslar.command { self.marked_rows.clear(); }
			self.marked_rows.extend(self.ek.gorunur.iter().copied().filter(|&satir| bas <= satir && satir <= son));
			self.multi_select = true;
			self.secili = Some(i);
			self.ek.capa = Some(capa);
			return;
		}
		if tuslar.command || self.ek.coklu_kip {
			if !self.multi_select {
				self.multi_select = true;
				self.marked_rows.clear();
				self.marked_rows.extend(self.secili);
			}
			if self.marked_rows.insert(i) {
				self.secili = Some(i);
			} else {
				self.marked_rows.remove(&i);
				if self.secili == Some(i) { self.secili = self.marked_rows.first().copied(); }
			}
		} else {
			self.clear_grid_selection();
			self.secili = Some(i);
		}
		self.ek.capa = Some(i);
	}

	/// Sürükleyerek seçim `i` satırından başlar; Shift eski çapayı, Ctrl eski seçimi korur.
	pub(super) fn surukle_basla(&mut self, i: usize, tuslar: egui::Modifiers) {
		let ekle = tuslar.command || self.ek.coklu_kip;
		if tuslar.shift || !(ekle && self.multi_select && self.marked_rows.contains(&i)) { self.satir_tikla(i, tuslar); }
		// Tek seçili satırda Ctrl seçimi kaldırır; sürükleme onu yine kapsar.
		if ekle { self.marked_rows.insert(i); }
		if !tuslar.shift { self.ek.capa = Some(i); }
		self.secili = Some(i);
		self.ek.grid_surukle = Some((self.ek.capa.unwrap_or(i), i, ekle));
	}

	/// İmleç başka satıra geçince seçim çapadan oraya uzanır.
	pub(super) fn surukle_uzat(&mut self, i: usize) {
		let Some((capa, son, ekle)) = self.ek.grid_surukle else { return };
		if son == i { return; }
		self.ek.grid_surukle = Some((capa, i, ekle));
		if i == capa && !ekle && !self.ek.coklu_kip { self.satir_tikla(i, egui::Modifiers::NONE); return; }
		self.ek.capa = Some(capa);
		self.satir_tikla(i, if ekle { egui::Modifiers::SHIFT | egui::Modifiers::COMMAND } else { egui::Modifiers::SHIFT });
	}

	fn classic_grid(&mut self, ui: &mut egui::Ui) {
		let row_height = if cfg!(target_os = "android") { 31.0 } else { 24.0 };
		let mut acik = acik_sutunlar();
		let mut genislikler = std::array::from_fn::<f32, SUTUN, _>(|i| if acik[i] { SUTUNLAR[i].1 } else { 0.0 });
		if self.ek.katlar.is_empty() { genislikler[1] = 0.0; } // Grup yoksa ok sütunu yer tutmaz.
		if !self.rows.is_empty() {
			let font = egui::TextStyle::Body.resolve(ui.style());
			let olc = |metin: &str| ui.painter().layout_no_wrap(metin.to_owned(), font.clone(), Color32::WHITE).size().x.ceil() + 12.0;
			let numara = self.rows.len().to_string();
			if acik[0] { genislikler[0] = olc(&numara).max(olc("#")); }
			for (sira, icerik) in sutun_icerikleri(&self.rows).into_iter().enumerate().take(SUTUN - 1).skip(2) {
				if !acik[sira] { continue; }
				// Uzun stil ya da oyuncu adı Metin sütununu ekran dışına itmesin.
				genislikler[sira] = icerik.map_or(0.0, |icerik| olc(&icerik).max(olc(SUTUNLAR[sira].0)).min(220.0));
			}
		}
		let ok_alani = genislikler[0]..genislikler[0] + genislikler[1];
		let min_width: f32 = genislikler.iter().sum();
		let width = ui.available_width().max(min_width);
		let gorsel = ui.visuals().clone();
		let renk = |ad: &str, tema: Color32| ayarlar::renk(ad).unwrap_or(tema);
		let normal = renk("Colour/Subtitle Grid/Standard", gorsel.text_color());
		let secili_yazi = renk("Colour/Subtitle Grid/Selection", gorsel.selection.stroke.color);
		let cakisma = renk("Colour/Subtitle Grid/Collision", gorsel.error_fg_color);
		let zemin = renk("Colour/Subtitle Grid/Background/Background", gorsel.extreme_bg_color);
		let secili_zemin = renk("Colour/Subtitle Grid/Background/Selection", gorsel.selection.bg_fill);
		let secili_yorum = renk("Colour/Subtitle Grid/Background/Selected Comment", secili_zemin);
		let karede = renk("Colour/Subtitle Grid/Background/Inframe", gorsel.selection.bg_fill.gamma_multiply(0.35));
		let yorum_zemin = ayarlar::renk("Colour/Subtitle Grid/Background/Comment");
		let acik_kat = ayarlar::renk("Colour/Subtitle Grid/Background/Open Fold");
		let kapali_kat = ayarlar::renk("Colour/Subtitle Grid/Background/Closed Fold");
		let baslik = renk("Colour/Subtitle Grid/Header", gorsel.widgets.noninteractive.bg_fill);
		let etiket_kipi = ayarlar::sayi("Subtitle/Grid/Hide Overrides");
		let simge = ayarlar::metin("Subtitle/Grid/Hide Overrides Char");
		let video_ms = self.video.as_ref().filter(|_| ayarlar::acik("Subtitle/Grid/Highlight Subtitles in Frame"))
			.map(|video| i64::from(video.kare_zamani(video.frame)));
		let zaman = |row: &Row| (ass_ms(&row.bas).unwrap_or(0), ass_ms(&row.son).unwrap_or(0));
		let aktif_zaman = self.secili.and_then(|i| self.rows.get(i)).map(zaman);
		let mut tiklanan = None;
		// Dokunmatikte sürükleme listeyi kaydırır, seçmez.
		let fareyle = !cfg!(target_os = "android") && !ui.input(|girdi| girdi.any_touches());
		let algi = if fareyle { egui::Sense::click_and_drag() } else { egui::Sense::click() };
		if !ui.input(|girdi| girdi.pointer.primary_down()) { self.ek.grid_surukle = None; }
		let mut baslayan = None;
		let mut varilan = None;
		let mut cift = false;
		let mut kat_tik = false;
		let mut komut: Option<&'static Komut> = None;
		ScrollArea::horizontal().id_salt("classic-grid-columns").auto_shrink(false).show(ui, |ui| {
			ui.set_min_width(width);
			let (header, baslik_yaniti) = ui.allocate_exact_size(egui::vec2(width, 24.0), egui::Sense::click());
			baslik_yaniti.context_menu(|ui| for i in 0..SUTUN - 1 {
				let ad = match i { 0 => "Satır numarası", 1 => "Gruplar", _ => SUTUNLAR[i].0 };
				if ui.checkbox(&mut acik[i], ad).changed() {
					let kayit: Vec<&str> = acik.iter().map(|&acik| if acik { "1" } else { "0" }).collect();
					if let Err(hata) = ayarlar::yaz("Subtitle/Grid/Column", &kayit.join("\n")).and_then(|()| ayarlar::kaydet()) { self.note = hata; }
				}
			});
			ui.painter().rect_filled(header, 0, baslik);
			hucreler(ui, header, SUTUNLAR.map(|sutun| sutun.0), [gorsel.text_color(); SUTUN], &genislikler);
			if self.rows.is_empty() {
				ui.label("Altyazı satırı yok");
				return;
			}
			let adim = row_height + ui.spacing().item_spacing.y;
			ScrollArea::vertical().id_salt("classic-grid-rows").auto_shrink(false).show_rows(
				ui, row_height, self.ek.gorunur.len(), |ui, visible| {
				let ilk = visible.start;
				let ust = ui.cursor().top() - ilk as f32 * adim;
				for sira in visible {
					let Some(&i) = self.ek.gorunur.get(sira) else { break };
					let (rect, response) = ui.allocate_exact_size(egui::vec2(width, row_height), algi);
					let row = &self.rows[i];
					let selected = if self.multi_select { self.marked_rows.contains(&i) } else { self.secili == Some(i) };
					let kat = self.ek.katlar.iter().find(|kat| kat.bas == i);
					if response.drag_started_by(egui::PointerButton::Primary) {
						baslayan = Some((i, ui.input(|girdi| girdi.modifiers)));
					} else if response.clicked() {
						tiklanan = Some((i, tik_tuslari(ui)));
						// Farklı satırlara art arda tıklama çift tık sayılmaz.
						cift = response.double_clicked() && self.ek.capa == Some(i);
						kat_tik = kat.is_some() && response.interact_pointer_pos().is_some_and(|yer| ok_alani.contains(&(yer.x - rect.left())));
					} else if response.secondary_clicked() && !selected {
						tiklanan = Some((i, egui::Modifiers::NONE));
					}
					let (bas, son) = zaman(row);
					let fill = if selected {
						if row.yorum { secili_yorum } else { secili_zemin }
					} else if let Some(renk) = kat.and_then(|kat| if kat.kapali { kapali_kat } else { acik_kat }) {
						renk
					} else if let Some(renk) = yorum_zemin.filter(|_| row.yorum) {
						renk
					} else if !row.yorum && video_ms.is_some_and(|ms| bas <= ms && ms < son) {
						karede
					} else if response.hovered() || sira % 2 != 0 {
						gorsel.faint_bg_color
					} else {
						zemin
					};
					ui.painter().rect_filled(rect, 0, zemin);
					ui.painter().rect_filled(rect, 0, fill);
					if self.secili == Some(i) {
						// Çoklu seçimde etkin satır çerçeveyle ayrılır.
						ui.painter().rect_stroke(rect, 0, egui::Stroke::new(1.0, secili_yazi), egui::StrokeKind::Inside);
					}
					let cakisiyor = self.secili != Some(i) && !row.yorum
						&& aktif_zaman.is_some_and(|(aktif_bas, aktif_son)| bas < aktif_son && aktif_bas < son);
					let yazi = if selected { secili_yazi } else if row.yorum { gorsel.weak_text_color() }
						else if cakisiyor { cakisma } else { normal };
					let cps = Self::karakter_ozeti(&row.text, son - bas).1;
					let mut renkler = [yazi; SUTUN];
					if !row.yorum && !selected { if let Some(renk) = Self::cps_rengi(ui, cps) { renkler[5] = renk; } }
					let number = (i + 1).to_string();
					let ok = kat.map_or("", |kat| if kat.kapali { "▶" } else { "▼" });
					let cps = if row.yorum || son <= bas { String::new() } else { format!("{cps:.0}") };
					let layer = row.katman.to_string();
					let [left, right, vertical] = row.kenarlar.map(|kenar| if kenar == 0 { String::new() } else { kenar.to_string() });
					let metin = islemler::etiket_gizle(&row.text, etiket_kipi, &simge);
					hucreler(ui, rect, [
						&number, ok, &layer, &row.bas, &row.son, &cps, &row.stil, &row.oyuncu, &row.etki,
						&left, &right, &vertical, &metin,
					], renkler, &genislikler);
					response.context_menu(|ui| for oge in SAG_TIK {
						let Some(oge) = oge.map(komut_bul) else { ui.separator(); continue };
						let Some(oge) = oge else { continue };
						if ui.add_enabled(self.kosul_uygun(oge.kosul), egui::Button::new(sag_tik_etiketi(oge))
							.shortcut_text(self.kisayol_metni(ui.ctx(), oge))).clicked() {
							komut = Some(oge);
							ui.close();
						}
					});
				}
				let fare = ui.input(|girdi| girdi.pointer.latest_pos());
				if let Some(fare) = fare.filter(|_| self.ek.grid_surukle.is_some() || baslayan.is_some()) {
					let gorunen = ui.clip_rect().y_range();
					let y = fare.y.clamp(gorunen.min, (gorunen.max - 1.0).max(gorunen.min));
					let sira = ((y - ust) / adim).max(0.0) as usize;
					varilan = self.ek.gorunur.get(sira.min(self.ek.gorunur.len().saturating_sub(1))).copied();
					// Kenarın dışına çıktıkça liste hızlanarak kayar.
					let tasma = fare.y - y;
					if tasma.abs() >= 1.0 {
						let hiz = (tasma.abs() * 10.0).clamp(80.0, 1500.0) * tasma.signum();
						let sure = ui.input(|girdi| girdi.stable_dt).min(0.1);
						ui.scroll_with_delta_animation(egui::vec2(0.0, -hiz * sure), egui::style::ScrollAnimation::none());
						ui.ctx().request_repaint();
					}
				}
				if std::mem::take(&mut self.ek.gridi_kaydir) {
					if let Some(sira) = self.secili.and_then(|i| self.ek.gorunur.binary_search(&i).ok()) {
						let yer = egui::Rect::from_min_size(
							egui::pos2(ui.clip_rect().center().x, ust + sira as f32 * adim), egui::vec2(1.0, row_height));
						if !ui.clip_rect().y_range().contains(yer.top()) || !ui.clip_rect().y_range().contains(yer.bottom()) {
							ui.scroll_to_rect(yer, None);
						}
					}
				}
			});
		});
		if let Some((i, tuslar)) = baslayan {
			ui.ctx().memory_mut(|bellek| if let Some(odak) = bellek.focused() { bellek.surrender_focus(odak); });
			self.surukle_basla(i, tuslar);
		}
		if let Some(i) = varilan { self.surukle_uzat(i); }
		if let Some((i, tuslar)) = tiklanan {
			ui.ctx().memory_mut(|bellek| if let Some(odak) = bellek.focused() { bellek.surrender_focus(odak); });
			self.satir_tikla(i, tuslar);
			if kat_tik { self.kat_ayarla(false, None); }
			else if cift { self.satir_ucuna_git(ui.ctx(), true); }
		}
		if let Some(komut) = komut {
			let ctx = ui.ctx().clone();
			self.komut_calistir(komut, &ctx);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn surukleyerek_secim() {
		let _sira = belge_sirasi();
		// Çekirdek süreçte bir kez başlar; yanındaki testler de bu yolu bekler.
		test_koku();
		let mut app = GridApp::new(None, None);
		app.ek.gorunur = (0..10).collect();
		app.rows = (0..10).map(|_| Row {
			id: 0, bas: String::new(), son: String::new(), text: String::new(), stil: String::new(),
			oyuncu: String::new(), etki: String::new(), yorum: false, katman: 0, kenarlar: [0; 3],
		}).collect();
		let secim = |app: &GridApp| app.marked_rows.iter().copied().collect::<Vec<_>>();
		app.surukle_basla(3, egui::Modifiers::NONE);
		app.surukle_uzat(6);
		assert_eq!((secim(&app), app.secili), (vec![3, 4, 5, 6], Some(6)));
		// Çapanın öbür yanına geçince eski taraf bırakılır.
		app.surukle_uzat(2);
		assert_eq!(secim(&app), [2, 3]);
		app.surukle_uzat(3);
		assert_eq!((app.multi_select, app.secili), (false, Some(3)));
		// Ctrl eski seçime ekler.
		app.surukle_basla(7, egui::Modifiers::COMMAND);
		app.surukle_uzat(8);
		assert_eq!(secim(&app), [3, 7, 8]);
		// Shift eski çapadan uzatır.
		app.satir_tikla(1, egui::Modifiers::NONE);
		app.surukle_basla(3, egui::Modifiers::SHIFT);
		app.surukle_uzat(4);
		assert_eq!(secim(&app), [1, 2, 3, 4]);
	}

	/// Shift, tıklamayla aynı karede bırakılsa da aralık seçimi yapılmalı.
	#[test]
	fn tik_tuslari_olaydan_okunur() {
		let ctx = egui::Context::default();
		let olaylar = [true, false].map(|pressed| egui::Event::PointerButton {
			pos: egui::pos2(5.0, 5.0), button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::SHIFT,
		});
		let mut tuslar = egui::Modifiers::NONE;
		let mut cikis = ctx.run_ui(egui::RawInput { events: olaylar.to_vec(), ..Default::default() }, |ui| tuslar = tik_tuslari(ui));
		cikis.textures_delta.clear();
		assert!(tuslar.shift);
	}
}

#[cfg(test)]
mod sutun_testleri {
	use super::*;

	#[test]
	fn bos_sutun_gizlenir_dolu_sutun_en_uzuna_gore() {
		let satir = |oyuncu: &str, katman: i32| Row {
			id: 0, bas: "0:00:01.00".into(), son: "0:00:02.00".into(), text: String::new(), stil: "Default".into(),
			oyuncu: oyuncu.into(), etki: String::new(), yorum: false, katman, kenarlar: [0, 15, 0],
		};
		let icerik = sutun_icerikleri(&[satir("Ay", 0), satir("Bocchi", 0)]);
		assert_eq!(icerik[2], None, "katman hep 0");
		assert_eq!(icerik[7].as_deref(), Some("Bocchi"));
		assert_eq!(icerik[8], None, "efekt boş");
		assert_eq!((icerik[9].as_deref(), icerik[10].as_deref()), (None, Some("15")));
		assert_eq!(sutun_icerikleri(&[satir("", 3)])[2].as_deref(), Some("3"));
	}
}

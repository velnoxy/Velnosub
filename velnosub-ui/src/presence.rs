//! Discord Rich Presence (yalnız masaüstü).
//!
//! Discord'a IPC ile bağlanmak (Windows'ta adlandırılmış boru) engelleyici
//! olabileceğinden tüm iş ayrı bir iş parçacığında yapılır: arayüz yalnızca
//! durum değişince mesaj gönderir ve hiçbir zaman beklemez. Discord kapalıysa
//! iş parçacığı aralıklarla yeniden dener; hata uygulamayı etkilemez.
//! Android'de Discord IPC olmadığından orada hiçbir şey yapmayan bir kalıp var.

/// Discord Developer Portal'daki uygulama kimliği (Application ID). Boşsa
/// özellik devre dışıdır. `VELNOSUB_DISCORD_APP_ID` ortam değişkeni bunu
/// geçersiz kılar (kimliği yeniden derlemeden denemek için).
pub const UYGULAMA_KIMLIGI: &str = "";

/// Presence'ta dosya adının nasıl gösterileceği.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Dosya {
	/// Kullanıcı dosya adını paylaşmak istemiyor.
	Gizli,
	/// Henüz kaydedilmemiş yeni belge.
	Yeni,
	/// Açık belgenin dosya adı (yol değil).
	Ad(String),
}

/// Arayüzden gelen, presence'a yansıyacak durum.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Durum {
	pub dosya: Dosya,
}

/// Kullanılacak uygulama kimliği; tanımlı değilse `None`.
pub fn kimlik() -> Option<String> {
	let kimlik = std::env::var("VELNOSUB_DISCORD_APP_ID")
		.ok()
		.map(|k| k.trim().to_owned())
		.filter(|k| !k.is_empty())
		.unwrap_or_else(|| UYGULAMA_KIMLIGI.trim().to_owned());
	(!kimlik.is_empty()).then_some(kimlik)
}

/// Discord alanları 2–128 karakterdir; uzun adlar karakter sınırından kesilir.
fn kisalt(metin: &str, en_cok: usize) -> String {
	if metin.chars().count() <= en_cok {
		return metin.to_owned();
	}
	let mut kesik: String = metin.chars().take(en_cok.saturating_sub(1)).collect();
	kesik.push('…');
	kesik
}

/// Durumdan Discord'da görünecek iki satır: (ayrıntı, durum).
fn metinler(durum: &Durum) -> (String, Option<String>) {
	let ayrinti = "Altyazı düzenliyor".to_owned();
	let satir = match &durum.dosya {
		Dosya::Gizli => None,
		Dosya::Yeni => Some("Yeni altyazı".to_owned()),
		Dosya::Ad(ad) => Some(kisalt(ad, 120)),
	};
	(ayrinti, satir)
}

#[cfg(not(target_os = "android"))]
mod arka_plan {
	use super::{kimlik, metinler, Durum};
	use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
	use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
	use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

	/// Discord, 20 saniyede en çok 5 güncellemeye izin verir.
	const GUNCELLEME_ARALIGI: Duration = Duration::from_secs(5);
	/// Bağlantı kurulamadıysa (Discord kapalı) bu aralıkla yeniden denenir.
	const YENIDEN_DENEME: Duration = Duration::from_secs(15);
	/// Bağlıyken aynı durumu tazeleyip koparsa fark etmek için.
	const KALP_ATISI: Duration = Duration::from_secs(60);

	enum Mesaj {
		Guncelle(Durum),
		Kapat,
	}

	pub struct Presence {
		gonder: Sender<Mesaj>,
		son: Option<Durum>,
	}

	impl Presence {
		/// Uygulama kimliği tanımlı değilse ya da iş parçacığı başlamazsa `None`.
		pub fn baslat() -> Option<Presence> {
			let kimlik = kimlik()?;
			let (gonder, al) = mpsc::channel();
			// Discord "geçen süre" sayacını bu andan sayar (Unix saniyesi).
			let baslangic = SystemTime::now()
				.duration_since(UNIX_EPOCH)
				.map(|sure| sure.as_secs() as i64)
				.unwrap_or(0);
			std::thread::Builder::new()
				.name("velnosub-discord".into())
				.spawn(move || dongu(kimlik, baslangic, al))
				.ok()?;
			Some(Presence { gonder, son: None })
		}

		/// Durum değiştiyse iş parçacığına bildirir; aynıysa hiçbir şey yapmaz.
		pub fn guncelle(&mut self, durum: Durum) {
			if self.son.as_ref() == Some(&durum) {
				return;
			}
			if self.gonder.send(Mesaj::Guncelle(durum.clone())).is_ok() {
				self.son = Some(durum);
			}
		}
	}

	impl Drop for Presence {
		/// Kapanırken durumu temizler (Discord boru kapanınca zaten siler).
		fn drop(&mut self) {
			let _ = self.gonder.send(Mesaj::Kapat);
		}
	}

	fn dongu(kimlik: String, baslangic: i64, al: Receiver<Mesaj>) {
		let mut istemci = DiscordIpcClient::new(&kimlik);
		let mut bagli = false;
		let mut istenen: Option<Durum> = None;
		let mut uygulanan: Option<Durum> = None;
		let mut son_gonderim: Option<Instant> = None;
		let mut son_deneme: Option<Instant> = None;
		loop {
			let simdi = Instant::now();
			if let Some(durum) = istenen.clone() {
				let tazele = son_gonderim.is_none_or(|t| simdi.duration_since(t) >= KALP_ATISI);
				if uygulanan.as_ref() != Some(&durum) || tazele {
					if !bagli && son_deneme.is_none_or(|t| simdi.duration_since(t) >= YENIDEN_DENEME) {
						son_deneme = Some(simdi);
						bagli = istemci.connect().is_ok();
					}
					if bagli && son_gonderim.is_none_or(|t| simdi.duration_since(t) >= GUNCELLEME_ARALIGI) {
						son_gonderim = Some(simdi);
						let (ayrinti, satir) = metinler(&durum);
						let mut etkinlik = activity::Activity::new()
							.details(ayrinti)
							.timestamps(activity::Timestamps::new().start(baslangic));
						if let Some(satir) = satir {
							etkinlik = etkinlik.state(satir);
						}
						match istemci.set_activity(etkinlik) {
							Ok(()) => uygulanan = Some(durum),
							Err(_) => {
								// Discord kapanmış olabilir: bağlantıyı bırak, sonra yeniden dene.
								bagli = false;
								uygulanan = None;
								let _ = istemci.close();
							}
						}
					}
				}
			}
			match al.recv_timeout(Duration::from_secs(1)) {
				Ok(Mesaj::Guncelle(durum)) => istenen = Some(durum),
				Ok(Mesaj::Kapat) | Err(RecvTimeoutError::Disconnected) => {
					if bagli {
						let _ = istemci.clear_activity();
						let _ = istemci.close();
					}
					return;
				}
				Err(RecvTimeoutError::Timeout) => {}
			}
		}
	}
}

#[cfg(target_os = "android")]
mod arka_plan {
	use super::Durum;

	/// Android'de Discord IPC yok; arayüz kodu aynı kalsın diye boş kalıp.
	pub struct Presence;

	impl Presence {
		pub fn baslat() -> Option<Presence> {
			None
		}

		pub fn guncelle(&mut self, _durum: Durum) {}
	}
}

pub use arka_plan::Presence;

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn metinler_dosya_adini_yalniz_izin_verilince_gosterir() {
		let gizli = metinler(&Durum { dosya: Dosya::Gizli });
		assert_eq!(gizli.0, "Altyazı düzenliyor");
		assert_eq!(gizli.1, None, "gizliyken dosya adı sızmamalı");
		assert_eq!(metinler(&Durum { dosya: Dosya::Yeni }).1.as_deref(), Some("Yeni altyazı"));
		assert_eq!(metinler(&Durum { dosya: Dosya::Ad("bolum1.ass".into()) }).1.as_deref(), Some("bolum1.ass"));
	}

	#[test]
	fn uzun_dosya_adi_karakter_sinirindan_kesilir() {
		// Çok baytlı karakterler: bayt değil karakter sayılır, bölünmez.
		let uzun = "ş".repeat(300);
		let kesik = kisalt(&uzun, 120);
		assert_eq!(kesik.chars().count(), 120);
		assert!(kesik.ends_with('…'));
		assert_eq!(kisalt("kısa", 120), "kısa");
	}
}

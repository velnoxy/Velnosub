//! Güncelleme denetimi: GitHub'daki sürümler yalnız kullanıcı isteyince sorulur.

pub(crate) const SAYFA: &str = "https://github.com/velnoxy/Velnosub/releases";

/// `v0.1.1-desktop-preview` gibi bir etiketteki sürüm numarası.
pub(crate) fn surum(etiket: &str) -> Option<(u32, u32, u32)> {
	let sayilar = etiket.trim_start_matches('v').split(['-', '+']).next()?;
	let mut parca = sayilar.split('.').map(str::parse::<u32>);
	Some((parca.next()?.ok()?, parca.next()?.ok()?, parca.next()?.ok()?))
}

/// Sürüm listesindeki en yüksek sürümün etiketi (ön sürümler dahil).
pub(crate) fn en_yeni(json: &str) -> Option<String> {
	let desen = regex::Regex::new(r#""tag_name"\s*:\s*"([^"]+)""#).ok()?;
	desen.captures_iter(json).map(|bulunan| bulunan[1].to_string())
		.filter(|etiket| surum(etiket).is_some())
		.max_by_key(|etiket| surum(etiket))
}

/// Kullanıcıya gösterilecek sonuç.
pub(crate) fn sonuc(etiket: &str) -> String {
	let bu = env!("CARGO_PKG_VERSION");
	if surum(etiket) > surum(bu) {
		format!("Yeni sürüm var: {etiket} (sizdeki {bu})")
	} else {
		format!("Güncelsiniz ({bu}).")
	}
}

/// Ağ isteğini arka planda yapar; Windows ile gelen `curl` kullanılır.
#[cfg(not(target_os = "android"))]
pub(crate) fn sor(uyandir: impl Fn() + Send + 'static) -> std::sync::mpsc::Receiver<Result<String, String>> {
	let (gonder, al) = std::sync::mpsc::channel();
	std::thread::spawn(move || {
		let mut komut = std::process::Command::new("curl");
		komut.args(["-sfL", "-m", "15", "-H", "User-Agent: Velnosub",
			"https://api.github.com/repos/velnoxy/Velnosub/releases?per_page=10"]);
		#[cfg(windows)]
		std::os::windows::process::CommandExt::creation_flags(&mut komut, 0x0800_0000); // konsol açma
		let sonuc = match komut.output() {
			Ok(cikti) if cikti.status.success() => en_yeni(&String::from_utf8_lossy(&cikti.stdout))
				.map(|etiket| sonuc(&etiket)).ok_or_else(|| "Yayımlanmış sürüm bulunamadı.".to_string()),
			Ok(_) => Err("GitHub'a ulaşılamadı.".to_string()),
			Err(hata) => Err(format!("curl çalıştırılamadı: {hata}")),
		};
		if gonder.send(sonuc).is_ok() { uyandir(); }
	});
	al
}

#[cfg(test)]
mod testler {
	use super::*;

	#[test]
	fn en_yuksek_surum_secilir() {
		let json = r#"[{"tag_name":"v0.1.1-desktop-preview"},{"tag_name": "v0.2.0"},{"tag_name":"deneme"},{"tag_name":"v0.1.9"}]"#;
		assert_eq!(en_yeni(json).as_deref(), Some("v0.2.0"));
		assert_eq!(en_yeni("[]"), None);
		assert!(sonuc("v99.0.0").starts_with("Yeni sürüm"));
		assert!(sonuc("v0.0.1").starts_with("Güncelsiniz"));
	}
}

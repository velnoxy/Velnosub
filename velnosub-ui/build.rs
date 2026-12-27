fn main() {
	let target = std::env::var("TARGET").expect("Cargo target");
	let mut document_io = cc::Build::new();
	document_io.cpp(true).file("src/document_io.cpp");
	if target.contains("android") {
		let linker = format!("CARGO_TARGET_{}_LINKER", target.to_ascii_uppercase().replace('-', "_"));
		println!("cargo:rerun-if-env-changed={linker}");
		if let Some(compiler) = std::env::var_os(linker) {
			let archiver = std::path::Path::new(&compiler).with_file_name("llvm-ar");
			document_io.compiler(compiler);
			if archiver.is_file() {
				document_io.archiver(archiver);
			}
		}
		document_io.cpp_link_stdlib("c++_shared");
	}
	println!("cargo:rerun-if-changed=src/document_io.cpp");
	document_io.compile("velnosub-document-io");
	let build = if target.starts_with("x86_64") && target.contains("android") {
		"build-android-x86_64"
	} else if target.contains("android") {
		"build-android-arm64"
	} else {
		"build-host-check"
	};
	let dir = std::env::var_os("VELNOSUB_ABI_DIR")
		.map(std::path::PathBuf::from)
		.unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("..").join(build).join("tools/cross"));
	println!("cargo:rerun-if-env-changed=VELNOSUB_ABI_DIR");
	if target.contains("android") {
		// Android 15+ 16 KB bellek sayfası ister; NDK 27 ve öncesi 4 KB hizalar.
		println!("cargo:rustc-link-arg-cdylib=-Wl,-z,max-page-size=16384");
	}
	println!("cargo:rustc-link-lib=dylib=velnosub-abi");
	println!("cargo:rustc-link-search=native={}", dir.display());
	println!("cargo:rerun-if-changed=assets/velnosub.ico");
	if target.contains("windows") {
		let cikti = std::path::Path::new(&std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("velnosub.res");
		std::fs::write(&cikti, simge_kaynagi(include_bytes!("assets/velnosub.ico"))).expect("simge kaynağı");
		let cikti = if target.ends_with("windows-gnu") {
			// GNU bağlayıcısı .res okumaz; MinGW'nin windres'i nesne dosyasına çevirir.
			let nesne = cikti.with_extension("o");
			let durum = std::process::Command::new("windres").arg(&cikti).args(["-O", "coff", "-o"]).arg(&nesne).status();
			assert!(durum.expect("windres çalıştırılamadı").success(), "windres simgeyi çeviremedi");
			nesne
		} else {
			cikti
		};
		println!("cargo:rustc-link-arg-bins={}", cikti.display());
	}
}

/// `.ico` dosyasını bağlayıcının okuduğu `.res` biçimine çevirir; böylece
/// `.exe`nin simgesi için rc.exe ya da ek paket gerekmez.
fn simge_kaynagi(ico: &[u8]) -> Vec<u8> {
	const SIMGE: u16 = 3;
	const SIMGE_GRUBU: u16 = 14;
	fn ekle(res: &mut Vec<u8>, tur: u16, ad: u16, veri: &[u8]) {
		res.extend((veri.len() as u32).to_le_bytes());
		res.extend(32u32.to_le_bytes());
		for deger in [0xffff, tur, 0xffff, ad] { res.extend(deger.to_le_bytes()); }
		res.extend([0; 16]);
		res.extend(veri);
		res.resize(res.len().next_multiple_of(4), 0);
	}
	let mut res = Vec::new();
	ekle(&mut res, 0, 0, &[]);
	let adet = u16::from_le_bytes([ico[4], ico[5]]);
	let mut grup = ico[..6].to_vec();
	for (kayit, ad) in ico[6..].chunks_exact(16).zip(1..=adet) {
		let sayi = |i: usize| u32::from_le_bytes(kayit[i..i + 4].try_into().unwrap()) as usize;
		let (boy, yer) = (sayi(8), sayi(12));
		ekle(&mut res, SIMGE, ad, &ico[yer..yer + boy]);
		grup.extend(&kayit[..12]);
		grup.extend(ad.to_le_bytes());
	}
	ekle(&mut res, SIMGE_GRUBU, 1, &grup);
	res
}

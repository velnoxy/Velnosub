# ASSDraw çizim penceresi: tasarım

**Amaç:** ASSDraw3'te yapılan `\p` çizimleri Velnosub'dan çıkmadan, kopyala-yapıştır olmadan yapılabilsin. Hedef Aegisub ile özellik eşliği.

## Yaklaşımlar

1. **Velnosub içinde ayrı pencere (seçildi):** video olmadan da çalışır, sonucu satıra doğrudan yazar.
2. Video üstünde çizim: video ister, küçük şekillerde alan dar kalır.
3. Eski ASSDraw3.exe'yi pakete koymak: kopyala-yapıştır sürer, Android'de çalışmaz.

## Davranış

- Araçlar: sürükle, yeni şekil, çizgi, eğri, nokta ekle, sil, çizgi ↔ eğri, serbest, şekli dönüştür (taşı, ölçekle, döndür, aynala).
- Izgara, isteğe bağlı ızgaraya oturtma, tekerlekle yakınlaştırma, orta tuşla kaydırma, geri al / yinele.
- Çizim metni pencerede elle de düzenlenir; bozuk metin son geçerli şekli silmez.
- Seçili satırda çizim varsa onunla, yoksa boş açılır.
- "Satıra yaz" yalnız çizimi değiştirir, diğer etiketlere dokunmaz. Satırda metin varsa ya da satır pencere açıkken değiştiyse çizim altına yeni satır olarak eklenir. Tek geri almayla döner.
- Yazılmamış çizim varken kapatmak onay ister.
- Arka plan: resim (PNG/JPEG/BMP) ya da videonun o anki karesi; saydamlık, yer ve ölçek ayarlanır.
- Önizle, şekli libass ile dolu gösterir.
- Kitaplık: hazır şekiller ve kullanıcının kaydettikleri (`cizimler.txt`, kullanıcı klasörü).

**Kapsam dışı:** `s/p/c` (B-spline) düzenleme; böyle bir çizim uyarıyla kilitli açılır ve değiştirilmez.

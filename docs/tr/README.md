# balance-mcp

[English](../../README.md)

Oyununun sayıları tutuyor mu, oyunculardan önce öğren.

balance-mcp, oyun dengesi için bir Monte Carlo simülatörüdür. Oyunun kurallarını ve sayılarını tek bir JSON dosyasında anlatırsın. Program oyunu binlerce kez oynar ve tasarım hedeflerinin tutup tutmadığını güven aralıklarıyla söyler.

Zamanla değişen değerlerle anlatılabilen her oyuna uyar: dalgalara karşı hayatta kalma, gacha oranları, sıra tabanlı dövüş, idle ekonomiler ve başkaları. Hiçbir oyun motoruna bağlı değildir.

![Masaüstü uygulaması](../images/app-tr.png)

## İndir

[Son sürümden](https://github.com/Krospa/balance-mcp/releases/latest) sistemine uygun dosyayı indir ve klasöre çıkar. Kurulum gerekmez.

| Sistem | Dosyanın sonu |
|---|---|
| Windows | `x86_64-pc-windows-msvc.zip` |
| macOS, Apple silicon | `aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `x86_64-apple-darwin.tar.gz` |
| Linux | `x86_64-unknown-linux-musl.tar.gz` |

`balance-mcp-gui` masaüstü uygulaması, `balance-mcp` ise komuttur. Linux'ta uygulama glibc 2.39 veya yenisini ister (örneğin Ubuntu 24.04), komut her yerde çalışır.

Programlar imzalı değil, bu yüzden Windows ve macOS ilk açılışta uyarır. Windows'ta *Ek bilgi › Yine de çalıştır* de. macOS'ta çıkardığın klasörde `xattr -dr com.apple.quarantine .` komutunu çalıştır.

Kaynak koddan derlemek için [Rust](https://rustup.rs) 1.95 veya yenisiyle: `cargo run --release -p balance-mcp-gui`

## Masaüstü uygulaması

Yapay zekâ ya da JSON bilgisi gerekmez. `balance-mcp-gui` programını aç:

- **Model yap.** *Dosya › Yeni model…* bir şablonla başlar. Sayıları, aşamaları, eşyaları ve hedefleri form doldurarak girersin. *Düzenle › Model içeriği…* açık modeli aynı şekilde değiştirir.
- **Sayıları dene.** Bir kaydırıcıyı sürükle, hedeflerin nasıl değiştiğini kayıtlı sürümün yanında hemen gör. Dosya yalnızca kaydettiğinde değişir ve eski hali yedeklenir.
- **Nedenini sor.** Sekmeler düzeltme önerir, hangi sayının etkisinin büyük olduğunu gösterir, eşyaların değerini ölçer, stratejileri karşılaştırır ve tek bir oyunu adım adım gösterir.

Form kuralları, örneğin hasarın nasıl hesaplandığını değiştirmez. Kurallar şablondan gelir. Onları dosyada kendin yazabilir ya da bir yapay zekâdan isteyebilirsin.

## Yapay zekâ ile

balance-mcp bir [MCP](https://modelcontextprotocol.io) sunucusudur. Claude masaüstü uygulamasında ayar dosyasıyla uğraşman gerekmez:

1. [Son sürümden](https://github.com/Krospa/balance-mcp/releases/latest) sistemine uygun `.mcpb` dosyasını indir. Windows için `x86_64-pc-windows-msvc.mcpb`, macOS için `aarch64-apple-darwin.mcpb` veya `x86_64-apple-darwin.mcpb`.
2. Çift tıkla ya da *Ayarlar › Uzantılar* sayfasına sürükle, sonra kur.
3. Modellerinin klasörünü seç. *Let Claude save changes* seçeneğini yalnızca Claude'un değişiklik kaydetmesini istiyorsan aç.

Claude Code için:

```bash
claude mcp add balance-mcp -- /yol/balance-mcp serve --root /yol/models
```

Sonra örneğin şunu sor: *"survivor.json hangi hedefleri tutturamıyor, bunu düzelten en küçük değişiklik ne?"*

Yapay zekâ varsayılan olarak yalnızca okuyabilir. Değişiklik kaydedebilmesi için `--allow-write` ekle veya uzantıdaki seçeneği aç. O zaman bile yalnızca ayarlanabilir diye işaretlediğin sayıları, senin sınırların içinde değiştirebilir. Her değişiklik yedek bırakır.

## Komut satırı

```bash
balance-mcp init oyun.json --template idle   # survivor, gacha, duel, idle veya roguelite
balance-mcp run oyun.json                    # oyna ve hedefleri denetle
balance-mcp suggest oyun.json                # bütün hedefleri tutturan en küçük değişiklik
```

Bütün komutlar, araçlar ve dosya biçimi [İngilizce belgede](../../README.md).

## Neyi söyleyemez

Botlar oyuncu değildir. Sonuçlar sayılarının sürümlerini karşılaştırır, gerçek kazanma oranlarını tahmin etmez. Hareket, nişan ve beceri simüle edilmez. Bunların yerine "ortalama vurulan hedef" gibi bir sayı koy.

## Lisans

[MIT](../../LICENSE-MIT) veya [Apache-2.0](../../LICENSE-APACHE), hangisini istersen. Masaüstü uygulamasındaki [Google Sans](https://github.com/googlefonts/googlesans) yazı tipi [SIL Open Font License](../../crates/balance-mcp-gui/fonts/OFL.txt) ile dağıtılır.

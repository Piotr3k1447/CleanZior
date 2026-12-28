<img src="docs/logo.png" width="96" alt="Logo CleanZior">

# CleanZior

**by Nubzior** · seria **NubWare**

Szybki program do odzyskiwania miejsca na dysku w Windows. Najpierw analizuje, co można usunąć i ile to zajmuje, a usuwa dopiero po Twoim potwierdzeniu.

## Pobieranie

Obie wersje są w zakładce [Releases](../../releases/latest):

| Plik | Dla kogo |
| --- | --- |
| [CleanZior-instalator.exe](../../releases/latest/download/CleanZior-instalator.exe) | Dodaje program do menu Start i opcjonalnie na pulpit. Odinstalujesz go w ustawieniach Windows. |
| [CleanZior-portable.exe](../../releases/latest/download/CleanZior-portable.exe) | Jeden plik, który działa od razu, bez instalacji. |

Instalator nie wymaga uprawnień administratora. Kopie rejestru zostają na dysku także po odinstalowaniu.

- Windows 10 lub 11, 64-bitowy, z Microsoft Edge WebView2 (Windows 11 ma go od razu).
- Pliki nie są podpisane cyfrowo, więc Windows może pokazać ostrzeżenie SmartScreen.
- Pliki systemowe Windows wymagają uruchomienia jako administrator. Przycisk do tego jest w programie.

## Co robi

| Zakładka | Co znajduje | Jak usuwa |
| --- | --- | --- |
| **Czyszczenie** | Pliki tymczasowe, cache, logi, pozostałości i pobrane modele narzędzi AI (np. Claude, Trae) | Na stałe |
| **Duże i rzadko używane** | Pliki od 100 MB i foldery na wybranych dyskach | Do Kosza |
| **Duplikaty** | Takie same pliki od 10 MB i foldery od 50 MB | Do Kosza |

- Pozycje „Zdecyduj sam” nie są zaznaczone domyślnie.
- Grę lub program pokazuje jako jeden cały folder, nigdy w częściach.
- Listę duplikatów tworzy na podstawie próbek. Przed usunięciem porównuje całą zawartość i zawsze zostawia jedną kopię.

### Rejestr

Po czyszczeniu program sprawdza, czy w rejestrze zostały wpisy po usuniętych rzeczach. Jeśli tak, pyta, czy też je usunąć, i podaje ich rozmiar. To nie jest ogólne czyszczenie rejestru.

Przed usunięciem zapisuje kopię `.reg` w `%LOCALAPPDATA%\Cleaner\Kopie rejestru`. Dwuklik na kopii przywraca wpisy.

### Tryb awaryjny

„Uruchom w trybie awaryjnym” jeden raz restartuje komputer w trybie awaryjnym i otwiera tam program. Następny restart jest już normalny.

## Czego jeszcze nie sprawdzono

- Prawdziwego restartu do trybu awaryjnego. Ta funkcja przeszła testy tylko na symulowanym systemie.
- Czy okno programu działa w trybie awaryjnym. Jeśli się nie otworzy, program ma pokazać prostsze komunikaty.
- Usuwania wpisów rejestru wymagających administratora. Pozostałe usuwanie z rejestru sprawdzono na sztucznych wpisach.
- Działania na innych komputerach niż ten, na którym program powstał.

Usuwanie w zakładce „Czyszczenie” jest nieodwracalne, więc przejrzyj listę przed kliknięciem.

## Budowanie ze źródeł

Potrzebny jest [Rust](https://rustup.rs) i narzędzia Visual Studio C++.

```
cargo test
powershell -ExecutionPolicy Bypass -File build.ps1
```

Obie wersje powstają w folderze `dist`. Testy usuwają tylko sztuczne pliki i wpisy rejestru, które same tworzą.

Analiza w konsoli, bez usuwania:

```
cargo run --release --example scan
cargo run --release --example find D:\
```

| Miejsce | Zawartość |
| --- | --- |
| `src/catalog.rs` | Lista czyszczonych miejsc |
| `src/paths.rs` | Ochrona miejsc, których nie wolno usuwać |
| `src/engine.rs` | Analiza i usuwanie |
| `src/finder.rs` | Duże pliki i duplikaty |
| `src/registry.rs` | Wpisy w rejestrze |
| `src/safemode.rs` | Tryb awaryjny |
| `src/install.rs`, `src/setup.rs` | Instalacja, odinstalowanie i okno instalatora |
| `ui/` | Wygląd |

Lista zmian: [CHANGELOG.md](CHANGELOG.md)

## NubWare

CleanZior to pierwszy program z serii NubWare, czyli przydatnych programów by Nubzior. Wszystkie programy z serii mają na GitHubie temat [`nubware`](https://github.com/topics/nubware).

## Licencja

[MIT](LICENSE). Możesz używać, przerabiać i rozpowszechniać program, jeśli zachowasz informację o autorze.

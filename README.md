<img src="docs/logo.png" width="96" alt="Logo CleanZior">

# CleanZior

**by Nubzior** · seria **NubWare** · [English](README.en.md)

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

### Aktualizacje

Od wersji 1.2.0 program przy starcie pyta GitHuba, czy jest nowsze wydanie. Nie wysyła przy tym żadnych danych o komputerze ani plikach. Po Twojej zgodzie pobiera nową wersję, sprawdza jej sumę SHA-256 i uruchamia się ponownie. Jeśli nowa wersja nie wystartuje, wraca poprzednia.

Wersje 1.0.0 i 1.1.0 trzeba zaktualizować ręcznie.

## Języki

Polski, English, Deutsch, Español, Français, Italiano, Português (Brasil), Русский, Українська, Türkçe, 简体中文, 日本語, 한국어.

Program uruchamia się w języku Windows, a gdy go nie ma, po angielsku. Język zmienisz na dole lewego panelu, a program zapamięta wybór.

Tłumaczenia zrobiła AI i nie sprawdzały ich osoby, dla których to język ojczysty. Błąd można [zgłosić na GitHubie](../../issues). Nowy język to jeden plik w folderze `lang`. Jak go dodać, opisuje [angielskie README](README.en.md#languages).

## Co robi

| Zakładka | Co znajduje | Jak usuwa |
| --- | --- | --- |
| **Czyszczenie** | Pliki tymczasowe, cache, logi, pozostałości i pobrane modele narzędzi AI (np. Claude, Trae) | Na stałe |
| **Duże i rzadko używane** | Pliki od 100 MB i foldery na wybranych dyskach | Do Kosza |
| **Duplikaty** | Takie same pliki od 10 MB i foldery od 50 MB | Do Kosza |

- Pozycje „Zdecyduj sam” nie są zaznaczone domyślnie.
- Grę lub program pokazuje jako jeden cały folder, nigdy w częściach.
- Listę duplikatów tworzy na podstawie próbek. Przed usunięciem porównuje całą zawartość i zawsze zostawia jedną kopię.

### Pulpit

Zakładka „Pulpit” układa ikony kategoriami: gry obok gier, a programy obok podobnych programów. Luźne pliki zbiera w folderach na pulpicie, np. Dokumenty i Archiwa. Znajduje też zepsute i podwójne skróty.

- Najpierw pokazuje podgląd z Twoimi ikonami i tapetą. Pulpit zmienia się dopiero po potwierdzeniu.
- Na początku widać podgląd, gotowe układy do wyboru i krótkie podsumowanie, co się stanie. Reszta opcji jest pod przyciskiem „Dostosuj”.
- Na podglądzie przeciągniesz całe kategorie albo pojedyncze ikony, np. gry na prawo. Przycisk „Losowy układ” rozstawia grupy w innych miejscach. Zastosowany układ program zapamięta.
- Foldery zbiera w „Foldery do uporządkowania”. Te, z których korzysta działający program lub skrót, i projekty programistyczne zostają na miejscu, chyba że sam je zaznaczysz.
- Skróty nieużywane od ponad 60 dni proponuje przenieść do folderu „Rzadko używane” i podaje datę. Datę bierze z historii uruchomień Windows, a dla gier ze Steama z plików Steama. Gdy daty nie zna, pisze o tym i niczego nie zaznacza.
- Program proponuje kilka układów, np. „Najczęściej używane pod ręką”, „Gaming”, „Praca” albo „Jak najmniej ikon”, i uczy się z tych, które zatwierdzisz. Układ pojawia się tylko wtedy, gdy pasuje do pulpitu, np. „Gaming” wymaga gier. To zestaw reguł z pamięcią wyborów, a nie model językowy. Działa na Twoim komputerze i niczego nie wysyła.
- Nowe foldery dostają nazwy w języku programu. Po zmianie języka program nadal rozpoznaje te, które już utworzył.
- Kliknij ikonę na podglądzie, żeby zmienić jej kategorię. Program zapamięta poprawkę.
- Przed zmianami zapisuje kopię. Rzeczy usunięte z pulpitu trafiają do `%LOCALAPPDATA%\Cleaner\Pulpit`, skąd można je przywrócić pojedynczo lub razem z całym układem.

### Autostart

Zakładka „Autostart” pokazuje programy uruchamiane przy logowaniu: z rejestru, z folderów Autostart, ze Sklepu i z harmonogramu zadań. Możesz je wyłączyć i włączyć z powrotem. Wpisy nie są usuwane, a wyłączenie wpisu z rejestru lub folderu widać też w Menedżerze zadań. Wpisy wszystkich użytkowników i zadania harmonogramu wymagają uprawnień administratora.

### Rejestr

Po czyszczeniu program sprawdza, czy w rejestrze zostały wpisy po usuniętych rzeczach. Jeśli tak, pyta, czy też je usunąć, i podaje ich rozmiar. To nie jest ogólne czyszczenie rejestru.

Przed usunięciem zapisuje kopię `.reg` w `%LOCALAPPDATA%\Cleaner\Kopie rejestru`. Dwuklik na kopii przywraca wpisy.

### Tryb awaryjny

„Uruchom w trybie awaryjnym” jeden raz restartuje komputer w trybie awaryjnym i otwiera tam program. Następny restart jest już normalny.

## Czego jeszcze nie sprawdzono

- Prawdziwego restartu do trybu awaryjnego. Ta funkcja przeszła testy tylko na symulowanym systemie.
- Czy okno programu działa w trybie awaryjnym. Jeśli się nie otworzy, program ma pokazać prostsze komunikaty.
- Usuwania wpisów rejestru wymagających administratora. Pozostałe usuwanie z rejestru sprawdzono na sztucznych wpisach.
- Porządkowania pulpitu na kilku ekranach i z włączonym autorozmieszczaniem ikon na prawdziwym pulpicie. Autorozmieszczanie sprawdzono tylko na sztucznym.
- Wyłączania w Autostarcie prawdziwych aplikacji ze Sklepu i wpisów wymagających administratora. Sprawdzono je na sztucznych wpisach.
- Tłumaczeń przez osoby, dla których to język ojczysty. Sprawdzono tylko, czy nie brakuje tekstów i czy mieszczą się w oknie.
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
| `src/desktop.rs`, `src/deskview.rs` | Porządkowanie pulpitu |
| `src/startup.rs` | Autostart |
| `src/registry.rs` | Wpisy w rejestrze |
| `src/safemode.rs` | Tryb awaryjny |
| `src/ai_brain.rs`, `src/usage.rs` | Propozycje układu i daty ostatniego użycia |
| `src/lang.rs`, `lang/` | Języki |
| `src/update.rs` | Aktualizacje z GitHuba |
| `src/install.rs`, `src/setup.rs` | Instalacja, odinstalowanie i okno instalatora |
| `ui/` | Wygląd |

Lista zmian: [CHANGELOG.md](CHANGELOG.md)

## NubWare

CleanZior to pierwszy program z serii NubWare, czyli przydatnych programów by Nubzior. Wszystkie programy z serii mają na GitHubie temat [`nubware`](https://github.com/topics/nubware).

## Współautorzy

- [V0ID1337x](https://github.com/V0ID1337x): zakładka Autostart

## Licencja

[MIT](LICENSE). Możesz używać, przerabiać i rozpowszechniać program, jeśli zachowasz informację o autorze.

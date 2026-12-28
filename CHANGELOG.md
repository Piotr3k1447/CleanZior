# Lista zmian

Pierwsze wydanie to 1.0.0. Wersje 0.x opisują wcześniejsze etapy pracy i nie były wydane.

## 1.4.0 (2026-12-28)

- Nowy wygląd całego programu i instalatora: karty, ikony przy pozycjach, pierścień z gradientem i pasek tytułu w kolorze okna.
- Programy na listach mają ikony odczytane z komputera użytkownika.
- Prostsza zakładka Pulpit: podgląd, gotowe układy i ramka „Co się stanie” z listą przenoszonych i usuwanych rzeczy. Pozostałe opcje są pod przyciskiem „Dostosuj”.
- Nowe układy pulpitu: „Gaming” z grami na środku u dołu i „Praca” z grami schowanymi w folderach. „Gaming” pojawia się tylko wtedy, gdy na pulpicie są gry.
- Pozostałe układy są wygodniejsze: grupy łatwiej odróżnić, a środek ekranu częściej zostaje wolny. Układy prawie takie same nie są pokazywane dwa razy.
- Jeden przycisk „Losowy układ” z wyjaśnieniem zamiast dwóch losowań.
- Naprawiono start, gdy okno otwiera się w tle. Program potrafił wtedy przejść na zwykłe okienka Windows.

## 1.3.2 (2026-12-28)

- Nowa zakładka Autostart: lista programów uruchamianych przy logowaniu z rejestru, folderów Autostart, Sklepu i harmonogramu zadań.
- Programy można wyłączać i włączać z powrotem. Wpisy nie są usuwane.
- Współautor zakładki: [V0ID1337x](https://github.com/V0ID1337x).

## 1.3.1 (2026-12-28)

- 13 języków: polski, angielski, niemiecki, hiszpański, francuski, włoski, portugalski (Brazylia), rosyjski, ukraiński, turecki, chiński uproszczony, japoński i koreański.
- Program i instalator uruchamiają się w języku Windows. Język można zmienić na dole lewego panelu.
- Foldery na pulpicie dostają nazwy w wybranym języku, a te utworzone wcześniej są nadal rozpoznawane.
- README po angielsku.

## 1.3.0 (2026-12-28)

- Foldery z pulpitu trafiają do jednego folderu „Foldery do uporządkowania”.
- Foldery, z których korzysta działający program lub skrót, oraz projekty programistyczne domyślnie zostają na miejscu. Okno podaje powód i pozwala to zmienić.
- Rzadko używane skróty (ponad 60 dni) trafiają do folderu „Rzadko używane”. Widać datę ostatniego użycia z historii Windows albo Steama. Gdy daty nie ma, program niczego nie zaznacza.
- ai_brain proponuje kilka układów pulpitu, pokazuje je w podglądzie i uczy się z zatwierdzonych. Działa na komputerze użytkownika i niczego nie wysyła.
- „Układ domyślny” przywraca ustawienia programu.

## 1.2.0 (2026-12-28)

- Autoaktualizacje: program sprawdza przy starcie, czy na GitHubie jest nowsza wersja, i pyta o zgodę.
- Nowa zakładka Pulpit: układa ikony kategoriami i zbiera luźne pliki w folderach.
- Gry z jednej serii stoją obok siebie i po kolei, a launchery przy grach.
- Podgląd pulpitu po porządkach z prawdziwymi ikonami i tapetą.
- Własny układ: przeciąganie całych kategorii i pojedynczych ikon w podglądzie oraz losowanie układu.
- Zepsute i podwójne skróty na pulpicie.
- Kopia przed zmianami: cofanie całego pulpitu albo przywracanie pojedynczych rzeczy.

## 1.1.0 (2026-12-28)

- Dwie wersje do pobrania: instalator i portable.
- Instalator dodaje skrót w menu Start, opcjonalnie skrót na pulpicie i wpis na liście aplikacji Windows.
- Licencja MIT.

## 1.0.0 (2026-12-28)

- Nowa nazwa CleanZior, logo i ikona.
- Pierwsze wydanie na GitHubie.
- Folder nazwany tak jak konto w Windows nie jest proponowany do usunięcia w całości, niezależnie od nazwy konta.

## 0.4.0

- Pytanie o wpisy w rejestrze po usuniętych rzeczach, z rozmiarem i kopią zapasową.

## 0.3.0

- Gry i programy są pokazywane jako cały folder, nigdy w częściach.
- Uruchamianie w trybie awaryjnym Windows.

## 0.2.0

- Analiza innych dysków.
- Duże i rzadko używane pliki oraz foldery.
- Duplikaty plików i folderów, przenoszone do Kosza.

## 0.1.0

- Analiza i czyszczenie plików tymczasowych, cache, logów i pozostałości narzędzi AI.
- Silnik w języku Rust.

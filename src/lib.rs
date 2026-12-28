/// Nazwa widoczna dla użytkownika. Foldery danych i klucze zostają przy starej nazwie `Cleaner`,
/// żeby wcześniejsze kopie i ustawienia dalej działały.
pub const NAME: &str = "CleanZior";

pub mod catalog;
pub mod engine;
pub mod finder;
pub mod install;
pub mod paths;
pub mod registry;
pub mod safemode;
pub mod win;

use rand::{rngs::OsRng, seq::SliceRandom};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    length: usize,
    uppercase: bool,
    lowercase: bool,
    numbers: bool,
    symbols: bool,
    avoid_ambiguous: bool,
    include_similar: bool,
    easy_read: bool,
}

impl Options {
    pub fn generate(&self) -> Result<(String, String), &'static str> {
        if !(12..=64).contains(&self.length) {
            return Err("Вкажи довжину від 12 до 64 символів.");
        }
        let mut groups = Vec::new();
        for (enabled, alphabet) in [
            (self.uppercase, "ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
            (self.lowercase, "abcdefghijklmnopqrstuvwxyz"),
            (self.numbers, "0123456789"),
            (
                self.symbols,
                if self.easy_read {
                    "-_."
                } else {
                    "!@#$%&*+-=?_."
                },
            ),
        ] {
            if enabled {
                let group = alphabet
                    .chars()
                    .filter(|&character| {
                        (!self.avoid_ambiguous || !"Il1O0".contains(character))
                            && (self.include_similar || !"S5Z2B8s".contains(character))
                            && (!self.easy_read || !"Il1O0QqGg".contains(character))
                    })
                    .collect::<Vec<_>>();
                groups.push(group);
            }
        }
        if groups.is_empty() {
            return Err("Увімкни хоча б один набір символів.");
        }
        let alphabet = groups.iter().flatten().copied().collect::<Vec<_>>();
        let mut rng = OsRng;
        let mut make = |length| {
            let mut characters = groups
                .iter()
                .map(|group| *group.choose(&mut rng).expect("non-empty character set"))
                .collect::<Vec<_>>();
            while characters.len() < length {
                characters.push(*alphabet.choose(&mut rng).expect("non-empty alphabet"));
            }
            characters.shuffle(&mut rng);
            characters.into_iter().collect()
        };
        Ok((make(self.length), make(8)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enabled_sets_and_exclusions_are_applied() {
        let mut options = Options {
            length: 20,
            uppercase: true,
            lowercase: false,
            numbers: true,
            symbols: true,
            avoid_ambiguous: true,
            include_similar: false,
            easy_read: true,
        };
        let (password, example) = options.generate().unwrap();
        assert_eq!(password.len(), 20);
        assert_eq!(example.len(), 8);
        assert!(password.chars().any(|c| c.is_ascii_uppercase()));
        assert!(password.chars().any(|c| c.is_ascii_digit()));
        assert!(password.chars().any(|c| "-_.".contains(c)));
        assert!(
            !password
                .chars()
                .any(|c| c.is_ascii_lowercase() || "Il1O0S5Z2B8Q".contains(c))
        );
        options.uppercase = false;
        options.numbers = false;
        options.symbols = false;
        assert!(options.generate().is_err());
    }
}

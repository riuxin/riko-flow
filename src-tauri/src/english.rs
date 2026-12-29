use regex::{Captures, Regex};
use std::sync::LazyLock;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Region {
    #[default]
    Off,
    Mixed,
    India,
    Us,
    Britain,
}
pub fn language(code: &str) -> &str {
    if code.eq_ignore_ascii_case("en")
        || code.to_ascii_lowercase().starts_with("en-")
        || code.to_ascii_lowercase().starts_with("en_")
    {
        "en"
    } else {
        code
    }
}
impl Region {
    pub fn select(setting: &str, lang: &str) -> Self {
        if language(lang) != "en" {
            return Self::Off;
        }
        match setting {
            "Indian English" => Self::India,
            "American English" => Self::Us,
            "British English" => Self::Britain,
            "Personal only" => Self::Off,
            _ => Self::Mixed,
        }
    }
    pub fn locale(self) -> Option<&'static str> {
        match self {
            Self::India => Some("en-IN"),
            Self::Us => Some("en-US"),
            Self::Britain => Some("en-GB"),
            _ => None,
        }
    }
    pub fn terms(self) -> impl Iterator<Item = String> {
        let list=match self{
            Self::Off=>"",
            Self::Mixed=>"Delhi, Los Angeles, London, LA, New Delhi, NCR, UPI, lakh, crore, rupees, California, ZIP code, dollars, postcode, Tube, pounds",
            Self::India=>"Delhi, New Delhi, Delhi NCR, Connaught Place, Gurugram, Noida, Dwarka, Delhi Metro, Bengaluru, Mumbai, lakh, crore, rupees, UPI, Aadhaar, PIN code, GST, Diwali, prepaid, maths, colour, centre",
            Self::Us=>"Los Angeles, LA, LAX, Santa Monica, Hollywood, Pasadena, Beverly Hills, California, ZIP code, freeway, apartment, paycheck, dollars, neighborhood, color, center, organize",
            Self::Britain=>"London, Westminster, Camden, Leicester Square, Heathrow, Paddington, Tube, Oyster card, postcode, railway station, flat, petrol, pounds, NHS, colour, centre, organise"
        };
        list.split(", ")
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
    }
}
const SPELLINGS: &[(&str, &str)] = &[
    ("color", "colour"),
    ("colors", "colours"),
    ("favorite", "favourite"),
    ("favorites", "favourites"),
    ("behavior", "behaviour"),
    ("neighbor", "neighbour"),
    ("neighbors", "neighbours"),
    ("neighborhood", "neighbourhood"),
    ("labor", "labour"),
    ("honor", "honour"),
    ("flavor", "flavour"),
    ("humor", "humour"),
    ("organize", "organise"),
    ("organized", "organised"),
    ("organization", "organisation"),
    ("recognize", "recognise"),
    ("apologize", "apologise"),
    ("customize", "customise"),
    ("analyze", "analyse"),
    ("center", "centre"),
    ("centers", "centres"),
    ("theater", "theatre"),
    ("traveling", "travelling"),
    ("traveled", "travelled"),
    ("canceled", "cancelled"),
    ("canceling", "cancelling"),
    ("defense", "defence"),
    ("gray", "grey"),
    ("aluminum", "aluminium"),
    ("jewelry", "jewellery"),
];
fn same_case(from: &str, to: &str) -> String {
    if from.bytes().all(|b| b.is_ascii_uppercase()) {
        return to.to_ascii_uppercase();
    }
    let mut out = to.to_string();
    if from.starts_with(char::is_uppercase) {
        out[..1].make_ascii_uppercase();
    }
    out
}
fn spelling(text: &str, setting: &str, protected: &[String]) -> String {
    let us = match setting {
        "US" => true,
        "India" | "UK" => false,
        _ => return text.into(),
    };
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\S+").unwrap());
    TOKEN
        .replace_all(text, |c: &Captures| {
            let token = &c[0];
            let word = token.trim_matches(|ch: char| !ch.is_alphanumeric());
            if !word.is_ascii()
                || word.is_empty()
                || token.contains(['/', '@', '_', '\\', '#'])
                || protected
                    .iter()
                    .any(|p| p.split_whitespace().any(|w| w.eq_ignore_ascii_case(word)))
            {
                return token.to_owned();
            }
            for &(american, british) in SPELLINGS {
                let (from, to) = if us {
                    (british, american)
                } else {
                    (american, british)
                };
                if word.eq_ignore_ascii_case(from) {
                    return token.replacen(word, &same_case(word, to), 1);
                }
            }
            token.to_owned()
        })
        .into_owned()
}

fn agreement(text: &str) -> String {
    static SUBJECT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(i|he|she|it|you|we|they) +(is|am|are|was|were|has|have|doesn['’]t|don['’]t|does|do)\b").unwrap()
    });
    SUBJECT
        .replace_all(text, |c: &Captures| {
            let subject = c[1].to_ascii_lowercase();
            let singular = matches!(subject.as_str(), "he" | "she" | "it");
            let verb = c[2].to_ascii_lowercase().replace('’', "'");
            let fixed = match verb.as_str() {
                "is" | "am" | "are" if subject == "i" => "am",
                "is" | "am" | "are" if singular => "is",
                "is" | "am" | "are" => "are",
                "was" if !singular && subject != "i" => "were",
                "has" if !singular => "have",
                "have" if singular && c.get(0).unwrap().start() == 0 => "has",
                "don't" | "doesn't" if singular => "does not",
                "don't" | "doesn't" => "do not",
                _ => return c[0].to_owned(),
            };
            format!("{} {fixed}", &c[1])
        })
        .into_owned()
}

// Preserve word-internal apostrophes, decimal points and technical tokens.
// Pause punctuation becomes a single comma, never a sentence boundary.
fn pauses(text: &str, period: bool) -> String {
    static PART: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)https?://[^\s<>]+|[\w.+-]+@[\w.-]+\.\w+|(?:[\w-]+\.)+[\w-]+(?:/[\w./-]+)?%?|(?:[$£₹€]\s?)?\d+(?:[.,:]\d+)*\w*%?|\w+(?:\+\+|\#)|[\pL\pM\d_]+(?:['’][\pL\pM]+)*|[^\s]").unwrap()
    });
    let mut result = String::new();
    let mut comma = false;
    let mut connector = false;
    for part in PART.find_iter(text) {
        let w = part.as_str();
        if matches!(
            w,
            "," | "." | ";" | ":" | "!" | "?" | "…" | "—" | "–" | "।" | "。"
        ) {
            comma = true;
            continue;
        }
        let w = match w {
            "-" | "−"
                if text[part.end()..].starts_with(|c: char| c.is_ascii_digit())
                    && (part.start() == 0
                        || text[..part.start()].ends_with(char::is_whitespace)) =>
            {
                "minus"
            }
            "&" => "and",
            "+" => "plus",
            "=" => "equals",
            _ => w,
        };
        if w == "-" {
            if text[..part.start()].ends_with(char::is_whitespace)
                || text[part.end()..].starts_with(char::is_whitespace)
            {
                comma = true;
            }
            continue;
        }
        if !w.chars().any(char::is_alphanumeric) {
            continue;
        }
        if !result.is_empty() {
            if comma && !connector {
                result.push(',');
            }
            result.push(' ');
        }
        let word = w.trim_end_matches(['.', ',', '?', '!', ':', ';']);
        if comma
            && matches!(
                word,
                "And"
                    | "Or"
                    | "But"
                    | "That"
                    | "To"
                    | "For"
                    | "With"
                    | "Because"
                    | "So"
                    | "Go"
                    | "Make"
                    | "Get"
                    | "Then"
                    | "Which"
                    | "When"
                    | "The"
                    | "In"
                    | "On"
                    | "If"
                    | "At"
            )
        {
            result.push_str(&word.to_ascii_lowercase());
        } else {
            result.push_str(word);
        }
        connector = matches!(
            word.to_ascii_lowercase().as_str(),
            "and"
                | "or"
                | "but"
                | "the"
                | "a"
                | "an"
                | "to"
                | "with"
                | "for"
                | "because"
                | "that"
                | "my"
                | "your"
                | "is"
                | "are"
                | "was"
                | "at"
                | "of"
                | "on"
                | "in"
                | "it"
                | "i"
                | "we"
                | "you"
                | "they"
        );
        comma = false;
    }
    if period && !result.is_empty() {
        result.push('.');
    }
    result
}
pub fn finish(
    text: &str,
    style: &str,
    spelling_pref: &str,
    punctuation: &str,
    protected: &[String],
) -> String {
    if matches!(style, "raw" | "code") {
        return text.into();
    }
    let corrected = spelling(&agreement(text), spelling_pref, protected);
    match punctuation {
        "Original" => corrected,
        "Final period" => pauses(&corrected, true),
        _ => pauses(&corrected, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regional_vocabulary() {
        for (setting, locale, term) in [
            ("Indian English", "en-IN", "lakh"),
            ("American English", "en-US", "ZIP code"),
            ("British English", "en-GB", "postcode"),
        ] {
            let region = Region::select(setting, "en");
            assert_eq!(region.locale(), Some(locale));
            assert!(region.terms().any(|s| s == term));
            assert_eq!(language(locale), "en");
        }
        for (region, city) in [
            (Region::India, "Delhi"),
            (Region::Us, "Los Angeles"),
            (Region::Britain, "London"),
        ] {
            assert_eq!(region.terms().next().as_deref(), Some(city));
            assert!(Region::Mixed.terms().any(|term| term == city));
        }
        assert_eq!(Region::select("Indian English", "fr"), Region::Off);
        assert_eq!(Region::select("", "en"), Region::Mixed);
    }
    #[test]
    fn personal_spelling_wins() {
        assert_eq!(
            spelling("My favorite color is gray.", "India", &["Color".into()]),
            "My favourite color is grey."
        );
        assert_eq!(
            spelling("Colour centre, colour.uk", "US", &[]),
            "Color center, colour.uk"
        );
        assert_eq!(spelling("The theater", "UK", &[]), "The theatre");
        assert_eq!(
            finish("color-test.js", "code", "UK", "", &[]),
            "color-test.js"
        );
    }
    #[test]
    fn pause_is_not_a_sentence() {
        assert_eq!(
            finish(
                "We is ready. But he don't know — what now?!",
                "",
                "",
                "",
                &[]
            ),
            "We are ready, but he does not know, what now"
        );
        assert_eq!(
            pauses("Hello. And... welcome! Yes - please.", true),
            "Hello, and welcome, Yes, please."
        );
        assert_eq!(
            pauses("I paid 3.50 at example.com. Email a-b@site.co.uk.", false),
            "I paid 3.50 at example.com, Email a-b@site.co.uk"
        );
        assert_eq!(
            pauses("well-known. test.js, 2,000", false),
            "well known, test.js, 2,000"
        );
        assert_eq!(
            pauses("It costs $20.50, or 50% of the price.", false),
            "It costs $20.50, or 50% of the price"
        );
        assert_eq!(
            pauses("I want to. Go to Delhi — and then London!", false),
            "I want to go to Delhi, and then London"
        );
        assert_eq!(pauses("At -3 degrees.", false), "At minus 3 degrees");
        assert_eq!(pauses("Hello. Hello.", false), "Hello, Hello");
    }
}

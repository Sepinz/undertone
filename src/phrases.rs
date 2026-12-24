//! Ready-made sentences to start from.

pub struct Theme {
    pub name: &'static str,
    pub lines: &'static [&'static str],
}

pub const THEMES: &[Theme] = &[
    Theme {
        name: "Deep sleep",
        lines: &[
            "I am safe in my bed",
            "My body is heavy and warm",
            "I let go of today",
            "Each breath takes me deeper",
            "My thoughts grow quiet",
            "Nothing needs me right now",
            "Sleep comes easily to me",
            "I sleep through the night",
            "I wake up rested",
        ],
    },
    Theme {
        name: "Calm",
        lines: &[
            "I breathe slowly",
            "I am calm",
            "I have time",
            "My shoulders are loose",
            "I can let this moment be",
            "I handle one thing at a time",
            "Peace is always near me",
            "This moment is enough",
        ],
    },
    Theme {
        name: "Confidence",
        lines: &[
            "I trust myself",
            "I speak clearly",
            "My voice matters",
            "I stand tall",
            "I belong here",
            "I can do hard things",
            "I learn from every try",
            "I finish what I start",
        ],
    },
    Theme {
        name: "Self-love",
        lines: &[
            "I am enough as I am",
            "I am kind to myself",
            "I deserve good things",
            "I accept my body",
            "I forgive myself",
            "I am proud of how far I have come",
            "I am worthy of love",
            "I take good care of myself",
        ],
    },
    Theme {
        name: "Focus",
        lines: &[
            "I do one thing at a time",
            "My mind is clear",
            "I start with ease",
            "I enjoy deep work",
            "Distractions pass me by",
            "I remember what I read",
            "I finish and then I rest",
        ],
    },
    Theme {
        name: "Motivation",
        lines: &[
            "I begin today",
            "Small steps take me far",
            "I have the energy I need",
            "I keep my promises to myself",
            "I enjoy making progress",
            "I get back up",
            "My goals are within reach",
        ],
    },
    Theme {
        name: "Healthy habits",
        lines: &[
            "I choose what is good for me",
            "I enjoy moving my body",
            "I drink water often",
            "I stop when I have had enough",
            "I rest when I am tired",
            "Good habits come naturally to me",
            "I feel stronger every week",
        ],
    },
    Theme {
        name: "Gratitude",
        lines: &[
            "I am thankful for this day",
            "I notice small good things",
            "There is beauty around me",
            "I am thankful for the people I love",
            "Good things find me",
            "My life is full",
        ],
    },
    // A wish with a plan for what may get in the way does better than a wish alone.
    Theme {
        name: "Small steps",
        lines: &[
            "I know what I want",
            "I can see myself there",
            "If I feel tired, I still take one small step",
            "If I feel like waiting, I start with two minutes",
            "If I slip, I begin again right away",
            "If I doubt myself, I remember how far I have come",
            "Every small step counts",
        ],
    },
];

/// `text` with a theme's lines after it, leaving out the ones already there.
pub fn add_to<'a>(text: &'a str, theme: impl IntoIterator<Item = &'a str>) -> String {
    let there: Vec<String> = text.lines().map(|l| l.trim().to_lowercase()).collect();
    let new = theme
        .into_iter()
        .filter(|line| !there.contains(&line.to_lowercase()));
    let start = text.trim_end();
    let mut all: Vec<&str> = Vec::new();
    if !start.is_empty() {
        all.push(start);
    }
    all.extend(new);
    all.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MAX_LINE_CHARS, MAX_LINES};

    #[test]
    fn lines_are_added_once_and_nothing_is_lost() {
        let calm = || THEMES[1].lines.iter().copied();
        let first = add_to("My own line\n\n", calm());
        assert!(first.starts_with("My own line\nI breathe slowly\n"));
        assert_eq!(add_to(&first, calm()), first);
        assert_eq!(add_to("", calm()).lines().count(), calm().count());
        assert!(!add_to("i am CALM", calm()).contains("\nI am calm"));
    }

    #[test]
    fn every_theme_fits_and_repeats_nothing() {
        let all: Vec<&str> = THEMES.iter().flat_map(|t| t.lines).copied().collect();
        assert!(all.len() < MAX_LINES);
        for (i, line) in all.iter().enumerate() {
            assert!(line.len() < MAX_LINE_CHARS && line.trim() == *line);
            assert!(!all[..i].contains(line), "{line}");
        }
    }
}

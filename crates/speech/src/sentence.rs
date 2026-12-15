/// Splits spoken scripts into natural short sentences so TTS begins playing
/// on the first clause and barge-in aborts cleanly between sentences.
pub fn split_sentences(text: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut current = String::new();

    for ch in text.chars() {
        current.push(ch);
        if matches!(ch, '.' | '!' | '?' | '\n') {
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                sentences.push(trimmed.to_string());
            }
            current.clear();
        }
    }

    let tail = current.trim();
    if !tail.is_empty() {
        sentences.push(tail.to_string());
    }

    sentences
}

/// Local fast-path voice commands intercepted inside the daemon without burning an agent turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceCommand {
    Repeat,
    ReadOptions,
    AcceptRecommendation,
    NextQuestion,
    PreviousQuestion,
    JumpToQuestion(usize),
    SubmitRound,
}

/// Detects pure navigation commands while leaving hybrid answers
/// (e.g. "Take the recommendation, except use SQLite") untouched for the LLM.
pub fn detect_local_command(transcript: &str) -> Option<VoiceCommand> {
    let norm = transcript
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c.is_whitespace() { c } else { ' ' })
        .collect::<String>();
    let cleaned = norm.split_whitespace().collect::<Vec<_>>().join(" ");

    match cleaned.as_str() {
        "repeat" | "repeat that" | "say that again" | "read that again" | "replay" => {
            Some(VoiceCommand::Repeat)
        }
        "read options" | "read the options" | "options" | "skip to options" => {
            Some(VoiceCommand::ReadOptions)
        }
        "take the recommendation"
        | "accept recommendation"
        | "accept the recommendation"
        | "go with the recommendation"
        | "sounds good"
        | "agree"
        | "yes recommendation" => Some(VoiceCommand::AcceptRecommendation),
        "next" | "skip" | "skip for now" | "next question" => Some(VoiceCommand::NextQuestion),
        "back" | "go back" | "previous" | "previous question" => {
            Some(VoiceCommand::PreviousQuestion)
        }
        "submit" | "submit round" | "send answers" | "finish round" => {
            Some(VoiceCommand::SubmitRound)
        }
        other => {
            if let Some(rest) = other
                .strip_prefix("go to question ")
                .or_else(|| other.strip_prefix("question "))
                .or_else(|| other.strip_prefix("go back to "))
            {
                let parsed = match rest {
                    "one" | "1" => Some(0),
                    "two" | "2" => Some(1),
                    "three" | "3" => Some(2),
                    "four" | "4" => Some(3),
                    "five" | "5" => Some(4),
                    "six" | "6" => Some(5),
                    _ => rest.parse::<usize>().ok().and_then(|n| n.checked_sub(1)),
                };
                if let Some(idx) = parsed {
                    return Some(VoiceCommand::JumpToQuestion(idx));
                }
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_hybrid_answers() {
        assert_eq!(
            detect_local_command("Take the recommendation, except keep Postgres"),
            None
        );
    }

    #[test]
    fn detects_pure_commands() {
        assert_eq!(
            detect_local_command("Take the recommendation."),
            Some(VoiceCommand::AcceptRecommendation)
        );
        assert_eq!(
            detect_local_command("Go back to 2"),
            Some(VoiceCommand::JumpToQuestion(1))
        );
    }
}

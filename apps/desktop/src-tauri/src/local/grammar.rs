pub(super) enum Intent<'a> {
    Time,
    Date,
    Calculate(&'a str),
    Launch(App),
    OpenFolder,
    Search(&'a str),
    AddNote(&'a str),
    ReadNote,
    AddReminder(&'a str),
    ReadReminders,
    Diagnostics,
}

impl Intent<'_> {
    pub(super) fn action(&self) -> &'static str {
        match self {
            Self::Time => "time",
            Self::Date => "date",
            Self::Calculate(_) => "calculate",
            Self::Launch(_) => "launch_app",
            Self::OpenFolder => "open_approved_folder",
            Self::Search(_) => "find_approved_file",
            Self::AddNote(_) => "create_note",
            Self::ReadNote => "read_note",
            Self::AddReminder(_) => "create_reminder",
            Self::ReadReminders => "read_reminders",
            Self::Diagnostics => "diagnostics",
        }
    }
}

pub(super) enum App {
    Calculator,
    Notepad,
    Paint,
}

fn ascii_prefix<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    let candidate = value.get(..prefix.len())?;
    candidate
        .eq_ignore_ascii_case(prefix)
        .then(|| value[prefix.len()..].trim_start())
}

pub(super) fn parse(transcript: &str) -> Option<Intent<'_>> {
    let transcript = transcript
        .trim()
        .trim_end_matches(['?', '!', '.'])
        .trim_end();
    let transcript = ascii_prefix(transcript, "sana,")
        .or_else(|| ascii_prefix(transcript, "sana "))
        .unwrap_or(transcript);
    let lower = transcript.to_lowercase();
    let exact = match lower.as_str() {
        "time"
        | "what time is it"
        | "what time is it now"
        | "current time"
        | "what is the time"
        | "இப்போது நேரம் என்ன"
        | "நேரம் என்ன"
        | "time என்ன"
        | "time enna" => Intent::Time,
        "date"
        | "what is the date"
        | "what is today's date"
        | "today's date"
        | "இன்றைய தேதி என்ன"
        | "தேதி என்ன"
        | "date என்ன"
        | "date enna" => Intent::Date,
        "open calculator"
        | "launch calculator"
        | "open the calculator"
        | "கால்குலேட்டரை திற"
        | "கால்குலேட்டரை திறந்து விடு"
        | "calculator திற"
        | "calculator திறந்து விடு"
        | "calculator open pannu" => Intent::Launch(App::Calculator),
        "open notepad" | "launch notepad" => Intent::Launch(App::Notepad),
        "open paint" | "launch paint" => Intent::Launch(App::Paint),
        "open my approved folder" | "open approved folder" | "open my approved project folder" => {
            Intent::OpenFolder
        }
        "read my note" | "read my latest note" | "read note" | "என் குறிப்பை படி" => {
            Intent::ReadNote
        }
        "read reminders" | "read my reminders" | "list reminders" | "what are my reminders" => {
            Intent::ReadReminders
        }
        "show diagnostics" | "diagnostics" => Intent::Diagnostics,
        _ => {
            if let Some(expression) = ascii_prefix(transcript, "calculate ") {
                return Some(Intent::Calculate(expression));
            }
            for prefix in [
                "take a note ",
                "create a note ",
                "make a note ",
                "note ",
                "குறிப்பு ",
            ] {
                if let Some(text) = ascii_prefix(transcript, prefix) {
                    return Some(Intent::AddNote(
                        text.trim_start_matches([':', ',']).trim_start(),
                    ));
                }
            }
            if let Some(instruction) = ascii_prefix(transcript, "remind me in ") {
                return Some(Intent::AddReminder(instruction));
            }
            if let Some(query) = ascii_prefix(transcript, "find ")
                .or_else(|| transcript.strip_prefix("கண்டுபிடி ").map(str::trim_start))
            {
                for suffix in [
                    " in my approved project folder",
                    " in my approved folder",
                    " in approved folders",
                ] {
                    if let Some(end) = query.len().checked_sub(suffix.len()) {
                        if query
                            .get(end..)
                            .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix))
                        {
                            return Some(Intent::Search(&query[..end]));
                        }
                    }
                }
                return Some(Intent::Search(query));
            }
            return None;
        }
    };
    Some(exact)
}

fn parse_single_number(word: &str) -> Option<i64> {
    match word.to_ascii_lowercase().as_str() {
        "zero" => Some(0),
        "one" => Some(1),
        "two" => Some(2),
        "three" => Some(3),
        "four" => Some(4),
        "five" => Some(5),
        "six" => Some(6),
        "seven" => Some(7),
        "eight" => Some(8),
        "nine" => Some(9),
        "ten" => Some(10),
        "eleven" => Some(11),
        "twelve" => Some(12),
        "thirteen" => Some(13),
        "fourteen" => Some(14),
        "fifteen" => Some(15),
        "sixteen" => Some(16),
        "seventeen" => Some(17),
        "eighteen" => Some(18),
        "nineteen" => Some(19),
        "twenty" => Some(20),
        "thirty" => Some(30),
        "forty" => Some(40),
        "fifty" => Some(50),
        "sixty" => Some(60),
        "seventy" => Some(70),
        "eighty" => Some(80),
        "ninety" => Some(90),
        _ => word.parse().ok(),
    }
}

fn parse_number(value: &str) -> Option<i64> {
    let value = value.trim();
    if let Some(number) = parse_single_number(value) {
        return Some(number);
    }
    let (value, negative) =
        ascii_prefix(value, "negative ").map_or((value, false), |rest| (rest, true));
    let parsed = parse_single_number(value).or_else(|| parse_tens(value))?;
    if negative {
        parsed.checked_neg()
    } else {
        Some(parsed)
    }
}

fn parse_tens(value: &str) -> Option<i64> {
    let (tens, unit) = value.split_once([' ', '-'])?;
    let tens = parse_single_number(tens)?;
    let unit = parse_single_number(unit)?;
    if (20..=90).contains(&tens) && tens % 10 == 0 && (1..=9).contains(&unit) {
        Some(tens + unit)
    } else {
        None
    }
}

pub(super) fn reminder_parts(instruction: &str) -> Option<(i64, i64, &str)> {
    let lower = instruction.to_ascii_lowercase();
    let end = lower.find(" to ")?;
    let (amount, units) = lower[..end].trim_end().rsplit_once(char::is_whitespace)?;
    let amount = parse_number(amount)?;
    let units = match units {
        "second" | "seconds" => 1,
        "minute" | "minutes" => 60,
        "hour" | "hours" => 3600,
        "day" | "days" => 86400,
        _ => return None,
    };
    let text = instruction[end + 4..].trim_start();
    let total = amount.checked_mul(units)?;
    (total > 0 && total <= 365 * 86_400 && !text.is_empty()).then_some((amount, units, text))
}

pub(super) fn calculate(expression: &str) -> String {
    if expression.len() > 120 {
        return "Say a calculation with two numbers.".into();
    }
    let expression = expression.to_ascii_lowercase();
    for (needle, operator) in [
        (" multiplied by ", '*'),
        (" divided by ", '/'),
        (" times ", '*'),
        (" plus ", '+'),
        (" minus ", '-'),
        (" over ", '/'),
        (" × ", '*'),
        (" ÷ ", '/'),
        (" x ", '*'),
    ] {
        if let Some((left, right)) = expression.split_once(needle) {
            return arithmetic(left, operator, right);
        }
    }
    if let Some((index, operator)) = expression
        .char_indices()
        .find(|&(index, ch)| index > 0 && matches!(ch, '+' | '-' | '*' | '/' | '×' | '÷'))
    {
        let right = &expression[index + operator.len_utf8()..];
        let operator = match operator {
            '×' => '*',
            '÷' => '/',
            op => op,
        };
        return arithmetic(&expression[..index], operator, right);
    }
    "Say a calculation with two numbers, such as 18 times 24.".into()
}

fn arithmetic(left: &str, operator: char, right: &str) -> String {
    let (Some(left), Some(right)) = (parse_number(left.trim()), parse_number(right.trim())) else {
        return "Say a calculation with two whole numbers.".into();
    };
    if operator == '/' && right == 0 {
        return "Division by zero is undefined.".into();
    }
    if operator == '/' && left.checked_rem(right).is_some_and(|value| value != 0) {
        return format!("Approximately {:.8}.", left as f64 / right as f64);
    }
    let result = match operator {
        '+' => left.checked_add(right),
        '-' => left.checked_sub(right),
        '*' => left.checked_mul(right),
        '/' => left.checked_div(right),
        _ => None,
    };
    result.map_or_else(
        || "That result is outside the supported range.".into(),
        |number| format!("{number}."),
    )
}

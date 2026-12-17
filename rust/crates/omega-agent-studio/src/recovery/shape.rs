//! Syntax checks for recovery shapes the workspace has no parser crate for.

/// Whether bytes are a structurally valid TOML document.
///
/// This is deliberately a syntax check, not a deserializer: it understands
/// table headers, assignments, comments, quoted strings, arrays and inline
/// tables, and rejects malformed statements and unterminated constructs. Bare
/// scalar values are restricted to the forms TOML permits instead of accepting
/// arbitrary text as a string.
pub(crate) fn toml_is_whole(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let chars: Vec<char> = text.chars().collect();
    let mut statement = String::new();
    let mut equals_at = None;
    let mut stack = Vec::new();
    let mut quote = Quote::None;
    let mut index = 0usize;
    while index < chars.len() {
        let character = chars[index];
        if quote != Quote::None {
            statement.push(character);
            match quote {
                Quote::Basic | Quote::Literal => {
                    if character == '\n' {
                        return false;
                    }
                    if quote == Quote::Basic && character == '\\' {
                        if let Some(next) = chars.get(index + 1) {
                            statement.push(*next);
                            index += 2;
                            continue;
                        }
                    }
                    if (quote == Quote::Basic && character == '"')
                        || (quote == Quote::Literal && character == '\'')
                    {
                        quote = Quote::None;
                    }
                }
                Quote::MultiBasic | Quote::MultiLiteral => {
                    let delimiter = if quote == Quote::MultiBasic {
                        '"'
                    } else {
                        '\''
                    };
                    if character == delimiter
                        && chars.get(index + 1) == Some(&delimiter)
                        && chars.get(index + 2) == Some(&delimiter)
                    {
                        statement.push(delimiter);
                        statement.push(delimiter);
                        index += 2;
                        quote = Quote::None;
                    } else if quote == Quote::MultiBasic && character == '\\' {
                        if let Some(next) = chars.get(index + 1) {
                            statement.push(*next);
                            index += 1;
                        }
                    }
                }
                Quote::None => unreachable!(),
            }
            index += 1;
            continue;
        }
        match character {
            '"' | '\'' => {
                let triple = chars.get(index + 1) == Some(&character)
                    && chars.get(index + 2) == Some(&character);
                quote = match (character, triple) {
                    ('"', true) => Quote::MultiBasic,
                    ('"', false) => Quote::Basic,
                    ('\'', true) => Quote::MultiLiteral,
                    ('\'', false) => Quote::Literal,
                    _ => unreachable!(),
                };
                statement.push(character);
                if triple {
                    statement.push(character);
                    statement.push(character);
                    index += 2;
                }
            }
            '#' => {
                while index < chars.len() && chars[index] != '\n' {
                    index += 1;
                }
                continue;
            }
            '[' | '{' => {
                stack.push(character);
                statement.push(character);
            }
            ']' | '}' => {
                let expected = if character == ']' { '[' } else { '{' };
                if stack.pop() != Some(expected) {
                    return false;
                }
                statement.push(character);
            }
            '=' if stack.is_empty() && equals_at.is_none() => {
                equals_at = Some(statement.len());
                statement.push(character);
            }
            '\n' if stack.is_empty() => {
                if !valid_statement(&statement, equals_at) {
                    return false;
                }
                statement.clear();
                equals_at = None;
            }
            other => statement.push(other),
        }
        index += 1;
    }
    quote == Quote::None && stack.is_empty() && valid_statement(&statement, equals_at)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Quote {
    None,
    Basic,
    Literal,
    MultiBasic,
    MultiLiteral,
}

fn valid_statement(statement: &str, equals_at: Option<usize>) -> bool {
    let trimmed = statement.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.starts_with('[') {
        let inner = if trimmed.starts_with("[[") && trimmed.ends_with("]]") {
            &trimmed[2..trimmed.len() - 2]
        } else if trimmed.starts_with('[') && trimmed.ends_with(']') {
            &trimmed[1..trimmed.len() - 1]
        } else {
            return false;
        };
        return !inner.trim().is_empty() && equals_at.is_none();
    }
    let Some(equals_at) = equals_at else {
        return false;
    };
    let key = statement[..equals_at].trim();
    let value = statement[equals_at + 1..].trim();
    !key.is_empty() && valid_value(value)
}

fn valid_value(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    if value.starts_with(['[', '{', '"', '\'']) {
        return true;
    }
    matches!(
        value,
        "true" | "false" | "inf" | "+inf" | "-inf" | "nan" | "+nan" | "-nan"
    ) || value.starts_with(|character: char| {
        character.is_ascii_digit() || character == '+' || character == '-'
    })
}

#[cfg(test)]
mod tests {
    use super::toml_is_whole;

    #[test]
    fn toml_accepts_the_clients_document_shapes() {
        assert!(toml_is_whole(b"model = \"gpt-5\"\n[mcp_servers.omega]\ncommand = \"omega\"\nargs = [\"mcp\", \"run\"]\n"));
        assert!(toml_is_whole(
            b"enabled = true\ncount = 3\nwhen = 1979-05-27\n"
        ));
        assert!(toml_is_whole(
            b"[[providers]]\nname = 'one'\ninline = { url = \"https://x/#y\" }\n"
        ));
        assert!(toml_is_whole(b"text = \"\"\"multi\nline\"\"\"\n"));
        assert!(toml_is_whole(b"# only a comment\n"));
    }

    #[test]
    fn toml_rejects_malformed_documents() {
        assert!(!toml_is_whole(b"this is not toml"));
        assert!(!toml_is_whole(b"[mcp_servers\ncommand = \"omega\"\n"));
        assert!(!toml_is_whole(b"command = \"unterminated\n"));
        assert!(!toml_is_whole(b"command = nope\n"));
        assert!(!toml_is_whole(b"= \"missing-key\"\n"));
        assert!(!toml_is_whole(b"args = [\"one\", \"two\"\n"));
        assert!(!toml_is_whole(b"inline = { key = 1 ]\n"));
    }
}

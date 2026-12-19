//! A task-local copy of the focused document. Only the latest excerpt travels
//! with the request. Earlier actions retain the model's short reading notes.
use serde_json::{json, Value};

const PAGE: usize = 6000;
const HITS: usize = 8;

pub fn excerpt(text: &str, query: &str, offset: usize) -> Value {
    if text.trim().is_empty() {
        return json!({"erro":"Nenhum texto acessível. Confira o foco ou leia pela imagem."});
    }
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        let mut chars = text.chars().skip(offset);
        let body: String = chars.by_ref().take(PAGE).collect();
        let next = chars.next().map(|_| offset + PAGE);
        return json!({"texto":body,"proximo_offset":next});
    }

    // Keep document order and nearby author/timestamp lines. Match whole
    // lines once even when the term occurs several times in a comment.
    let mut hits = Vec::new();
    let mut total = 0;
    let mut previous = "";
    for (index, line) in text.lines().enumerate() {
        let lower = line.to_lowercase();
        if let Some(pos) = lower.find(&query) {
            if total >= offset && hits.len() < HITS {
                // Unicode lowercase can change byte length.
                let mut bytes = 0;
                let before = line
                    .chars()
                    .take_while(|c| {
                        if bytes >= pos {
                            return false;
                        }
                        bytes += c.to_lowercase().map(char::len_utf8).sum::<usize>();
                        true
                    })
                    .count();
                let snippet: String = line
                    .chars()
                    .skip(before.saturating_sub(140))
                    .take(500)
                    .collect();
                hits.push(json!({"linha":index+1,"anterior":previous.chars().take(80).collect::<String>(),"trecho":snippet}));
            }
            total += 1;
        }
        if !line.trim().is_empty() {
            previous = line;
        }
    }
    let next = (total > offset + hits.len()).then_some(offset + hits.len());
    json!({"linhas_encontradas":total,"resultados":hits,"proximo_offset":next})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_do_not_split_unicode_or_drop_the_tail() {
        let text = "🙂".repeat(PAGE) + "fim";
        let first = excerpt(&text, "", 0);
        assert_eq!(first["proximo_offset"], PAGE);
        let last = excerpt(&text, "", PAGE);
        assert_eq!(last["texto"], "fim");
        assert!(last["proximo_offset"].is_null());
    }

    #[test]
    fn finds_late_matches_in_order_without_sending_the_document() {
        let text = "x".repeat(30000) + " ÁUDIO áudio\n" + &"@user\nÁudio ótimo\n".repeat(8);
        let first = excerpt(&text, "áudio", 0);
        assert_eq!(first["linhas_encontradas"], 9);
        assert_eq!(first["proximo_offset"], 8);
        assert!(first["resultados"][0]["trecho"]
            .as_str()
            .unwrap()
            .contains("ÁUDIO"));
        assert!(first.to_string().len() < 2000);
        let last = excerpt(&text, "áudio", 8);
        assert_eq!(last["resultados"][0]["anterior"], "@user");
        assert!(last["proximo_offset"].is_null());
        assert_eq!(excerpt(&text, "missing", 0)["linhas_encontradas"], 0);
    }
}

id_type!(TicketId, "ticket", "t-");

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::id::SLUG_LENGTH;

    fn folder(title: &str) -> String {
        let id: TicketId = "t-7k2m".parse().unwrap();
        id.folder_name(&title.parse().unwrap())
    }

    #[test]
    fn random_ids_parse() {
        for _ in 0..200 {
            let id = TicketId::random().unwrap();
            assert_eq!(id.to_string().parse(), Ok(id));
        }
    }

    #[test]
    fn ids_that_could_escape_a_folder_are_refused() {
        for text in [
            "", "t", "t-", "-t", "t--a", "../t-a", "t-a/b", "T-7K2M", "t-a b",
        ] {
            assert!(text.parse::<TicketId>().is_err(), "{text:?}");
        }
    }

    #[test]
    fn folder_names_use_the_words_of_the_title() {
        assert_eq!(
            folder("Fix the: Board's  JSON!"),
            "t-7k2m-fix-the-board-s-json"
        );
        assert_eq!(folder("日本語"), "t-7k2m");
        assert_eq!(folder(&"a".repeat(SLUG_LENGTH + 1)), "t-7k2m");
        assert!(folder(&"word ".repeat(40)).len() <= "t-7k2m-".len() + SLUG_LENGTH);
    }

    #[test]
    fn an_id_names_only_folders_it_starts_as_a_whole() {
        let id: TicketId = "t-7k2m".parse().unwrap();
        assert!(id.may_name(Path::new("t-7k2m")));
        assert!(id.may_name(Path::new("inbox/t-7k2m-title")));
        assert!(!id.may_name(Path::new("inbox/t-7k2mx-title")));
    }
}

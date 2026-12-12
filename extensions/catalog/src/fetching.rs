use crate::mozaic_catalog::{Store, StoreAboutRead, StoresFetched};
use crate::store;
use mozaic_reactor::{Command, Process};

const CURL: &str = "curl";
const DATE: &str = "date";
const FROM: &str = "/";
const WITHIN_SECONDS: &str = "20";
const SAID: usize = 2;
const ABOUT_CHARS: usize = 20_000;
const NOW: &str = "just now";

fn curl_args(url: &str) -> Vec<&str> {
    vec![
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--max-time",
        WITHIN_SECONDS,
        "--url",
        url,
    ]
}

async fn page(url: &str) -> Result<String, String> {
    let output = Process::run(&Command::new(CURL, &curl_args(url), FROM)).await;
    if output.succeeded() {
        Ok(output.text())
    } else {
        Err(output.tail(SAID))
    }
}

async fn store_at(url: &str) -> Store {
    match page(url).await {
        Ok(markdown) => Store {
            url: url.to_owned(),
            entries: store::entries(&markdown),
            failed: None,
        },
        Err(why) => Store {
            url: url.to_owned(),
            entries: Vec::new(),
            failed: Some(if why.is_empty() {
                "curl said nothing".to_owned()
            } else {
                why
            }),
        },
    }
}

async fn now() -> String {
    let output = Process::run(&Command::new(DATE, &["+%b %-d, %H:%M"], FROM)).await;
    output
        .lines
        .first()
        .filter(|_| output.succeeded())
        .cloned()
        .unwrap_or_else(|| NOW.to_owned())
}

pub async fn stores(links: &[String]) -> StoresFetched {
    let mut read = Vec::new();
    for link in links {
        read.push(store_at(link.trim()).await);
    }
    StoresFetched {
        stores: read,
        fetched: now().await,
    }
}

pub async fn about(link: &str) -> StoreAboutRead {
    let text = match store::about_url(link) {
        Some(url) => page(&url).await.ok(),
        None => None,
    };
    StoreAboutRead {
        link: link.to_owned(),
        text: text
            .map(|markdown| store::without_pictures(&markdown))
            .filter(|markdown| !markdown.is_empty())
            .map(|markdown| markdown.chars().take(ABOUT_CHARS).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_goes_after_url_so_it_can_never_be_read_as_an_option() {
        let args = curl_args("-oops");
        assert_eq!(args[args.len() - 2..], ["--url", "-oops"]);
        assert!(args.contains(&"--max-time"));
    }
}

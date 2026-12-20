use anyhow::{bail, Result};
use doplarr::providers::UserFacingError;
use doplarr::config::{BackendConfig, ChaptarrFormat};
use doplarr::providers::{
    ratatoskr_identity, ratatoskr_title_match, MediaBackend, RatatoskrChaptarr,
};

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();

    let requesting = args.len() == 7 && matches!(args[3].as_str(), "request" | "check");

    if args.len() != 3 && !requesting {
        bail!("Invalid adapter arguments");
    }

    if requesting && args[4..7].iter().any(|v| v.trim().is_empty()) {
        bail!("Missing selected identity");
    }

    let format = match args[1].as_str() {
        "ebook" => ChaptarrFormat::Ebook,
        "audiobook" => ChaptarrFormat::Audiobook,
        _ => bail!("Unsupported format"),
    };

    let config = BackendConfig::Chaptarr {
        url: std::env::var("CHAPTARR_URL")?,
        api_key: std::env::var("CHAPTARR_API_KEY")?,
        format,
        ebook_rootfolder: std::env::var("CHAPTARR_EBOOK_ROOTFOLDER").ok(),
        audiobook_rootfolder: std::env::var("CHAPTARR_AUDIOBOOK_ROOTFOLDER").ok(),
        ebook_quality_profile: std::env::var("CHAPTARR_EBOOK_QUALITY_PROFILE").ok(),
        audiobook_quality_profile: std::env::var("CHAPTARR_AUDIOBOOK_QUALITY_PROFILE").ok(),
        ebook_metadata_profile: std::env::var("CHAPTARR_EBOOK_METADATA_PROFILE").ok(),
        audiobook_metadata_profile: std::env::var("CHAPTARR_AUDIOBOOK_METADATA_PROFILE").ok(),
        openlibrary_covers: Some(false),
    };

    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;

    let backend = RatatoskrChaptarr::connect(config, client)
        .await
        .map_err(|_| anyhow::anyhow!("Backend connection failed"))?;

    let items = backend.search(&args[2])
        .await
        .map_err(|_| anyhow::anyhow!("Backend search failed"))?;

    if requesting {
        let mut matches = items.into_iter().filter(|item| {
            ratatoskr_identity(&**item).is_some_and(|id| {
                id["provider_author_id"].as_str() == Some(args[4].as_str())
                    && id["provider_book_id"].as_str() == Some(args[5].as_str())
                    && id["provider_edition_id"].as_str() == Some(args[6].as_str())
            })
        });

        let item = matches.next()
            .ok_or_else(|| anyhow::anyhow!("Selected identity unavailable"))?;

        if matches.next().is_some() {
            bail!("Selected identity ambiguous");
        }

        let requester_id: u64 = std::env::var("RATATOSKR_REQUESTER_ID")?.parse()?;

        if requester_id == 0 {
            bail!("Invalid requester");
        }

        backend.additional_details(&*item).await
            .map_err(|_| anyhow::anyhow!("Request preparation refused"))?;

        if args[3] == "check" {
            println!("Preparation checks passed");
            return Ok(());
        }

        let receipt = backend.request_with_receipt(item).await
            .map_err(|error| {
                let reason = match error.downcast_ref::<UserFacingError>() {
                    Some(user) if user.0.contains("safe local book row") =>
                        "Local book resolution refused",
                    Some(user) if user.0.contains("resolved a different work") =>
                        "Work identity mismatch",
                    Some(user) if user.0.contains("no usable") =>
                        "No usable edition",
                    Some(user) if user.0.contains("did not confirm") =>
                        "Search acknowledgement missing",
                    Some(_) => "Doplarr user-facing refusal",
                    None => "Doplarr internal fulfillment failure",
                };
                anyhow::anyhow!("{reason}")
            })?;

        println!("{}", serde_json::json!({
            "scope": args[1],
            "state": "submitted",
            "local_book_id": receipt["local_book_id"],
            "command_id": receipt["command_id"],
        }));

        return Ok(());
    }

    let results: Vec<_> = items.iter()
        .filter_map(|item| {
            let mut identity = ratatoskr_identity(&**item)?;
            let tier = ratatoskr_title_match(
                identity["title"].as_str()?,
                &args[2],
            );
            identity["title_match_tier"] = serde_json::json!(tier);
            Some(identity)
        })
        .collect();

    println!("{}", serde_json::json!({
        "scope": args[1],
        "results": results,
    }));

    Ok(())
}

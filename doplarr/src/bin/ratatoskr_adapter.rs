use anyhow::{bail, Result};
use doplarr::config::{BackendConfig, ChaptarrFormat};
use doplarr::providers::{
    ratatoskr_identity, MediaBackend, RatatoskrChaptarr,
};

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();

    if args.len() != 3 {
        bail!("Usage: ratatoskr_adapter FORMAT SEARCH_TERM");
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
        ebook_rootfolder: None,
        audiobook_rootfolder: None,
        ebook_quality_profile: None,
        audiobook_quality_profile: None,
        ebook_metadata_profile: None,
        audiobook_metadata_profile: None,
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

    let results: Vec<_> = items.iter()
        .filter_map(|item| ratatoskr_identity(&**item))
        .collect();

    println!("{}", serde_json::json!({
        "scope": args[1],
        "results": results,
    }));

    Ok(())
}

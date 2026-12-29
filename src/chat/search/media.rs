//! Cited public images only. The AI connection (including its bearer
//! token) never sees these requests. A site gets no cookies or referrer.
use super::{Result, link};
use crate::{chat::Attachment, public_http};
use home_model::exchange;
use reqwest::{Url, header};
use std::time::Duration;

pub(super) const NO_PREVIEW: &str = "The catalogue did not provide a usable image preview.";
const FAILED: &str = "Could not read the public image. Try a direct cited texture or the page with the colour chart.";
const LARGE: &str = "Choose a smaller product image or PDF.";
const LIMIT: usize = 20 * 1024 * 1024;

pub(super) struct Visual {
    pub image: Attachment,
    pub source: String,
    pub page: Option<u32>,
    pub pages: Option<u32>,
}

async fn read(url: &Url, allow_html: bool) -> Result<(Vec<u8>, bool)> {
    let mut res = public_http::get(url.clone(), None, FAILED)
        .await?
        .header(
            header::ACCEPT,
            if allow_html {
                "image/jpeg, image/png, image/webp, application/pdf, text/html"
            } else {
                "image/jpeg, image/png, image/webp"
            },
        )
        .send()
        .await
        .map_err(|_| FAILED)?;
    if allow_html && matches!(res.status().as_u16(), 403 | 404) {
        return Err(NO_PREVIEW.into());
    }
    if !res.status().is_success() {
        return Err(FAILED.into());
    }
    let html = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| {
            s.split(';')
                .next()
                .is_some_and(|m| m.trim().eq_ignore_ascii_case("text/html"))
        });
    if html && !allow_html {
        return Err(FAILED.into());
    }
    let limit = if html { 2 * 1024 * 1024 } else { LIMIT };
    if res.content_length().is_some_and(|n| n > limit as u64) {
        return Err(LARGE.into());
    }
    let mut raw = Vec::new();
    while let Some(block) = res.chunk().await.map_err(|_| FAILED)? {
        if raw.len() + block.len() > limit {
            return Err(LARGE.into());
        }
        raw.extend_from_slice(&block);
    }
    Ok((raw, html))
}

// Follow at most one explicit product preview. No scripts, arbitrary links,
// embeds, recursive pages, redirects or URLs from the model's answer.
fn preview(base: &Url, bytes: &[u8]) -> Option<Url> {
    let text = std::str::from_utf8(bytes).ok()?;
    let head = text.get(
        ..text
            .to_ascii_lowercase()
            .find("</head>")
            .unwrap_or(text.len()),
    )?;
    for tag in head.split('<').skip(1) {
        let Some((tag, _)) = tag.split_once('>') else {
            continue;
        };
        let Some((name, attrs)) = tag.split_once(char::is_whitespace) else {
            continue;
        };
        if !name.eq_ignore_ascii_case("meta") || attrs.len() > 4096 {
            continue;
        }
        let Some(field) = public_http::attribute(attrs, "property")
            .or_else(|| public_http::attribute(attrs, "name"))
        else {
            continue;
        };
        if !matches!(
            field.to_ascii_lowercase().as_str(),
            "og:image" | "og:image:secure_url" | "twitter:image"
        ) {
            continue;
        }
        let Some(value) = public_http::attribute(attrs, "content") else {
            continue;
        };
        let resolved = base.join(&value.replace("&amp;", "&")).ok()?;
        let mut clean = link(resolved.as_str(), None)?;
        clean.set_fragment(None);
        return (clean != *base).then_some(clean);
    }
    None
}

fn decode(source: String, data: &[u8], page: u32, allow_pdf: bool) -> Result<Visual> {
    let (image, pages) = if allow_pdf && data.starts_with(b"%PDF-") {
        let (png, count) = exchange::product_page(data, page)?;
        (Attachment::decode(&png)?, Some(count))
    } else {
        if page != 1 {
            return Err("Only a catalogue PDF has multiple pages.".into());
        }
        (Attachment::decode(data).map_err(|_| FAILED)?, None)
    };
    Ok(Visual {
        image,
        source,
        page: pages.map(|_| page),
        pages,
    })
}

pub(super) async fn load(mut url: Url, page: u32) -> Result<Visual> {
    let read = |url: Url, html: bool| async move {
        tokio::time::timeout(Duration::from_secs(16), read(&url, html))
            .await
            .map_err(|_| FAILED)?
    };
    let (mut data, html) = read(url.clone(), true).await?;
    if html {
        if page != 1 {
            return Err(FAILED.into());
        }
        url = preview(&url, &data).ok_or(NO_PREVIEW)?;
        data = read(url.clone(), false).await?.0;
    }
    tokio::task::spawn_blocking(move || decode(url.to_string(), &data, page, !html))
        .await
        .map_err(|_| FAILED)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_public_metadata_image_may_be_loaded() {
        let base = link("https://example.org/catalogue/product", None).unwrap();
        for url in [
            "file:///etc/hosts",
            "data:,bad",
            "http://example.org/x",
            "//localhost/x",
            "//127.0.0.1/x",
            "https://user@example.com/x",
            "https://example.org:9000/x",
            "//[::1]/x",
        ] {
            let tag = format!("<meta property='og:image' content='{url}'>");
            assert!(preview(&base, tag.as_bytes()).is_none(), "{url}");
        }
        let html = b"<META content='../media/swatches.jpg?a=1&amp;b=2&amp;utm_test=3' property='og:image'>";
        assert_eq!(
            preview(&base, html).unwrap().as_str(),
            "https://example.org/media/swatches.jpg?a=1&b=2"
        );
        assert!(
            preview(
                &base,
                b"</head><meta property='og:image' content='/other.png'>"
            )
            .is_none()
        );
        assert!(preview(&base, b"<script src='x'></script><img src='/photo.jpg'>").is_none());
    }
    #[test]
    fn web_rasters_use_the_attachment_decoder_and_drop_extra_data() {
        let src = "https://example.org/xyz".to_owned();
        let mut bytes = exchange::png(&image::RgbaImage::new(8, 6)).unwrap();
        bytes.extend_from_slice(b"private-metadata");
        let v = decode(src.clone(), &bytes, 1, true).unwrap();
        assert_eq!(v.image.dimensions(), (8, 6));
        assert!(v.page.is_none());
        assert!(decode(src.clone(), &bytes, 2, true).is_err());
        assert!(decode(src.clone(), b"%PDF-1.6", 1, false).is_err());
        assert!(decode(src, b"<svg></svg>", 1, true).is_err());
    }
}

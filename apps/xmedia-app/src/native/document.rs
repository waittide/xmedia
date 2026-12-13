use super::client::{Chapter, Client, Page, Section};
use anyhow::{Context, Result, ensure};
use bytes::Bytes;
use cpui::Bitmap;
use hayro::{
    PixmapSettings, RenderCache, hayro_syntax::Pdf, vello_cpu::color::palette::css::WHITE,
};
use scraper::{ElementRef, Html, Selector};
use std::sync::Arc;
use uuid::Uuid;

pub enum Block {
    Heading(String),
    Text(String),
    Quote(String),
    Picture(Bitmap),
    Missing(String),
}

pub fn decode(data: Bytes) -> Result<Bitmap> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode()?.into_rgba8();
    Bitmap::from_rgba(image.width(), image.height(), image.into_raw()).context("图片尺寸无效")
}

fn parse_pdf(bytes: Arc<Bytes>) -> Result<Pdf> {
    Pdf::new(bytes).map_err(|e| anyhow::anyhow!("无法解析 PDF · {e:?}"))
}

pub fn pdf_index(bytes: Bytes) -> Result<Vec<Chapter>> {
    let bytes = Arc::new(bytes);
    let pdf = parse_pdf(bytes.clone())?;
    let count = pdf.pages().len();
    ensure!(count > 0, "PDF 没有页面");
    Ok((0..count)
        .map(|i| Chapter {
            title: format!("第 {} 页", i + 1),
            section: Section::Pdf(bytes.clone(), i),
        })
        .collect())
}

pub fn render_pdf(bytes: Arc<Bytes>, index: usize) -> Result<Page> {
    let pdf = parse_pdf(bytes)?;
    let page = pdf.pages().get(index).context("页码超出范围")?;
    let (width, height) = page.render_dimensions();
    ensure!(
        width.is_finite() && height.is_finite() && width > 0. && height > 0.,
        "无效的页面尺寸"
    );
    let scale = 2400. / width.max(height);
    ensure!(
        scale.is_finite() && width.min(height) * scale >= 1.,
        "PDF 页面比例无效"
    );
    let settings = PixmapSettings {
        x_scale: scale,
        y_scale: scale,
        bg_color: WHITE,
    };
    let image = hayro::render(
        page,
        &RenderCache::new(),
        &Default::default(),
        &Default::default(),
        &settings,
    );
    Ok(Page::Image(
        Bitmap::from_rgba(
            image.width().into(),
            image.height().into(),
            image.data_as_u8_slice().to_vec(),
        )
        .context("无法显示 PDF 页面")?,
    ))
}

// Retain document order and inline text runs. Resolve embedded assets within the
// book resource namespace only, including paths relative to the chapter file.
enum Part {
    Content(Block),
    Image(String, String),
}
fn walk(node: ElementRef<'_>, parts: &mut Vec<Part>, buf: &mut String, style: &str) {
    let tag = node.value().name();
    if matches!(tag, "script" | "style" | "noscript" | "head") {
        return;
    }
    let block = matches!(
        tag,
        "body"
            | "p"
            | "div"
            | "blockquote"
            | "li"
            | "section"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "figure"
            | "figcaption"
            | "pre"
            | "tr"
            | "br"
    );
    let flush = |buf: &mut String, parts: &mut Vec<Part>, style: &str| {
        let text = buf.trim().to_owned();
        buf.clear();
        if !text.is_empty() {
            parts.push(Part::Content(match style {
                "heading" => Block::Heading(text),
                "quote" => Block::Quote(text),
                _ => Block::Text(text),
            }));
        }
    };
    if block {
        flush(buf, parts, style);
    }
    let style = match tag {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "heading",
        "blockquote" => "quote",
        _ => style,
    };
    if matches!(tag, "img" | "image") {
        flush(buf, parts, style);
        if let Some(src) = node
            .attr("src")
            .or_else(|| node.attr("href"))
            .or_else(|| node.attr("xlink:href"))
        {
            parts.push(Part::Image(
                src.into(),
                node.attr("alt").unwrap_or("插图").into(),
            ));
        }
    }
    if tag == "li" {
        buf.push_str("• ");
    }
    for child in node.children() {
        if let Some(text) = child.value().as_text() {
            buf.push_str(text);
        } else if let Some(el) = ElementRef::wrap(child) {
            walk(el, parts, buf, style);
        }
    }
    if block {
        flush(buf, parts, style);
    }
}
fn parts(bytes: &[u8]) -> Result<Vec<Part>> {
    let doc = Html::parse_document(std::str::from_utf8(bytes)?);
    let body = doc
        .select(&Selector::parse("body").unwrap())
        .next()
        .context("缺少 EPUB 正文")?;
    let mut out = vec![];
    walk(body, &mut out, &mut String::new(), "text");
    Ok(out)
}
fn resource(base: &url::Url, path: &str) -> Result<url::Url> {
    let url = base.join(path)?;
    ensure!(
        url.scheme() == "https" && url.host_str() == Some("epub.invalid"),
        "无法读取外部资源"
    );
    Ok(url)
}
// Maintain block indices for search results without fetching illustrations.
pub(super) async fn searchable_epub(c: &Client, id: Uuid, href: &str) -> Result<Page> {
    let base = resource(&url::Url::parse("https://epub.invalid/")?, href)?;
    let markup = c
        .get(&format!("/book/books/{id}/resources{}", base.path()))
        .await?;
    let blocks = parts(&markup)?
        .into_iter()
        .map(|part| match part {
            Part::Content(block) => block,
            Part::Image(..) => Block::Missing(String::new()),
        })
        .collect();
    Ok(Page::Document(blocks))
}
pub async fn epub(c: &Client, id: Uuid, href: &str) -> Result<Page> {
    let base = resource(&url::Url::parse("https://epub.invalid/")?, href)?;
    let path = |url: &url::Url| format!("/book/books/{id}/resources{}", url.path());
    let markup = c.get(&path(&base)).await?;
    let mut blocks = Vec::new();
    let mut remaining = 96 * 1024 * 1024;
    for part in parts(&markup)? {
        match part {
            Part::Content(block) => blocks.push(block),
            Part::Image(src, alt) => {
                let bmp = async {
                    ensure!(remaining > 0, "图片过多");
                    let url = resource(&base, &src)?;
                    decode(c.get(&path(&url)).await?)
                }
                .await;
                match bmp {
                    Ok(image) if image.rgba().len() <= remaining => {
                        remaining -= image.rgba().len();
                        blocks.push(Block::Picture(image));
                    }
                    _ => blocks.push(Block::Missing(alt)),
                }
            }
        }
    }
    ensure!(!blocks.is_empty(), "章节内容为空");
    Ok(Page::Document(blocks))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retains_paragraphs_and_embedded_illustrations() {
        let parts=parts(b"<h2>Heading</h2><p>One <em>two</em><img src='../a.jpg'>three</p><script>ignored</script>").unwrap();
        assert!(
            matches!(parts.as_slice(),[Part::Content(Block::Heading(_)),Part::Content(Block::Text(t)),Part::Image(_, _),Part::Content(Block::Text(_))] if t=="One two")
        );
        let base = url::Url::parse("https://epub.invalid/text/part.html").unwrap();
        assert_eq!(resource(&base, "../a.jpg").unwrap().path(), "/a.jpg");
        assert!(resource(&base, "https://example.com/a.jpg").is_err());
    }
    #[test]
    fn renders_pdf_and_checks_bounds() {
        let mut data = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (i, obj) in [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
            "<< /Type /Page /Parent 2 0 R /Resources << >> /MediaBox [0 0 200 300] >>",
        ]
        .iter()
        .enumerate()
        {
            offsets.push(data.len());
            data += &format!("{} 0 obj\n{}\nendobj\n", i + 1, obj);
        }
        let start = data.len();
        data += "xref\n0 4\n0000000000 65535 f \n";
        for pos in offsets {
            data += &format!("{pos:010} 00000 n \n");
        }
        data += &format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n");
        let chapters = pdf_index(data.into()).unwrap();
        let Section::Pdf(bytes, i) = &chapters[0].section else {
            panic!()
        };
        assert!(
            matches!(render_pdf(bytes.clone(),*i).unwrap(),Page::Image(b) if b.size()==(1600,2400))
        );
        assert!(render_pdf(bytes.clone(), 1).is_err());
    }
}

#[cfg(test)]
mod integration {
    use super::*;
    use crate::native::client::Kind;
    use std::io::Write;
    #[tokio::test]
    async fn open_epub_with_relative_image() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reader.epub");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        for (name, text) in [
            ("mimetype", "application/epub+zip"),
            (
                "META-INF/container.xml",
                r#"<container><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
            ),
            (
                "OEBPS/content.opf",
                r#"<package version="3.0" xmlns="http://www.idpf.org/2007/opf"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Coast</dc:title></metadata><manifest><item id="nav" href="nav.xhtml" properties="nav" media-type="application/xhtml+xml"/><item id="chapter" href="text/ch.xhtml" media-type="application/xhtml+xml"/><item id="img" href="img/photo.png" media-type="image/png"/></manifest><spine><itemref idref="chapter"/></spine></package>"#,
            ),
            (
                "OEBPS/nav.xhtml",
                r#"<html xmlns:epub="http://www.idpf.org/2007/ops"><body><nav epub:type="toc"><ol><li><a href="text/ch.xhtml">第一章</a></li></ol></nav></body></html>"#,
            ),
            (
                "OEBPS/text/ch.xhtml",
                r#"<html><body><h1>海风</h1><img src="../img/photo.png"/><p>夜晚。</p></body></html>"#,
            ),
        ] {
            zip.start_file(name, opts).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.start_file("OEBPS/img/photo.png", opts).unwrap();
        zip.write_all(include_bytes!("../../icons/128x128.png"))
            .unwrap();
        zip.finish().unwrap();
        let c = Client::open(dir.path().join("db")).await.unwrap();
        c.import(&path).await.unwrap();
        let items = c.list(Kind::Book).await.unwrap();
        let item = &items[0];
        assert_eq!(item.kind, Kind::Book);
        let chapters = c.chapters(item).await.unwrap();
        let page = c.page(item.id, &chapters[0].section, 1).await.unwrap();
        let Page::Document(blocks) = page else {
            panic!()
        };
        assert!(
            matches!(&blocks[..],[Block::Heading(_),Block::Picture(image),Block::Text(_)] if image.size()==(128,128))
        );
    }
}

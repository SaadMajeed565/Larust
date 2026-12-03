use laravel::Application;
use rupirate_dompdf::{Dompdf, DompdfConfig, DompdfServiceProvider, Orientation, PaperSize};
use serde::Serialize;

/// Minimal test application: testing env + the dompdf provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(DompdfServiceProvider);
        })
        .create()
}

fn document(body: &str) -> String {
    format!("<!DOCTYPE html><html><head><title>t</title></head><body>{body}</body></html>")
}

/// The first `/MediaBox[0 0 W H]` in the PDF, in points. printpdf writes
/// compact dictionaries (`/MediaBox[0 0 595 842]`) and rounds to points.
fn media_box(pdf: &[u8]) -> (f32, f32) {
    let text = String::from_utf8_lossy(pdf);
    let at = text.find("/MediaBox[").expect("the PDF has a MediaBox");
    let rest = &text[at + "/MediaBox[".len()..];
    let end = rest.find(']').expect("the MediaBox closes");
    let numbers: Vec<f32> = rest[..end]
        .split_whitespace()
        .map(|part| part.parse().expect("MediaBox numbers parse"))
        .collect();
    assert_eq!(numbers.len(), 4);
    (numbers[2], numbers[3])
}

/// The page count from the `/Type/Pages/Count N` node.
fn page_count(pdf: &[u8]) -> usize {
    let text = String::from_utf8_lossy(pdf);
    let at = text
        .find("/Type/Pages/Count ")
        .expect("the PDF has a page count");
    let rest = &text[at + "/Type/Pages/Count ".len()..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse().expect("the page count parses")
}

#[laravel::test(app = create)]
async fn renders_html_to_pdf(app: Application) {
    let pdf = app.resolve::<Dompdf>().await;
    let mut pdf = pdf.load_html(document("<h1>Hello</h1><p>This is a PDF.</p>"));
    let bytes = pdf.render().unwrap();
    assert!(bytes.starts_with(b"%PDF-"), "PDF magic bytes");
    assert!(bytes.len() > 1_000);
    assert_eq!(page_count(&bytes), 1);
}

#[laravel::test(app = create)]
async fn long_document_renders_multiple_pages(app: Application) {
    let pdf = app.resolve::<Dompdf>().await;
    let body =
        "<p>One more line of the long report, with enough words to fill the page.</p>".repeat(200);
    let mut pdf = pdf.load_html(document(&body));
    let bytes = pdf.render().unwrap();
    assert!(
        page_count(&bytes) >= 2,
        "a 200-paragraph document spans pages, got {}",
        page_count(&bytes)
    );
}

#[laravel::test(app = create)]
async fn paper_sizes_change_page_dimensions(app: Application) {
    let pdf = app.resolve::<Dompdf>().await;
    let mut pdf = pdf.load_html(document("<p>Hi</p>"));

    pdf.set_paper(PaperSize::A4, Orientation::Portrait);
    let (w, h) = media_box(&pdf.render().unwrap());
    assert!((w - 595.28).abs() < 1.0, "A4 width in points, got {w}");
    assert!((h - 841.89).abs() < 1.0, "A4 height in points, got {h}");

    pdf.set_paper(PaperSize::Letter, Orientation::Portrait);
    let (w, h) = media_box(&pdf.render().unwrap());
    assert!((w - 612.0).abs() < 1.0, "Letter width in points, got {w}");
    assert!((h - 792.0).abs() < 1.0, "Letter height in points, got {h}");
}

#[laravel::test(app = create)]
async fn landscape_swaps_dimensions(app: Application) {
    let pdf = app.resolve::<Dompdf>().await;
    let mut pdf = pdf.load_html(document("<p>Hi</p>"));
    pdf.set_paper(PaperSize::A4, Orientation::Landscape);
    let (w, h) = media_box(&pdf.render().unwrap());
    assert!((w - 841.89).abs() < 1.0, "landscape width, got {w}");
    assert!((h - 595.28).abs() < 1.0, "landscape height, got {h}");
}

#[derive(Serialize)]
struct InvoiceData {
    name: String,
    total: String,
}

#[laravel::test(app = create)]
async fn renders_view_to_pdf(app: Application) {
    let data = InvoiceData {
        name: "Acme Corp".to_owned(),
        total: "$42.00".to_owned(),
    };
    let html = laravel::view("invoice", &data)
        .render()
        .unwrap()
        .into_string();
    assert!(html.contains("Acme Corp"), "the view renders its data");
    assert!(html.contains("$42.00"));

    let pdf = app.resolve::<Dompdf>().await;
    let mut pdf = pdf.load_view("invoice", &data).unwrap();
    let bytes = pdf.render().unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
}

#[laravel::test(app = create)]
async fn download_and_stream_set_headers(app: Application) {
    let pdf = app.resolve::<Dompdf>().await;
    let mut pdf = pdf.load_html(document("<p>Hi</p>"));

    let download = pdf.download("invoice.pdf").unwrap();
    assert_eq!(
        download
            .headers()
            .get("content-type")
            .unwrap()
            .to_str()
            .unwrap(),
        "application/pdf"
    );
    assert_eq!(
        download
            .headers()
            .get("content-disposition")
            .unwrap()
            .to_str()
            .unwrap(),
        "attachment; filename=\"invoice.pdf\""
    );

    let stream = pdf.stream("invoice.pdf").unwrap();
    assert_eq!(
        stream
            .headers()
            .get("content-disposition")
            .unwrap()
            .to_str()
            .unwrap(),
        "inline; filename=\"invoice.pdf\""
    );
}

#[laravel::test(app = create)]
async fn save_writes_pdf_file(app: Application) {
    let pdf = app.resolve::<Dompdf>().await;
    let mut pdf = pdf.load_html(document("<p>Hi</p>"));
    let path = std::env::temp_dir().join(format!(
        "rupirate-dompdf-{}.pdf",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    pdf.save(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    let _ = std::fs::remove_file(&path);
}

#[laravel::test(app = create)]
async fn config_defaults(app: Application) {
    let config = app.config().section::<DompdfConfig>();
    assert_eq!(config.paper, "a4");
    assert_eq!(config.orientation, "portrait");
    assert!(config.font_embedding);
}

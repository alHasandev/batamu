use laravel::http::header;
use laravel::prelude::*;
use laravel::time::Dates;
use laravel::validation::InvalidInput;
use laravel::view::Html;

use crate::domain::schedule::resolve_timezone;
use crate::domain::visit_state;
use crate::http::handlers::public::{build_public_visit_detail, load_public_visit_by_token};
use crate::models::PartyType;
use crate::services::qr;

#[laravel::query]
pub struct QrPassQuery {
    pub token: String,
    pub format: Option<String>,
}

pub async fn show(Params(code): Params<String>, Query(query): Query<QrPassQuery>) -> laravel::Result<Response> {
    let visit = load_public_visit_by_token(&code, &query.token).await?;

    if !visit_state::can_issue_qr_pass(visit.status) {
        laravel::abort!(409, "Tiket QR Kunjungan hanya tersedia setelah permohonan disetujui.");
    }

    let payload = qr::build_visit_qr_payload(&visit.visit_code);
    let format = query
        .format
        .as_deref()
        .map(str::trim)
        .filter(|val| !val.is_empty())
        .unwrap_or("svg")
        .to_lowercase();

    match format.as_str() {
        "svg" => {
            let svg_doc = qr::render_svg(&payload)?;
            Ok((
                [
                    (header::CONTENT_TYPE, "image/svg+xml; charset=utf-8"),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                svg_doc,
            )
                .into_response())
        }
        "png" => {
            let png_bytes = qr::render_png(&payload)?;
            Ok((
                [(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "no-store")],
                png_bytes,
            )
                .into_response())
        }
        _ => Err(InvalidInput::new()
            .with("format", "Format QR harus 'svg' atau 'png'.")
            .into()),
    }
}

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

pub async fn pass_html(Params(code): Params<String>, Query(query): Query<QrPassQuery>) -> laravel::Result<Response> {
    let visit = load_public_visit_by_token(&code, &query.token).await?;
    if !visit_state::can_issue_qr_pass(visit.status) {
        laravel::abort!(409, "Tiket Kunjungan hanya tersedia setelah permohonan disetujui.");
    }

    let detail = build_public_visit_detail(visit).await?;
    let payload = qr::build_visit_qr_payload(&detail.data.visit_code);
    let qr_svg = qr::render_svg(&payload)?;

    let tz = resolve_timezone(&detail.agency.operating_hours_json);
    let schedule_text = match (detail.data.scheduled_start_at, detail.data.scheduled_end_at) {
        (Some(s), Some(e)) => {
            let sl = s.in_tz(&tz).unwrap_or_else(|_| s.in_tz("UTC").expect("UTC valid"));
            let el = e.in_tz(&tz).unwrap_or_else(|_| e.in_tz("UTC").expect("UTC valid"));
            format!(
                "{} pukul {} – {} ({tz})",
                sl.format("%d-%m-%Y"),
                sl.format("%H:%M"),
                el.format("%H:%M")
            )
        }
        (Some(s), None) => {
            let sl = s.in_tz(&tz).unwrap_or_else(|_| s.in_tz("UTC").expect("UTC valid"));
            format!("{} ({tz})", sl.format("%d-%m-%Y %H:%M"))
        }
        _ => "Sesuai jadwal lobi".to_owned(),
    };

    let dept_name = detail.department.as_ref().map_or("-", |d| d.name.as_str());
    let loc_name = detail.location.as_ref().map_or("Lobi Utama", |l| l.name.as_str());
    let host_name = detail
        .host
        .as_ref()
        .map_or("Unit Kerja Tujuan", |h| h.full_name.as_str());
    let party_label = match detail.data.party_type {
        PartyType::Individual => "Individu (1 Tamu)".to_owned(),
        PartyType::Group => format!("Rombongan ({} Tamu)", detail.data.planned_guest_count),
    };

    let html = format!(
        r#"<!doctype html>
<html lang="id">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Tiket Kunjungan {code}</title>
<style>
  body {{ font-family: system-ui, -apple-system, sans-serif; background: #f1f5f9; color: #0f172a; margin: 0; padding: 24px; }}
  .card {{ max-width: 560px; margin: 0 auto; background: #fff; border: 1px solid #cbd5e1; border-radius: 12px; overflow: hidden; box-shadow: 0 4px 16px rgba(15, 23, 42, 0.08); }}
  .head {{ background: #0f294a; color: #fff; padding: 20px 24px; }}
  .head small {{ text-transform: uppercase; letter-spacing: 0.08em; color: #93c5fd; font-size: 11px; font-weight: 600; display: block; }}
  .head h1 {{ margin: 6px 0 2px; font-size: 20px; }}
  .head p {{ margin: 0; font-size: 13px; color: #cbd5e1; }}
  .body {{ padding: 24px; }}
  .qr-wrap {{ text-align: center; background: #f8fafc; border: 1px dashed #94a3b8; border-radius: 10px; padding: 16px; margin-bottom: 20px; }}
  .code {{ font-family: ui-monospace, monospace; font-size: 20px; font-weight: 700; letter-spacing: 0.06em; margin-top: 8px; color: #0f294a; }}
  table {{ width: 100%; border-collapse: collapse; font-size: 14px; }}
  td {{ padding: 8px 0; border-bottom: 1px solid #e2e8f0; vertical-align: top; }}
  td.lbl {{ width: 38%; color: #475569; font-weight: 600; }}
  .actions {{ display: flex; gap: 10px; justify-content: center; margin-top: 20px; }}
  .btn {{ background: #0f294a; color: #fff; border: 0; padding: 10px 18px; border-radius: 8px; font-weight: 600; cursor: pointer; font-size: 14px; }}
  .note {{ margin-top: 16px; font-size: 12px; color: #475569; text-align: center; }}
  @media print {{ body {{ background: #fff; padding: 0; }} .card {{ box-shadow: none; border: 1px solid #94a3b8; }} .actions {{ display: none; }} }}
</style>
</head>
<body>
  <div class="card">
    <div class="head">
      <small>Tiket Kunjungan Resmi • Portal Tamu Digital</small>
      <h1>{agency_name}</h1>
      <p>Tunjukkan QR Code atau Kode Kunjungan ini di Meja Resepsionis / Kiosk Lobi</p>
    </div>
    <div class="body">
      <div class="qr-wrap">
        {qr_svg}
        <div class="code">{code}</div>
      </div>
      <table>
        <tr><td class="lbl">Nama Tamu</td><td>{visitor_name}</td></tr>
        <tr><td class="lbl">Asal Instansi</td><td>{visitor_origin}</td></tr>
        <tr><td class="lbl">Tipe &amp; Jumlah</td><td>{party_label}</td></tr>
        <tr><td class="lbl">Unit Kerja Tujuan</td><td>{dept_name}</td></tr>
        <tr><td class="lbl">Tuan Rumah</td><td>{host_name}</td></tr>
        <tr><td class="lbl">Lokasi Lobi</td><td>{loc_name}</td></tr>
        <tr><td class="lbl">Jadwal Kunjungan</td><td>{schedule_text}</td></tr>
        <tr><td class="lbl">Keperluan</td><td>{purpose}</td></tr>
      </table>
      <div class="actions">
        <button class="btn" onclick="window.print()">Cetak / Simpan PDF</button>
      </div>
      <p class="note">Data pribadi dilindungi sesuai UU No. 27 Tahun 2022 (UU PDP).</p>
    </div>
  </div>
</body>
</html>"#,
        code = escape_html(&detail.data.visit_code),
        agency_name = escape_html(&detail.agency.name),
        qr_svg = qr_svg,
        visitor_name = escape_html(&detail.data.visitor_name),
        visitor_origin = escape_html(detail.data.visitor_origin.as_deref().unwrap_or("-")),
        party_label = escape_html(&party_label),
        dept_name = escape_html(dept_name),
        host_name = escape_html(host_name),
        loc_name = escape_html(loc_name),
        schedule_text = escape_html(&schedule_text),
        purpose = escape_html(&detail.data.purpose_category),
    );

    Ok(([(header::CACHE_CONTROL, "no-store")], Html::raw(html)).into_response())
}

use laravel::mail::{Mailable, Message};

#[derive(Clone, Debug)]
pub struct VisitNotificationMail {
    pub subject: String,
    pub html_body: String,
    pub text_body: String,
}

impl Mailable for VisitNotificationMail {
    fn build(&self) -> laravel::Result<Message> {
        Ok(Message::new()
            .subject(&self.subject)
            .html(&self.html_body)
            .text(&self.text_body))
    }
}

pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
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

pub fn render_visit_email_bodies(
    agency_name: &str,
    heading: &str,
    intro: &str,
    details: &[(&str, &str)],
    cta: Option<(&str, &str)>,
    footer_note: &str,
) -> (String, String) {
    let mut html_rows = String::new();
    let mut text_rows = String::new();

    for (label, value) in details {
        let escaped_label = escape_html(label);
        let escaped_value = escape_html(value);
        html_rows.push_str(&format!(
            "<tr><td style=\"padding:6px 12px;border-bottom:1px solid #e2e8f0;color:#475569;font-size:13px;width:180px;\"><strong>{escaped_label}</strong></td><td style=\"padding:6px 12px;border-bottom:1px solid #e2e8f0;color:#0f172a;font-size:13px;\">{escaped_value}</td></tr>"
        ));
        text_rows.push_str(&format!("- {label}: {value}\n"));
    }

    let cta_html = match cta {
        Some((label, url)) => format!(
            "<p style=\"margin:20px 0;\"><a href=\"{}\" style=\"display:inline-block;padding:10px 18px;background-color:#1e3a8a;color:#ffffff;text-decoration:none;border-radius:6px;font-weight:600;font-size:14px;\">{}</a></p>",
            escape_html(url),
            escape_html(label),
        ),
        None => String::new(),
    };
    let cta_text = match cta {
        Some((label, url)) => format!("\n{label}: {url}\n"),
        None => String::new(),
    };

    let html = format!(
        "<!doctype html><html lang=\"id\"><body style=\"font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif;background:#f8fafc;margin:0;padding:24px;\"><div style=\"max-width:600px;margin:0 auto;background:#ffffff;border:1px solid #cbd5e1;border-radius:8px;overflow:hidden;\"><div style=\"background:#0f172a;color:#ffffff;padding:16px 24px;\"><div style=\"font-size:12px;letter-spacing:0.06em;text-transform:uppercase;color:#94a3b8;\">Portal Tamu Digital</div><div style=\"font-size:16px;font-weight:700;margin-top:4px;\">{}</div></div><div style=\"padding:24px;\"><h2 style=\"margin:0 0 12px 0;color:#0f172a;font-size:18px;\">{}</h2><p style=\"margin:0 0 16px 0;color:#334155;font-size:14px;line-height:1.5;\">{}</p><table style=\"width:100%;border-collapse:collapse;background:#f8fafc;border:1px solid #e2e8f0;border-radius:6px;\">{}</table>{cta_html}<p style=\"margin:20px 0 0 0;color:#64748b;font-size:12px;line-height:1.5;\">{}</p></div></div></body></html>",
        escape_html(agency_name),
        escape_html(heading),
        escape_html(intro),
        html_rows,
        escape_html(footer_note),
    );

    let text =
        format!("{agency_name} — Portal Tamu Digital\n{heading}\n\n{intro}\n\n{text_rows}{cta_text}\n{footer_note}\n");

    (html, text)
}

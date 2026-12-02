//! Conexiones con Gemini (imágenes) y LinkedIn (publicar).

use crate::i18n::t;
use crate::tf;
use base64::Engine;
use serde_json::{json, Value};
use std::time::Duration;

fn http_error(service: &str, e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, r) => {
            let body = r.into_string().unwrap_or_default();
            let detail = serde_json::from_str::<Value>(&body)
                .ok()
                .and_then(|v| {
                    v["error"]["message"]
                        .as_str()
                        .or(v["message"].as_str())
                        .map(String::from)
                })
                .unwrap_or_else(|| body.chars().take(300).collect());
            if code == 429 && is_free_tier_without_quota(&detail) {
                return tf!(
                    "{} answered 429: your API key is on Google's free tier, which does not include image \
                     generation with this model (quota 0), so waiting will not help. Turn on billing for the \
                     key's project in Google AI Studio (https://aistudio.google.com/apikey → Set up billing), \
                     or drag your own image onto the window.",
                    "{} respondió 429: tu clave de API está en el nivel gratuito de Google, que no incluye \
                     generar imágenes con este modelo (cuota 0), así que esperar no lo resuelve. Activa la \
                     facturación del proyecto de la clave en Google AI Studio (https://aistudio.google.com/apikey \
                     → Set up billing), o arrastra una imagen propia a la ventana.",
                    service
                );
            }
            let hint = match code {
                401 => t(" (the key or token is not valid or has expired)", " (la clave o el token no es válido o ya venció)"),
                403 => t(" (your access is not allowed to do this)", " (tu acceso no tiene permiso para esto)"),
                429 if detail.contains("PerDay") || detail.contains("per day") => {
                    t(" (daily quota used up; try again tomorrow)", " (se agotó la cuota del día; vuelve a intentar mañana)")
                }
                429 => t(" (too many requests; wait a moment and try again)", " (demasiadas solicitudes; espera un momento y vuelve a intentar)"),
                _ => "",
            };
            tf!("{} answered {}{}: {}", "{} respondió {}{}: {}", service, code, hint, detail)
        }
        ureq::Error::Transport(e) => tf!("Could not connect to {}: {}", "No se pudo conectar con {}: {}", service, e),
    }
}

/// Google answers 429 with "limit: 0" on free_tier metrics when the free tier simply does
/// not include the model (e.g. image generation): no amount of waiting fixes it.
fn is_free_tier_without_quota(detail: &str) -> bool {
    detail.contains("free_tier") && detail.contains("limit: 0")
}

pub fn image_prompt(style: &str, hint: &str, title: &str, text: &str) -> String {
    let mut p = String::new();
    p.push_str("Create an image to go with a LinkedIn post.\n");
    p.push_str("Style: ");
    p.push_str(style.trim());
    p.push('\n');
    if !hint.trim().is_empty() {
        p.push_str("Extra directions: ");
        p.push_str(hint.trim());
        p.push('\n');
    }
    p.push_str(
        "Avoid blocks of text inside the image; if you include any text, use at most 5 words, \
         in the same language as the post and correctly spelled. Do not use real brand logos.\n\n",
    );
    p.push_str("Post title: ");
    p.push_str(title.trim());
    p.push_str("\nPost:\n\"\"\"\n");
    p.push_str(text.trim());
    p.push_str("\n\"\"\"");
    p
}

/// Pide una imagen a Gemini. Devuelve (bytes, extensión).
pub fn gemini_image(key: &str, model: &str, aspect: &str, prompt: &str) -> Result<(Vec<u8>, String), String> {
    if key.trim().is_empty() {
        return Err(t("The Gemini key is missing (go to Settings).", "Falta la clave de Gemini (ve a Ajustes).").into());
    }
    let model = if model.trim().is_empty() { "gemini-2.5-flash-image" } else { model.trim() };
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent");
    let mut gen = json!({ "responseModalities": ["TEXT", "IMAGE"] });
    if !aspect.trim().is_empty() {
        gen["imageConfig"] = json!({ "aspectRatio": aspect.trim() });
    }
    let body = json!({
        "contents": [{ "role": "user", "parts": [{ "text": prompt }] }],
        "generationConfig": gen
    });
    let v: Value = ureq::post(&url)
        .set("x-goog-api-key", key.trim())
        .timeout(Duration::from_secs(180))
        .send_json(body)
        .map_err(|e| http_error("Gemini", e))?
        .into_json()
        .map_err(|e| tf!("Unreadable answer from Gemini: {}", "Respuesta de Gemini ilegible: {}", e))?;

    let mut texts = vec![];
    if let Some(cands) = v["candidates"].as_array() {
        for c in cands {
            if let Some(parts) = c["content"]["parts"].as_array() {
                for p in parts {
                    let inline = if p.get("inlineData").is_some() { &p["inlineData"] } else { &p["inline_data"] };
                    if let Some(data) = inline["data"].as_str() {
                        let bytes = base64::engine::general_purpose::STANDARD
                            .decode(data)
                            .map_err(|e| tf!("Damaged image from Gemini: {}", "Imagen de Gemini dañada: {}", e))?;
                        let mime = inline["mimeType"].as_str().or(inline["mime_type"].as_str()).unwrap_or("image/png");
                        let ext = match mime {
                            "image/jpeg" | "image/jpg" => "jpg",
                            "image/webp" => "webp",
                            _ => "png",
                        };
                        return Ok((bytes, ext.into()));
                    }
                    if let Some(t) = p["text"].as_str() {
                        texts.push(t.to_string());
                    }
                }
            }
            if let Some(r) = c["finishReason"].as_str() {
                if r != "STOP" {
                    texts.push(tf!("reason: {}", "motivo: {}", r));
                }
            }
        }
    }
    if let Some(b) = v["promptFeedback"]["blockReason"].as_str() {
        texts.push(tf!("blocked: {}", "bloqueado: {}", b));
    }
    Err(tf!(
        "Gemini did not return an image. {}",
        "Gemini no devolvió una imagen. {}",
        texts.join(" ").chars().take(300).collect::<String>()
    ))
}

/// Verifica el token y devuelve (urn de la persona, nombre).
pub fn linkedin_whoami(token: &str) -> Result<(String, String), String> {
    if token.trim().is_empty() {
        return Err(t("Paste your LinkedIn access token first.", "Pega primero tu token de acceso de LinkedIn.").into());
    }
    let v: Value = ureq::get("https://api.linkedin.com/v2/userinfo")
        .set("Authorization", &format!("Bearer {}", token.trim()))
        .timeout(Duration::from_secs(30))
        .call()
        .map_err(|e| http_error("LinkedIn", e))?
        .into_json()
        .map_err(|e| e.to_string())?;
    let sub = v["sub"].as_str().ok_or(t("LinkedIn did not return your id (enable the openid and profile permissions).", "LinkedIn no devolvió tu identificador (activa los permisos openid y profile)."))?;
    let name = v["name"].as_str().unwrap_or("").to_string();
    Ok((format!("urn:li:person:{sub}"), name))
}

/// Convierte el texto al formato que pide la API de publicaciones de LinkedIn
/// (escapa caracteres reservados y conserva los #hashtags).
pub fn little_text(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '#' {
            let mut j = i + 1;
            while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            if j > i + 1 {
                let tag: String = chars[i + 1..j].iter().collect();
                out.push_str("{hashtag|\\#|");
                out.push_str(&tag.replace('_', "\\_"));
                out.push('}');
                i = j;
                continue;
            }
        }
        if "\\|{}@[]()<>#*_~".contains(c) {
            out.push('\\');
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Publica un mensaje (con imagen opcional). Devuelve el enlace a la publicación.
pub fn linkedin_publish(
    token: &str,
    version: &str,
    author: &str,
    title: &str,
    text: &str,
    image: Option<Vec<u8>>,
) -> Result<String, String> {
    if token.trim().is_empty() || author.trim().is_empty() {
        return Err(t("Connect your LinkedIn account in Settings first.", "Conecta tu cuenta de LinkedIn en Ajustes primero.").into());
    }
    let bearer = format!("Bearer {}", token.trim());
    let version = if version.trim().is_empty() { "202606" } else { version.trim() };
    let req = |url: &str| {
        ureq::post(url)
            .set("Authorization", &bearer)
            .set("LinkedIn-Version", version)
            .set("X-Restli-Protocol-Version", "2.0.0")
            .timeout(Duration::from_secs(90))
    };

    let mut body = json!({
        "author": author,
        "commentary": little_text(text),
        "visibility": "PUBLIC",
        "distribution": {
            "feedDistribution": "MAIN_FEED",
            "targetEntities": [],
            "thirdPartyDistributionChannels": []
        },
        "lifecycleState": "PUBLISHED",
        "isReshareDisabledByAuthor": false
    });

    if let Some(bytes) = image {
        let v: Value = req("https://api.linkedin.com/rest/images?action=initializeUpload")
            .send_json(json!({ "initializeUploadRequest": { "owner": author } }))
            .map_err(|e| http_error(t("LinkedIn (preparing image)", "LinkedIn (preparar imagen)"), e))?
            .into_json()
            .map_err(|e| e.to_string())?;
        let upload = v["value"]["uploadUrl"].as_str().ok_or(t("LinkedIn did not say where to upload the image.", "LinkedIn no dio dónde subir la imagen."))?;
        let urn = v["value"]["image"].as_str().ok_or(t("LinkedIn did not give the image id.", "LinkedIn no dio el identificador de la imagen."))?.to_string();
        ureq::put(upload)
            .set("Authorization", &bearer)
            .timeout(Duration::from_secs(120))
            .send_bytes(&bytes)
            .map_err(|e| http_error(t("LinkedIn (uploading image)", "LinkedIn (subir imagen)"), e))?;
        let alt: String = title.chars().take(200).collect();
        body["content"] = json!({ "media": { "title": alt, "id": urn } });
    }

    let resp = req("https://api.linkedin.com/rest/posts")
        .send_json(body)
        .map_err(|e| http_error("LinkedIn", e))?;
    let id = resp.header("x-restli-id").unwrap_or("").to_string();
    Ok(if id.is_empty() {
        "https://www.linkedin.com/in/me/recent-activity/all/".into()
    } else {
        format!("https://www.linkedin.com/feed/update/{id}/")
    })
}

#[cfg(test)]
mod tests {
    use super::is_free_tier_without_quota;

    #[test]
    fn detects_free_tier_with_zero_quota() {
        let msg = "You exceeded your current quota.\n* Quota exceeded for metric: \
                   generativelanguage.googleapis.com/generate_content_free_tier_requests, limit: 0, \
                   model: gemini-2.5-flash-preview-image";
        assert!(is_free_tier_without_quota(msg));
    }

    #[test]
    fn ordinary_rate_limit_is_not_free_tier_zero() {
        let msg = "Quota exceeded for metric: generate_content_free_tier_requests, limit: 10";
        assert!(!is_free_tier_without_quota(msg));
        assert!(!is_free_tier_without_quota("Resource has been exhausted"));
    }
}

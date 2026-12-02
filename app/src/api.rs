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
                        .or(v["errors"][0]["message"].as_str())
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
            if is_cloudflare_daily_limit(&detail) {
                return tf!(
                    "{} answered {}: today's free allowance (10,000 neurons) is used up. It renews at 00:00 UTC; \
                     meanwhile you can drag your own image onto the window.",
                    "{} respondió {}: se agotó la cuota gratuita de hoy (10,000 neuronas). Se renueva a las 00:00 UTC; \
                     mientras tanto puedes arrastrar una imagen propia a la ventana.",
                    service, code
                );
            }
            if code == 402 {
                return tf!(
                    "{} answered 402: your account has no credit left. Add credit and try again: {}",
                    "{} respondió 402: tu cuenta no tiene saldo. Agrega crédito y vuelve a intentar: {}",
                    service, detail
                );
            }
            let hint = match code {
                401 => t(" (the key or token is not valid or has expired)", " (la clave o el token no es válido o ya venció)"),
                403 => t(" (your access is not allowed to do this)", " (tu acceso no tiene permiso para esto)"),
                404 => t(" (not found: check the account ID or the model name)", " (no se encontró: revisa el ID de cuenta o el nombre del modelo)"),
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

/// Cloudflare Workers AI refuses with a message about the daily free neurons.
fn is_cloudflare_daily_limit(detail: &str) -> bool {
    let d = detail.to_lowercase();
    d.contains("neurons") && (d.contains("daily") || d.contains("free allocation") || d.contains("used up"))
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

/// What is needed to ask any of the image services for a picture.
pub struct ImageRequest {
    pub provider: String,
    pub prompt: String,
    pub aspect: String,
    pub gemini_key: String,
    pub gemini_model: String,
    pub cloudflare_account: String,
    pub cloudflare_token: String,
    pub openrouter_key: String,
    pub openrouter_model: String,
}

/// Asks the chosen service for an image. Returns (bytes, extension).
pub fn create_image(r: &ImageRequest) -> Result<(Vec<u8>, String), String> {
    match r.provider.as_str() {
        "gemini" => gemini_image(&r.gemini_key, &r.gemini_model, &r.aspect, &r.prompt),
        "openrouter" => openrouter_image(&r.openrouter_key, &r.openrouter_model, &r.aspect, &r.prompt),
        _ => cloudflare_image(&r.cloudflare_account, &r.cloudflare_token, &r.aspect, &r.prompt),
    }
}

fn ext_for(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        _ => "png",
    }
}

fn decode_b64(data: &str, service: &str) -> Result<Vec<u8>, String> {
    // Some services send a data: URL instead of bare base64.
    let data = data.split_once("base64,").map(|(_, d)| d).unwrap_or(data);
    base64::engine::general_purpose::STANDARD
        .decode(data.trim())
        .map_err(|e| tf!("Damaged image from {}: {}", "Imagen de {} dañada: {}", service, e))
}

pub const CLOUDFLARE_MODEL: &str = "@cf/black-forest-labs/flux-1-schnell";
/// FLUX.1 [schnell] on Cloudflare accepts at most 2048 characters of prompt.
const CLOUDFLARE_PROMPT_MAX: usize = 2048;

/// Free image from Cloudflare Workers AI (FLUX.1 schnell). It always draws a square, so the
/// picture is then cut to the chosen shape.
pub fn cloudflare_image(account: &str, token: &str, aspect: &str, prompt: &str) -> Result<(Vec<u8>, String), String> {
    if account.trim().is_empty() || token.trim().is_empty() {
        return Err(t(
            "The Cloudflare account ID or token is missing (go to Settings).",
            "Falta el ID de cuenta o el token de Cloudflare (ve a Ajustes).",
        )
        .into());
    }
    let url = format!("https://api.cloudflare.com/client/v4/accounts/{}/ai/run/{CLOUDFLARE_MODEL}", account.trim());
    let prompt: String = prompt.chars().take(CLOUDFLARE_PROMPT_MAX).collect();
    let v: Value = ureq::post(&url)
        .set("Authorization", &format!("Bearer {}", token.trim()))
        .timeout(Duration::from_secs(180))
        .send_json(json!({ "prompt": prompt, "steps": 8 }))
        .map_err(|e| http_error("Cloudflare", e))?
        .into_json()
        .map_err(|e| tf!("Unreadable answer from {}: {}", "Respuesta de {} ilegible: {}", "Cloudflare", e))?;
    let data = v["result"]["image"].as_str().or(v["image"].as_str()).ok_or_else(|| {
        tf!(
            "Cloudflare did not return an image. {}",
            "Cloudflare no devolvió una imagen. {}",
            v.to_string().chars().take(300).collect::<String>()
        )
    })?;
    let bytes = decode_b64(data, "Cloudflare")?;
    crop_to_aspect(&bytes, aspect)
}

/// Cuts the centre of a picture to a shape such as "4:5" or "16:9" and returns it as JPEG.
/// A square ("1:1"), an unknown shape or a picture that cannot be read is returned unchanged.
pub fn crop_to_aspect(bytes: &[u8], aspect: &str) -> Result<(Vec<u8>, String), String> {
    let unchanged = || {
        let ext = match image::guess_format(bytes) {
            Ok(image::ImageFormat::Png) => "png",
            Ok(image::ImageFormat::WebP) => "webp",
            _ => "jpg",
        };
        Ok((bytes.to_vec(), ext.to_string()))
    };
    let Some((w, h)) = aspect.split_once(':').and_then(|(a, b)| Some((a.trim().parse::<u32>().ok()?, b.trim().parse::<u32>().ok()?))) else {
        return unchanged();
    };
    if w == 0 || h == 0 || w == h {
        return unchanged();
    }
    let Ok(img) = image::load_from_memory(bytes) else { return unchanged() };
    let (iw, ih) = (img.width(), img.height());
    // Largest centred box with the requested shape.
    let (cw, ch) = if iw as u64 * h as u64 > ih as u64 * w as u64 {
        ((ih as u64 * w as u64 / h as u64) as u32, ih)
    } else {
        (iw, (iw as u64 * h as u64 / w as u64) as u32)
    };
    let cropped = img.crop_imm((iw - cw) / 2, (ih - ch) / 2, cw, ch).to_rgb8();
    let mut out = std::io::Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92)
        .encode_image(&cropped)
        .map_err(|e| tf!("Could not cut the image: {}", "No se pudo recortar la imagen: {}", e))?;
    Ok((out.into_inner(), "jpg".into()))
}

/// Paid image through OpenRouter's Images API (one key for Nano Banana, GPT Image, Seedream, FLUX…).
pub fn openrouter_image(key: &str, model: &str, aspect: &str, prompt: &str) -> Result<(Vec<u8>, String), String> {
    if key.trim().is_empty() {
        return Err(t("The OpenRouter key is missing (go to Settings).", "Falta la clave de OpenRouter (ve a Ajustes).").into());
    }
    let model = if model.trim().is_empty() { "google/gemini-3.1-flash-image" } else { model.trim() };
    let mut body = json!({ "model": model, "prompt": prompt, "response_format": "b64_json" });
    if !aspect.trim().is_empty() {
        body["aspect_ratio"] = json!(aspect.trim());
    }
    let v: Value = ureq::post("https://openrouter.ai/api/v1/images")
        .set("Authorization", &format!("Bearer {}", key.trim()))
        .set("X-Title", "Amatla")
        .timeout(Duration::from_secs(240))
        .send_json(body)
        .map_err(|e| http_error("OpenRouter", e))?
        .into_json()
        .map_err(|e| tf!("Unreadable answer from {}: {}", "Respuesta de {} ilegible: {}", "OpenRouter", e))?;
    let first = &v["data"][0];
    if let Some(data) = first["b64_json"].as_str() {
        let bytes = decode_b64(data, "OpenRouter")?;
        let ext = first["media_type"].as_str().map(ext_for).unwrap_or_else(|| ext_for(""));
        return Ok((bytes, ext.into()));
    }
    // If only a temporary link comes back, download it.
    if let Some(link) = first["url"].as_str() {
        let resp = ureq::get(link)
            .timeout(Duration::from_secs(120))
            .call()
            .map_err(|e| http_error("OpenRouter", e))?;
        let ext = ext_for(resp.content_type());
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut resp.into_reader(), &mut bytes)
            .map_err(|e| tf!("Could not download the image: {}", "No se pudo descargar la imagen: {}", e))?;
        return Ok((bytes, ext.into()));
    }
    Err(tf!(
        "OpenRouter did not return an image. {}",
        "OpenRouter no devolvió una imagen. {}",
        v.to_string().chars().take(300).collect::<String>()
    ))
}

/// Pide una imagen a Gemini. Devuelve (bytes, extensión).
pub fn gemini_image(key: &str, model: &str, aspect: &str, prompt: &str) -> Result<(Vec<u8>, String), String> {
    if key.trim().is_empty() {
        return Err(t("The Gemini key is missing (go to Settings).", "Falta la clave de Gemini (ve a Ajustes).").into());
    }
    let model = if model.trim().is_empty() { crate::store::GEMINI_MODEL } else { model.trim() };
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
    use super::{crop_to_aspect, is_cloudflare_daily_limit, is_free_tier_without_quota};

    fn square_jpeg(n: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(n, n, image::Rgb([20, 90, 200]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::codecs::jpeg::JpegEncoder::new(&mut out).encode_image(&img).unwrap();
        out.into_inner()
    }

    #[test]
    fn crops_square_to_requested_shape() {
        let sq = square_jpeg(1000);
        let (b, ext) = crop_to_aspect(&sq, "16:9").unwrap();
        let img = image::load_from_memory(&b).unwrap();
        assert_eq!((img.width(), img.height(), ext.as_str()), (1000, 562, "jpg"));
        let (b, _) = crop_to_aspect(&sq, "4:5").unwrap();
        let img = image::load_from_memory(&b).unwrap();
        assert_eq!((img.width(), img.height()), (800, 1000));
        let (b, ext) = crop_to_aspect(&sq, "1:1").unwrap();
        assert_eq!((b, ext.as_str()), (sq, "jpg"));
    }

    #[test]
    fn detects_cloudflare_daily_limit() {
        assert!(is_cloudflare_daily_limit("4006: you have used up your daily free allocation of 10,000 neurons, please upgrade"));
        assert!(!is_cloudflare_daily_limit("Authentication error"));
    }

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

/// The newest published release on GitHub: (version without the "v", page URL).
pub fn latest_release() -> Result<(String, String), String> {
    let repo = env!("CARGO_PKG_REPOSITORY").trim_end_matches('/');
    let url = format!("{}/releases/latest", repo.replace("https://github.com/", "https://api.github.com/repos/"));
    let v: Value = ureq::get(&url)
        .set("User-Agent", "amatla")
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(20))
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => t("No published versions were found yet.", "Todavía no hay versiones publicadas.").to_string(),
            e => http_error("GitHub", e),
        })?
        .into_json()
        .map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().ok_or(t("GitHub did not return a version.", "GitHub no devolvió una versión."))?;
    let page = v["html_url"].as_str().map(str::to_string).unwrap_or_else(|| format!("{repo}/releases/latest"));
    Ok((tag.trim_start_matches(['v', 'V']).to_string(), page))
}

/// True when version `a` (like "0.10.1") is newer than `b`.
pub fn version_newer(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> { s.split(['.', '-', '+']).take(3).map(|p| p.parse().unwrap_or(0)).collect() };
    parse(a) > parse(b)
}

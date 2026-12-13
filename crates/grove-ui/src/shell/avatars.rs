//! History avatars. GPUI keys each load (pending, successful or missing) by
//! provider URL across all views, so scrolling never launches a second request.
use std::io::{Cursor, Read};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    AnimationExt as _, App, Asset, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderImage, RenderOnce, SpringAnimation, SpringConfig, StatefulInteractiveElement as _,
    Styled as _, Window, deferred, div, img, px,
};
use grove_core::model::{CommitSummary, RemoteHost};
use reqwest::{Url, blocking::Client};

use crate::app::AppState;
use crate::theme::to_hsla;

const MAX_VISIBLE: usize = 4;
const SIZE: f32 = 18.;
const STEP: f32 = 10.;
const OPEN_STEP: f32 = SIZE + 2.;

trait AvatarProvider {
    fn supports(&self, host: &RemoteHost) -> bool;
    fn url(&self, email: &str) -> Option<Url>;
}

struct GitHub;
impl AvatarProvider for GitHub {
    fn supports(&self, host: &RemoteHost) -> bool {
        matches!(host, RemoteHost::Hosted(name) if name == "github.com")
            || *host == RemoteHost::Local
    }

    fn url(&self, email: &str) -> Option<Url> {
        let email = email.trim().to_ascii_lowercase();
        let (user, domain) = email.split_once('@')?;
        if user.is_empty()
            || domain.is_empty()
            || domain.contains('@')
            || email.contains(char::is_whitespace)
        {
            return None;
        }
        let mut url = Url::parse("https://avatars.githubusercontent.com/u/e?s=48").ok()?;
        if domain == "users.noreply.github.com" {
            if let Some((id, _)) = user.split_once('+')
                && let Ok(id) = id.parse::<u64>()
            {
                url.set_path(&format!("/u/{id}"));
            } else if user.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                url.set_path(&format!("/{user}"));
            } else {
                return None;
            }
        } else {
            url.query_pairs_mut().append_pair("email", &email);
        }
        Some(url)
    }
}

struct Avatar;
impl Asset for Avatar {
    type Source = Url;
    type Output = Option<Arc<RenderImage>>;

    fn load(url: Url, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        static SLOTS: smol::lock::Semaphore = smol::lock::Semaphore::new(4);
        async move {
            let _slot = SLOTS.acquire().await;
            smol::unblock(move || download(url)).await
        }
    }
}

fn download(url: Url) -> Option<Arc<RenderImage>> {
    static CLIENT: LazyLock<Option<Client>> = LazyLock::new(|| {
        Client::builder()
            .timeout(Duration::from_secs(6))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .ok()
    });
    let response = CLIENT.as_ref()?.get(url).send().ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut bytes = Vec::new();
    const LIMIT: u64 = 256 * 1024;
    response.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    decode(&bytes)
}

fn decode(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    // GitHub returns an unscaled 420px identicon with HTTP 200 for unknown
    // emails. Only accept thumbnails; also bound decode work before allocation.
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(96);
    limits.max_image_height = Some(96);
    reader.limits(limits);
    let mut pixels = reader.decode().ok()?.into_rgba8();
    // GPUI uses BGRA.
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
}

fn show_stack(images: &[Option<Arc<RenderImage>>]) -> bool {
    !matches!(images, [] | [None])
}

#[derive(IntoElement)]
pub(super) struct AvatarStack {
    people: Vec<(String, String)>,
    host: RemoteHost,
    count: usize,
}

impl AvatarStack {
    pub(super) fn new(commit: &CommitSummary, host: &RemoteHost) -> Self {
        let people = std::iter::once((&commit.author_name, &commit.author_email)).chain(
            commit
                .other_participants
                .iter()
                .map(|p| (&p.name, &p.email)),
        );
        Self {
            people: people
                .take(MAX_VISIBLE)
                .map(|(name, email)| (name.clone(), email.clone()))
                .collect(),
            host: host.clone(),
            count: commit.other_participants.len() + 1,
        }
    }
}

impl RenderOnce for AvatarStack {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if !AppState::global(cx).prefs.git.history_avatars {
            return div().into_any_element();
        }
        let provider = [&GitHub as &dyn AvatarProvider]
            .into_iter()
            .find(|p| p.supports(&self.host));
        let mut images = self
            .people
            .iter()
            .map(|(_, email)| {
                provider
                    .and_then(|p| p.url(email))
                    .and_then(|key| window.use_asset::<Avatar>(&key, cx).flatten())
            })
            .collect::<Vec<_>>();
        if !show_stack(&images) {
            return div().into_any_element();
        }
        let colors = &AppState::global(cx).active_theme.colors;
        let background = to_hsla(colors.bg_card.as_opaque());
        let extra = self.count.saturating_sub(MAX_VISIBLE);
        if extra > 0 {
            images.push(None);
        }
        let faces = images
            .into_iter()
            .enumerate()
            .map(|(ix, image)| {
                let face = div()
                    .absolute()
                    .size(px(SIZE))
                    .rounded_full()
                    .border_1()
                    .border_color(background)
                    .bg(to_hsla(colors.bg_muted.as_opaque()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.))
                    .line_height(px(12.))
                    .text_color(to_hsla(colors.fg_secondary));
                match image {
                    Some(image) => face.child(img(image).size_full().rounded_full()),
                    None if ix == MAX_VISIBLE => face.child(format!("+{extra}")),
                    None => face.child("?"),
                }
            })
            .collect::<Vec<_>>();
        let labels = self
            .people
            .into_iter()
            .map(|(name, email)| if name.is_empty() { email } else { name })
            .collect::<Vec<_>>()
            .join(", ");
        let gaps = (faces.len() - 1) as f32;
        let slot = div()
            .relative()
            .flex_shrink_0()
            .mr(px(5.))
            .h(px(SIZE))
            .w(px(SIZE + STEP * gaps));
        let strip = div()
            .id("participants")
            .absolute()
            .left_0()
            .h(px(SIZE))
            .tooltip(move |w, cx| Tooltip::new(labels.clone()).build(w, cx));
        if faces.len() == 1 {
            return slot
                .child(strip.w(px(SIZE)).children(faces))
                .into_any_element();
        }

        // Only the absolute strip grows. Its entire width (including gaps) stays
        // hoverable. The first avatar and the surrounding text stay anchored.
        let hover = window.use_keyed_state("participant-hover", cx, |_, _| false);
        let target = if *hover.read(cx) { OPEN_STEP } else { STEP };
        let strip = strip.on_hover(move |over, _, cx| hover.write(cx, *over));
        let motion = SpringAnimation::new(SpringConfig::new(1200., 68., 1.)).to(target);
        slot.with_spring("participant-spacing", motion, move |slot, step| {
            let strip = strip.w(px(SIZE + step * gaps)).children(
                faces
                    .into_iter()
                    .enumerate()
                    .map(|(ix, face)| face.left(px(ix as f32 * step))),
            );
            if step > STEP {
                slot.child(deferred(strip.bg(background).rounded_full().shadow_sm()))
            } else {
                slot.child(strip)
            }
        })
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_keys_are_scoped_normalized_and_encoded() {
        assert!(GitHub.supports(&RemoteHost::Hosted("github.com".into())));
        assert!(!GitHub.supports(&RemoteHost::Hosted("github.com.example.org".into())));
        assert!(!GitHub.supports(&RemoteHost::Unknown));
        assert_eq!(
            GitHub.url(" Alice@Example.Org "),
            GitHub.url("alice@example.org")
        );
        let key = GitHub.url("user+tag&test@example.org").unwrap();
        assert_eq!(
            key.query_pairs().last().unwrap().1,
            "user+tag&test@example.org"
        );
        assert_eq!(
            GitHub
                .url("123+alice@users.noreply.github.com")
                .unwrap()
                .path(),
            "/u/123"
        );
        assert_eq!(
            GitHub.url("alice@users.noreply.github.com").unwrap().path(),
            "/alice"
        );
        assert!(GitHub.url("invalid").is_none());
    }

    #[test]
    fn hides_only_a_single_miss_and_rejects_default_identicons() {
        let png = |side| {
            let mut bytes = Cursor::new(Vec::new());
            image::RgbaImage::new(side, side)
                .write_to(&mut bytes, image::ImageFormat::Png)
                .unwrap();
            bytes.into_inner()
        };
        let thumbnail = decode(&png(48));
        assert!(thumbnail.is_some());
        assert!(decode(&png(420)).is_none());
        assert!(decode(b"not a picture").is_none());
        assert!(show_stack(std::slice::from_ref(&thumbnail)));
        assert!(!show_stack(&[None]));
        assert!(show_stack(&[None, thumbnail]));
        assert!(show_stack(&[None, None]));
    }
}

use std::sync::Arc;

use async_trait::async_trait;
use mellowlight_core_types::{CoreError, CoreResult, MediaAttachment, MediaKind, MediaStatus};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

#[async_trait]
pub trait PromptRefiner: Send + Sync {
    async fn refine_prompt(
        &self,
        appearance_tags: &[String],
        recent_context: &str,
        kind: MediaKind,
    ) -> CoreResult<String>;
}

#[async_trait]
pub trait ImageGenProvider: Send + Sync {
    async fn generate_image(
        &self,
        prompt: &str,
        reference_images: &[String],
        job_id: &str,
    ) -> CoreResult<String>;
}

#[async_trait]
pub trait PvComposer: Send + Sync {
    async fn compose_pv(
        &self,
        image_urls_or_hashes: &[String],
        script: &str,
        job_id: &str,
    ) -> CoreResult<String>;
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MediaJob {
    pub id: String,
    pub session_id: String,
    pub message_id: String,
    pub kind: MediaKind,
    pub appearance_tags: Vec<String>,
    pub recent_context: String,
    pub source_media_urls: Vec<String>,
    #[serde(default)]
    pub reference_images: Vec<String>,
    #[serde(default)]
    pub use_reference_image: bool,
    #[serde(default)]
    pub provider_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MediaJobEvent {
    pub job_id: String,
    pub session_id: String,
    pub message_id: String,
    pub kind: MediaKind,
    pub status: MediaStatus,
    pub attachment: Option<MediaAttachment>,
    pub error: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct SimplePromptRefiner;

#[async_trait]
impl PromptRefiner for SimplePromptRefiner {
    async fn refine_prompt(
        &self,
        appearance_tags: &[String],
        recent_context: &str,
        kind: MediaKind,
    ) -> CoreResult<String> {
        let tags = if appearance_tags.is_empty() {
            "anime cinematic illustration, expressive lighting".to_string()
        } else {
            appearance_tags.join(", ")
        };
        let snippet: String = recent_context
            .split_whitespace()
            .take(32)
            .collect::<Vec<_>>()
            .join(" ");
        let prefix = match kind {
            MediaKind::Illustration => "scene cg, detailed background",
            MediaKind::PvVideo => "cinematic storyboard, ken burns motion",
            MediaKind::Voice => "emotional dialogue narration",
        };
        if snippet.is_empty() {
            Ok(format!("{prefix}, {tags}"))
        } else {
            Ok(format!("{prefix}, {tags}, scene: {snippet}"))
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct MockImageGenProvider;

#[async_trait]
impl ImageGenProvider for MockImageGenProvider {
    async fn generate_image(
        &self,
        _prompt: &str,
        _reference_images: &[String],
        job_id: &str,
    ) -> CoreResult<String> {
        Ok(format!("mellowlight://media/illustration/{job_id}.png"))
    }
}

#[derive(Debug, Default, Clone)]
pub struct MockPvComposer;

#[async_trait]
impl PvComposer for MockPvComposer {
    async fn compose_pv(
        &self,
        _image_urls_or_hashes: &[String],
        _script: &str,
        job_id: &str,
    ) -> CoreResult<String> {
        Ok(format!("mellowlight://media/pv/{job_id}.mp4"))
    }
}

#[derive(Clone)]
pub struct MediaPipelineHandle {
    tx: mpsc::Sender<MediaJob>,
}

impl MediaPipelineHandle {
    pub async fn submit(&self, job: MediaJob) -> CoreResult<()> {
        self.tx
            .send(job)
            .await
            .map_err(|e| CoreError::Media(format!("media pipeline closed: {e}")))
    }
}

pub struct MediaPipeline;

impl MediaPipeline {
    pub fn spawn(
        buffer: usize,
        refiner: Arc<dyn PromptRefiner>,
        image_gen: Arc<dyn ImageGenProvider>,
        pv_composer: Arc<dyn PvComposer>,
    ) -> (MediaPipelineHandle, mpsc::Receiver<MediaJobEvent>) {
        let (job_tx, mut job_rx) = mpsc::channel::<MediaJob>(buffer.max(1));
        let (event_tx, event_rx) = mpsc::channel::<MediaJobEvent>(buffer.max(1) * 4);

        tokio::spawn(async move {
            while let Some(job) = job_rx.recv().await {
                let _ = event_tx
                    .send(MediaJobEvent {
                        job_id: job.id.clone(),
                        session_id: job.session_id.clone(),
                        message_id: job.message_id.clone(),
                        kind: job.kind,
                        status: MediaStatus::Pending,
                        attachment: None,
                        error: None,
                    })
                    .await;

                let _ = event_tx
                    .send(MediaJobEvent {
                        job_id: job.id.clone(),
                        session_id: job.session_id.clone(),
                        message_id: job.message_id.clone(),
                        kind: job.kind,
                        status: MediaStatus::Generating,
                        attachment: None,
                        error: None,
                    })
                    .await;

                let result = Self::process_job(
                    &job,
                    refiner.as_ref(),
                    image_gen.as_ref(),
                    pv_composer.as_ref(),
                )
                .await;

                let final_event = match result {
                    Ok(attachment) => MediaJobEvent {
                        job_id: job.id,
                        session_id: job.session_id,
                        message_id: job.message_id,
                        kind: job.kind,
                        status: MediaStatus::Ready,
                        attachment: Some(attachment),
                        error: None,
                    },
                    Err(err) => MediaJobEvent {
                        job_id: job.id,
                        session_id: job.session_id,
                        message_id: job.message_id,
                        kind: job.kind,
                        status: MediaStatus::Failed,
                        attachment: None,
                        error: Some(err.to_string()),
                    },
                };

                if event_tx.send(final_event).await.is_err() {
                    break;
                }
            }
        });

        (MediaPipelineHandle { tx: job_tx }, event_rx)
    }

    async fn process_job(
        job: &MediaJob,
        refiner: &dyn PromptRefiner,
        image_gen: &dyn ImageGenProvider,
        pv_composer: &dyn PvComposer,
    ) -> CoreResult<MediaAttachment> {
        let prompt = refiner
            .refine_prompt(&job.appearance_tags, &job.recent_context, job.kind)
            .await?;

        let url_or_hash = match job.kind {
            MediaKind::Illustration => {
                let refs: &[String] = if job.use_reference_image {
                    &job.reference_images
                } else {
                    &[]
                };
                image_gen.generate_image(&prompt, refs, &job.id).await?
            }
            MediaKind::PvVideo => {
                pv_composer
                    .compose_pv(&job.source_media_urls, &prompt, &job.id)
                    .await?
            }
            MediaKind::Voice => format!("mellowlight://media/voice/{}.wav", job.id),
        };

        Ok(MediaAttachment {
            id: job.id.clone(),
            kind: job.kind,
            url_or_hash,
            prompt,
            status: MediaStatus::Ready,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[tokio::test]
    async fn media_pipeline_emits_lifecycle_events() {
        let (handle, mut events) = MediaPipeline::spawn(
            8,
            Arc::new(SimplePromptRefiner),
            Arc::new(MockImageGenProvider),
            Arc::new(MockPvComposer),
        );

        handle
            .submit(MediaJob {
                id: "job-1".into(),
                session_id: "sess-1".into(),
                message_id: "msg-1".into(),
                kind: MediaKind::Illustration,
                appearance_tags: vec!["silver hair".into(), "starlight cloak".into()],
                recent_context: "She looked up at the crescent moon.".into(),
                source_media_urls: vec![],
                reference_images: vec![],
                use_reference_image: false,
                provider_name: None,
            })
            .await
            .unwrap();

        let e1 = events.recv().await.unwrap();
        let e2 = events.recv().await.unwrap();
        let e3 = events.recv().await.unwrap();

        assert_eq!(e1.status, MediaStatus::Pending);
        assert_eq!(e2.status, MediaStatus::Generating);
        assert_eq!(e3.status, MediaStatus::Ready);
        let attachment = e3.attachment.unwrap();
        assert!(attachment.prompt.contains("silver hair"));
        assert!(attachment.url_or_hash.contains("job-1.png"));
    }

    #[tokio::test]
    async fn media_pipeline_composes_pv_video() {
        let (handle, mut events) = MediaPipeline::spawn(
            4,
            Arc::new(SimplePromptRefiner),
            Arc::new(MockImageGenProvider),
            Arc::new(MockPvComposer),
        );

        handle
            .submit(MediaJob {
                id: "pv-1".into(),
                session_id: "sess-1".into(),
                message_id: "msg-2".into(),
                kind: MediaKind::PvVideo,
                appearance_tags: vec![],
                recent_context: "Final showdown beneath the clocktower.".into(),
                source_media_urls: vec!["hash-a".into(), "hash-b".into()],
                reference_images: vec![],
                use_reference_image: false,
                provider_name: None,
            })
            .await
            .unwrap();

        let _ = events.recv().await.unwrap();
        let _ = events.recv().await.unwrap();
        let ready = events.recv().await.unwrap();
        assert_eq!(ready.status, MediaStatus::Ready);
        assert_eq!(
            ready.attachment.unwrap().url_or_hash,
            "mellowlight://media/pv/pv-1.mp4"
        );
    }

    struct RecordingImageProvider {
        seen_refs: Arc<Mutex<Vec<Vec<String>>>>,
    }

    #[async_trait]
    impl ImageGenProvider for RecordingImageProvider {
        async fn generate_image(
            &self,
            _prompt: &str,
            reference_images: &[String],
            job_id: &str,
        ) -> CoreResult<String> {
            self.seen_refs
                .lock()
                .unwrap()
                .push(reference_images.to_vec());
            Ok(format!("mellowlight://media/illustration/{job_id}.png"))
        }
    }

    #[tokio::test]
    async fn media_pipeline_gates_reference_images_by_flag() {
        let seen_refs = Arc::new(Mutex::new(Vec::new()));
        let (handle, mut events) = MediaPipeline::spawn(
            8,
            Arc::new(SimplePromptRefiner),
            Arc::new(RecordingImageProvider {
                seen_refs: seen_refs.clone(),
            }),
            Arc::new(MockPvComposer),
        );

        handle
            .submit(MediaJob {
                id: "ref-on".into(),
                session_id: "s1".into(),
                message_id: "m1".into(),
                kind: MediaKind::Illustration,
                appearance_tags: vec!["silver hair".into()],
                recent_context: "Tea room".into(),
                source_media_urls: vec![],
                reference_images: vec!["data:image/png;base64,ref1".into()],
                use_reference_image: true,
                provider_name: Some("Flux 1.1 Pro".into()),
            })
            .await
            .unwrap();

        for _ in 0..3 {
            let _ = events.recv().await.unwrap();
        }

        handle
            .submit(MediaJob {
                id: "ref-off".into(),
                session_id: "s1".into(),
                message_id: "m2".into(),
                kind: MediaKind::Illustration,
                appearance_tags: vec!["silver hair".into()],
                recent_context: "Tea room".into(),
                source_media_urls: vec![],
                reference_images: vec!["data:image/png;base64,ref1".into()],
                use_reference_image: false,
                provider_name: Some("ComfyUI".into()),
            })
            .await
            .unwrap();

        for _ in 0..3 {
            let _ = events.recv().await.unwrap();
        }

        let recorded = seen_refs.lock().unwrap();
        assert_eq!(recorded.len(), 2);
        assert_eq!(recorded[0], vec!["data:image/png;base64,ref1".to_string()]);
        assert!(recorded[1].is_empty());
    }
}

pub mod consistency;
pub mod gemini;
pub mod openai;
pub mod provider;
pub mod rate_limit;
pub mod router;
mod sse;

pub use consistency::{
    calibration_for_family, compile_request_for_provider, compile_request_for_provider_with_tier,
    detect_model_family, model_tuning_key, normalize_response, normalize_response_for_provider,
    resolve_model_tuning,
};
pub use gemini::{build_gemini_payload, parse_gemini_sse_line, GeminiProvider};
pub use openai::{
    build_openai_payload, build_openai_payload_for_endpoint, parse_openai_sse_line,
    OpenAiCompatProvider,
};
pub use provider::{ChatCompletion, ChatProvider, ChatStream};
pub use rate_limit::{RateLimitUsageSnapshot, RateLimiter, RateLimiterRegistry};
pub use router::{FailoverRouter, RouterEntry, DEFAULT_REFUSAL_MARKERS};

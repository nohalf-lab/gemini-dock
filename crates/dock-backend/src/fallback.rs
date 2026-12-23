use crate::{
    AntigravityCliBackend, BackendError, BackendKind, ChatRequest, GeminiCliBackend,
    GeminiDirectApiBackend, ModelBackend, OpenAiCompatBackend, OpenAiCompatConfig, StreamEvent,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;

/// One step in the automatic quota fallback chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FallbackRoute {
    pub kind: BackendKind,
    pub model: String,
    pub label: String,
}

/// Ordered quota fallback chain: Gemini Pro -> Gemini Flash -> Antigravity (`agy`) -> Local LLM
/// (only when `allow_local_fallback` is explicitly enabled).
#[derive(Debug, Clone)]
pub struct QuotaFallbackChain {
    pub enabled: bool,
    /// Opt-in flag allowing cloud backends to fall back to `LocalOpenAi` (`127.0.0.1:...`).
    /// Defaults to `false` so fresh users without a local server never hit `Connection refused`.
    pub allow_local_fallback: bool,
    /// Optional Google AI Studio `GEMINI_API_KEY` enabling direct Official Gemini REST API
    /// execution without requiring Node.js or `@google/gemini-cli`.
    pub gemini_api_key: Option<String>,
    pub routes: Vec<FallbackRoute>,
}

impl Default for QuotaFallbackChain {
    fn default() -> Self {
        Self {
            enabled: true,
            allow_local_fallback: false,
            gemini_api_key: None,
            routes: vec![
                FallbackRoute {
                    kind: BackendKind::GeminiCli,
                    model: "gemini-2.5-pro".into(),
                    label: "Gemini 2.5 Pro".into(),
                },
                FallbackRoute {
                    kind: BackendKind::GeminiCli,
                    model: "gemini-2.5-flash".into(),
                    label: "Gemini 2.5 Flash".into(),
                },
                FallbackRoute {
                    kind: BackendKind::AntigravityCli,
                    model: "agy-default".into(),
                    label: "Antigravity (agy)".into(),
                },
                FallbackRoute {
                    kind: BackendKind::LocalOpenAi,
                    model: "local-model".into(),
                    label: "Local OpenAI LLM".into(),
                },
            ],
        }
    }
}

impl QuotaFallbackChain {
    /// Builds the ordered route plan enforcing:
    /// - Never falls back upward from `LocalOpenAi` to cloud backends (privacy invariant).
    /// - Never includes `LocalOpenAi` as a fallback unless `allow_local_fallback == true`.
    pub fn build_plan(&self, primary_kind: BackendKind, primary_model: &str) -> Vec<FallbackRoute> {
        let mut plan = vec![FallbackRoute {
            kind: primary_kind,
            model: primary_model.to_string(),
            label: format!("{} ({})", primary_kind.short_label(), primary_model),
        }];

        if !self.enabled {
            return plan;
        }

        // Strict privacy guard: Local AI must NEVER fall back upward to cloud backends.
        if primary_kind == BackendKind::LocalOpenAi {
            return plan;
        }

        for r in &self.routes {
            if r.kind == BackendKind::LocalOpenAi && !self.allow_local_fallback {
                continue;
            }
            if r.kind == primary_kind && r.model == primary_model {
                continue;
            }
            plan.push(r.clone());
        }
        plan
    }

    fn effective_api_key(&self, request: &ChatRequest) -> Option<String> {
        request
            .gemini_api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .or_else(|| {
                self.gemini_api_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|k| !k.is_empty())
            })
            .map(str::to_string)
    }

    fn is_unavailable_fallback_error(err: &BackendError) -> bool {
        match err {
            BackendError::GeminiCliNotFound { .. } | BackendError::AntigravityCliNotFound => true,
            BackendError::Http(e) => e.is_connect(),
            BackendError::Process(msg) => {
                let lower = msg.to_ascii_lowercase();
                lower.contains("connection refused")
                    || lower.contains("not found")
                    || lower.contains("no such file")
                    || lower.contains("connect error")
            }
            _ => false,
        }
    }

    fn next_eligible_route_index(
        plan: &[FallbackRoute],
        after_idx: usize,
        gemini_cli_missing: bool,
        agy_cli_missing: bool,
    ) -> Option<usize> {
        ((after_idx + 1)..plan.len()).find(|&j| {
            let candidate = &plan[j];
            if gemini_cli_missing && candidate.kind == BackendKind::GeminiCli {
                return false;
            }
            if agy_cli_missing && candidate.kind == BackendKind::AntigravityCli {
                return false;
            }
            true
        })
    }

    /// Executes the primary route and, if enabled and a 429/timeout/missing error occurs,
    /// automatically falls back through the remaining eligible routes in order.
    pub async fn send_with_fallback(
        &self,
        primary_kind: BackendKind,
        primary_model: String,
        local_cfg: OpenAiCompatConfig,
        request: ChatRequest,
        tx: mpsc::Sender<StreamEvent>,
        cancel: Arc<AtomicBool>,
    ) -> Result<(), BackendError> {
        let plan = self.build_plan(primary_kind, &primary_model);
        let api_key = self.effective_api_key(&request);
        let use_direct_gemini_api = api_key.is_some() && crate::resolved_gemini_path().is_none();

        let mut primary_err: Option<BackendError> = None;
        let mut last_err = BackendError::Process("no backend route executed".into());
        let mut gemini_cli_missing = false;
        let mut agy_cli_missing = false;

        let mut idx = 0usize;
        while idx < plan.len() {
            if cancel.load(Ordering::SeqCst) {
                return Err(BackendError::Cancelled);
            }

            let route = &plan[idx];
            if gemini_cli_missing && route.kind == BackendKind::GeminiCli {
                idx += 1;
                continue;
            }
            if agy_cli_missing && route.kind == BackendKind::AntigravityCli {
                idx += 1;
                continue;
            }

            let mut req_clone = request.clone();
            if req_clone
                .gemini_api_key
                .as_deref()
                .map(str::trim)
                .is_none_or(str::is_empty)
            {
                req_clone.gemini_api_key = api_key.clone();
            }
            req_clone.model = if route.kind == BackendKind::LocalOpenAi {
                Some(local_cfg.model.clone())
            } else {
                Some(route.model.clone())
            };

            let backend: Box<dyn ModelBackend> = match route.kind {
                BackendKind::GeminiCli => match (use_direct_gemini_api, api_key.as_deref()) {
                    (true, Some(key)) => Box::new(GeminiDirectApiBackend::new(
                        key.to_string(),
                        route.model.clone(),
                    )),
                    _ => Box::new(GeminiCliBackend::default()),
                },
                BackendKind::AntigravityCli => Box::new(AntigravityCliBackend::default()),
                BackendKind::LocalOpenAi => Box::new(OpenAiCompatBackend::new(local_cfg.clone())),
            };

            match backend
                .send_message(req_clone, tx.clone(), Arc::clone(&cancel))
                .await
            {
                Ok(()) => return Ok(()),
                Err(err) => {
                    if matches!(err, BackendError::Cancelled) {
                        return Err(err);
                    }
                    if matches!(err, BackendError::GeminiCliNotFound { .. }) {
                        gemini_cli_missing = true;
                    }
                    if matches!(err, BackendError::AntigravityCliNotFound) {
                        agy_cli_missing = true;
                    }

                    let is_primary = idx == 0;
                    let next_idx = if self.enabled && err.is_fallback_eligible() {
                        Self::next_eligible_route_index(
                            &plan,
                            idx,
                            gemini_cli_missing,
                            agy_cli_missing,
                        )
                    } else {
                        None
                    };

                    if let Some(next_i) = next_idx {
                        let next_route = &plan[next_i];
                        let _ = tx
                            .send(StreamEvent::FallbackNotice {
                                from: route.label.clone(),
                                to: next_route.label.clone(),
                                reason: err.to_string(),
                            })
                            .await;
                        if is_primary {
                            primary_err = Some(err);
                        } else {
                            last_err = err;
                        }
                        idx = next_i;
                        continue;
                    }

                    // Preserve the primary backend's actionable error when fallback routes only
                    // failed because they are uninstalled or unreachable (`Connection refused`).
                    let final_err = if !is_primary && Self::is_unavailable_fallback_error(&err) {
                        primary_err.take().unwrap_or(err)
                    } else {
                        err
                    };
                    let _ = tx.send(StreamEvent::Error(final_err.to_string())).await;
                    return Err(final_err);
                }
            }
        }

        let final_err = primary_err.unwrap_or(last_err);
        let _ = tx.send(StreamEvent::Error(final_err.to_string())).await;
        Err(final_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_chain_orders_pro_flash_agy_local_with_local_fallback_disabled() {
        let chain = QuotaFallbackChain::default();
        assert!(chain.enabled);
        assert!(!chain.allow_local_fallback);
        assert_eq!(chain.routes.len(), 4);
        assert_eq!(chain.routes[0].model, "gemini-2.5-pro");
        assert_eq!(chain.routes[1].model, "gemini-2.5-flash");
        assert_eq!(chain.routes[2].kind, BackendKind::AntigravityCli);
        assert_eq!(chain.routes[3].kind, BackendKind::LocalOpenAi);
    }

    #[test]
    fn never_falls_back_upward_from_local_to_cloud() {
        let chain = QuotaFallbackChain {
            allow_local_fallback: true,
            ..Default::default()
        };
        let plan = chain.build_plan(BackendKind::LocalOpenAi, "local");
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].kind, BackendKind::LocalOpenAi);
    }

    #[test]
    fn excludes_local_fallback_unless_explicitly_enabled() {
        let chain = QuotaFallbackChain::default();
        let plan = chain.build_plan(BackendKind::GeminiCli, "gemini-2.5-pro");
        assert!(plan.iter().all(|r| r.kind != BackendKind::LocalOpenAi));
        assert_eq!(plan.len(), 3);

        let opt_in = QuotaFallbackChain {
            allow_local_fallback: true,
            ..Default::default()
        };
        let plan_with_local = opt_in.build_plan(BackendKind::GeminiCli, "gemini-2.5-pro");
        assert_eq!(plan_with_local.len(), 4);
        assert_eq!(plan_with_local[3].kind, BackendKind::LocalOpenAi);
    }

    #[test]
    fn skips_duplicate_gemini_cli_routes_after_not_found() {
        let chain = QuotaFallbackChain::default();
        let plan = chain.build_plan(BackendKind::GeminiCli, "gemini-2.5-pro");
        // Index 0 = Pro, Index 1 = Flash, Index 2 = Agy.
        let next = QuotaFallbackChain::next_eligible_route_index(&plan, 0, true, false);
        assert_eq!(next, Some(2));
        assert_eq!(plan[2].kind, BackendKind::AntigravityCli);
    }

    #[test]
    fn detects_429_and_timeout_for_fallback() {
        assert!(BackendError::RateLimited {
            retry_after_ms: 1000
        }
        .is_fallback_eligible());
        assert!(BackendError::TimedOut.is_fallback_eligible());
        assert!(BackendError::Process("HTTP 429 RESOURCE_EXHAUSTED".into()).is_fallback_eligible());
        assert!(!BackendError::Cancelled.is_fallback_eligible());
    }
}

use crate::{ChatMessage, MessageRole};

/// Default threshold (80%) at which automatic context compaction triggers.
pub const DEFAULT_COMPACTION_THRESHOLD: f32 = 0.80;

/// Result returned when automatic compaction shrinks message history.
#[derive(Debug, Clone)]
pub struct CompactionResult {
    pub before_tokens: u64,
    pub after_tokens: u64,
    pub compacted_messages: usize,
    pub summary: String,
}

/// Tracks session input/output token counts and compacts old tool outputs at 80% context usage.
#[derive(Debug, Clone)]
pub struct ContextManager {
    pub context_limit: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub threshold: f32,
    pub compaction_count: u32,
}

impl ContextManager {
    pub fn new(context_limit: u64) -> Self {
        Self {
            context_limit: context_limit.max(1024),
            input_tokens: 0,
            output_tokens: 0,
            threshold: DEFAULT_COMPACTION_THRESHOLD,
            compaction_count: 0,
        }
    }

    pub fn record_usage(&mut self, input: u64, output: u64) {
        self.input_tokens = self.input_tokens.saturating_add(input);
        self.output_tokens = self.output_tokens.saturating_add(output);
    }

    pub fn total_tokens(&self) -> u64 {
        self.input_tokens.saturating_add(self.output_tokens)
    }

    /// Approximate token estimator (handles both ASCII and CJK multibyte characters).
    pub fn estimate_tokens(text: &str) -> u64 {
        let mut ascii_chars = 0usize;
        let mut non_ascii_chars = 0usize;
        for ch in text.chars() {
            if ch.is_ascii() {
                ascii_chars += 1;
            } else {
                non_ascii_chars += 1;
            }
        }
        // ~4 ASCII chars per token, ~1.5 CJK/Unicode chars per token
        let est = (ascii_chars.div_ceil(4)) + (non_ascii_chars * 2).div_ceil(3);
        est.max(1) as u64
    }

    pub fn estimate_messages_tokens(messages: &[ChatMessage]) -> u64 {
        messages
            .iter()
            .map(|m| Self::estimate_tokens(&m.content) + 4)
            .sum()
    }

    pub fn usage_ratio(&self) -> f32 {
        (self.total_tokens() as f32 / self.context_limit as f32).clamp(0.0, 1.0)
    }

    pub fn usage_percent(&self) -> f32 {
        self.usage_ratio() * 100.0
    }

    pub fn should_compact(&self, messages: &[ChatMessage]) -> bool {
        let current = self
            .total_tokens()
            .max(Self::estimate_messages_tokens(messages));
        (current as f32 / self.context_limit as f32) >= self.threshold
    }

    /// Compacts older tool outputs and verbose historical turns while strictly preserving:
    /// 1. All `System` messages
    /// 2. Any message containing `TODO` or `plan` markers (case-insensitive)
    /// 3. The most recent `keep_recent` messages verbatim
    pub fn compact_if_needed(
        &mut self,
        messages: &mut [ChatMessage],
        keep_recent: usize,
    ) -> Option<CompactionResult> {
        let before_tokens = Self::estimate_messages_tokens(messages).max(self.total_tokens());
        if (before_tokens as f32 / self.context_limit as f32) < self.threshold {
            return None;
        }

        let len = messages.len();
        let cutoff = len.saturating_sub(keep_recent.max(2));
        let mut compacted_count = 0usize;

        for msg in messages.iter_mut().take(cutoff) {
            if msg.role == MessageRole::System {
                continue;
            }
            if contains_plan_or_todo(&msg.content) {
                // Preserve TODO/plan blocks intact.
                continue;
            }

            if msg.role == MessageRole::Tool && msg.content.len() > 240 {
                let preview: String = msg.content.chars().take(160).collect();
                msg.content = format!(
                    "[compacted tool output: {} chars -> summary] {}...",
                    msg.content.len(),
                    preview.replace('\n', " ")
                );
                compacted_count += 1;
            } else if msg.content.len() > 600 {
                let preview: String = msg.content.chars().take(240).collect();
                msg.content = format!(
                    "[compacted history: {} chars] {}...",
                    msg.content.len(),
                    preview.replace('\n', " ")
                );
                compacted_count += 1;
            }
        }

        let after_tokens = Self::estimate_messages_tokens(messages);
        self.input_tokens = after_tokens;
        self.output_tokens = 0;
        self.compaction_count += 1;

        let summary = format!(
            "Auto-compacted {} older entries ({} -> {} est. tokens; TODO/plan preserved)",
            compacted_count, before_tokens, after_tokens
        );

        Some(CompactionResult {
            before_tokens,
            after_tokens,
            compacted_messages: compacted_count,
            summary,
        })
    }
}

fn contains_plan_or_todo(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("todo")
        || lower.contains("plan:")
        || lower.contains("## plan")
        || lower.contains("- [ ]")
        || lower.contains("- [x]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compaction_triggers_at_80_percent_and_preserves_todo_plan() {
        let mut mgr = ContextManager::new(1000);
        let mut messages = vec![
            ChatMessage::system("System instruction"),
            ChatMessage::assistant("TODO:\n- [ ] Keep this plan intact\n- [x] Step 1"),
            ChatMessage::tool("X".repeat(3600)), // ~900 tokens -> >80% of 1000
            ChatMessage::user("Latest question"),
            ChatMessage::assistant("Latest answer"),
        ];

        assert!(mgr.should_compact(&messages));
        let res = mgr
            .compact_if_needed(&mut messages, 2)
            .expect("compaction should trigger");

        assert!(res.after_tokens < res.before_tokens);
        assert_eq!(res.compacted_messages, 1);
        assert!(messages[1].content.contains("Keep this plan intact"));
        assert!(messages[2].content.starts_with("[compacted tool output:"));
        assert_eq!(messages[3].content, "Latest question");
        assert_eq!(mgr.compaction_count, 1);
    }

    #[test]
    fn compaction_does_not_trigger_below_threshold() {
        let mut mgr = ContextManager::new(10_000);
        let mut messages = vec![ChatMessage::user("short message")];
        assert!(!mgr.should_compact(&messages));
        assert!(mgr.compact_if_needed(&mut messages, 2).is_none());
    }
}

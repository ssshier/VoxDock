use vox_core::{PolishOptions, PolishRequest, PolishTone, VoiceWorkflowMode, count_text_units};

/// Resolved polish intent after checking whether required context (such as selected text) exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectiveIntent {
    Dictate,
    Translate,
    EditSelection,
}

pub fn resolve_intent(req: &PolishRequest) -> EffectiveIntent {
    match req.options.workflow {
        VoiceWorkflowMode::Dictate => EffectiveIntent::Dictate,
        VoiceWorkflowMode::Translate => EffectiveIntent::Translate,
        VoiceWorkflowMode::EditSelection => {
            if req
                .selected_text
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            {
                EffectiveIntent::EditSelection
            } else {
                EffectiveIntent::Dictate
            }
        }
    }
}

/// Computes a tight output token budget proportional to spoken input so small LLMs cannot ramble.
pub fn compute_max_new_tokens(intent: EffectiveIntent, input_text_tokens: usize) -> usize {
    match intent {
        EffectiveIntent::Dictate => (input_text_tokens.saturating_mul(2) + 24).clamp(32, 256),
        EffectiveIntent::Translate => (input_text_tokens.saturating_mul(3) + 32).clamp(48, 320),
        EffectiveIntent::EditSelection => (input_text_tokens.saturating_mul(2) + 64).clamp(64, 384),
    }
}

fn tone_guidance(tone: PolishTone) -> &'static str {
    match tone {
        PolishTone::Clean => {
            "输出风格（清晰自然）：保持原话通顺自然，仅修正明显错别字与标点，完整保留原始语义与全部信息。"
        }
        PolishTone::Formal => {
            "输出风格（正式公文）：措辞得体规范、标点严谨，适合工作邮件或文档；仅微调口语用词，不得删减细节或凭空添加客套话。"
        }
        PolishTone::Casual => {
            "输出风格（自然聊天）：保持轻松自然的日常对话语气，不要改写成生硬书面语，完整保留原意与细节。"
        }
        PolishTone::Structured => {
            "输出风格（结构排版）：完整保留全部原话信息，仅在存在多个并列要点时用简洁列表（- 或 1.）整理层级，单句无需强行分点。"
        }
        PolishTone::CodePrompt => {
            "输出风格（编程指令）：保持代码标识符、技术术语、文件路径、命令及英文半角符号原样不变，完整保留所有技术约束与细节。"
        }
    }
}

/// Exact system prompt used when fine-tuning VoxModel Qwen3-0.6B/1.7B ASR polishers.
const BASE_ASR_SYSTEM_PROMPT: &str = "你是中文语音识别后处理助手。请只做最小必要修改：修正识别错误、错别字和同音误写，补全标点，删除明显的口头禅和无意义重复。不得改写、总结、扩写或补充信息；保持原意，数字、单位、人名和专有名词保持原词，除非其明显属于识别错误。若输入已经正确，必须原样输出。只输出最终文本，不要解释。";

fn build_dictate_system_prompt(opts: &PolishOptions, hotwords: &[String]) -> String {
    let mut extras = Vec::new();
    if !opts.remove_fillers {
        extras.push("保留原有口语语气词，不做删减。");
    }
    if !opts.self_correction {
        extras.push("不做中途撤回裁剪，完整保留原句。");
    }
    if !opts.auto_format {
        extras.push("保持单段连贯文本，不做列表拆分。");
    }
    if opts.tone != PolishTone::Clean {
        extras.push(tone_guidance(opts.tone));
    }

    let mut sys = BASE_ASR_SYSTEM_PROMPT.to_string();
    for line in extras {
        sys.push('\n');
        sys.push_str(line);
    }
    if !hotwords.is_empty() {
        sys.push_str("\n专有名词参考：");
        sys.push_str(&hotwords.join("、"));
    }
    sys
}

/// Builds a minimal, zero-thinking ChatML prompt aligned with VoxModel's Qwen3 fine-tuning template
/// (`enable_thinking=false` -> `<|im_start|>assistant\n<think>\n\n</think>\n\n`).
pub fn build_app_prompt(req: &PolishRequest) -> String {
    let intent = resolve_intent(req);
    let hotwords_line = if req.hotwords.is_empty() {
        String::new()
    } else {
        format!("\n专有名词参考：{}", req.hotwords.join("、"))
    };

    let (system_prompt, user_block) = match intent {
        EffectiveIntent::Dictate => (
            build_dictate_system_prompt(&req.options, &req.hotwords),
            req.raw_text.trim().to_string(),
        ),
        EffectiveIntent::Translate => {
            let target = if req.options.translate_target_lang.trim().is_empty() {
                "en"
            } else {
                req.options.translate_target_lang.trim()
            };
            let cleanup_hint = if req.options.remove_fillers {
                "先清理明显口水词，再"
            } else {
                ""
            };
            let tone_line = tone_guidance(req.options.tone);
            let sys = format!(
                "你是离线语音翻译助手。请{cleanup_hint}将输入文本忠实完整地翻译为 {target}：\n\
                 1. 完整保留原意、细节、数字与专有名词，严禁概括删减、回答问题或添加解释。\n\
                 2. {tone_line}\n\
                 只输出最终译文。{hotwords_line}"
            );
            (sys, req.raw_text.trim().to_string())
        }
        EffectiveIntent::EditSelection => {
            let sel = req.selected_text.as_deref().unwrap_or("").trim();
            let tone_line = tone_guidance(req.options.tone);
            let sys = format!(
                "你是离线文本改写助手。请严格按用户要求修改原文：\n\
                 1. 仅按要求修改，不编造信息，不擅自删减未要求修改的内容，不输出解释或前缀。\n\
                 2. {tone_line}\n\
                 只输出修改后的最终正文。{hotwords_line}"
            );
            let user = format!("原文：\n{sel}\n\n要求：\n{}", req.raw_text.trim());
            (sys, user)
        }
    };

    format!(
        "<|im_start|>system\n{system_prompt}<|im_end|>\n\
         <|im_start|>user\n{user_block}<|im_end|>\n\
         <|im_start|>assistant\n<think>\n\n</think>\n\n"
    )
}

/// Removes any residual Qwen3 `<think>` blocks, echoed delimiter tags, code fences,
/// and chatty assistant prefaces.
pub fn strip_think_blocks(raw: &str) -> String {
    let mut out = raw.to_string();
    while let (Some(s), Some(e)) = (out.find("<think>"), out.find("</think>")) {
        if e > s {
            out.replace_range(s..e + "</think>".len(), "");
        } else {
            break;
        }
    }
    if let Some(s) = out.find("<think>") {
        out.truncate(s);
    }
    let out = out
        .replace("</think>", "")
        .replace("<transcript>", "")
        .replace("</transcript>", "")
        .replace("<selected_text>", "")
        .replace("</selected_text>", "");
    collapse_cjk_spaces(&strip_chatty_wrapper(out.trim()))
}

/// Removes stray ASCII spaces between two adjacent CJK characters (e.g. `会报 编译报错` -> `会报编译报错`),
/// while preserving spaces around Latin words, numbers, and commands (`cargo clippy`, `把 VoxDock 的`).
fn collapse_cjk_spaces(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ' ' && i > 0 && i + 1 < chars.len() && is_cjk(chars[i - 1]) && is_cjk(chars[i + 1]) {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn strip_chatty_wrapper(input: &str) -> String {
    let mut s = input.trim();
    if let Some(rest) = s.strip_prefix("```")
        && let Some(end) = rest.rfind("```")
    {
        let inner = &rest[..end];
        s = inner
            .find('\n')
            .map(|i| inner[i + 1..].trim())
            .unwrap_or_else(|| inner.trim());
    }
    for prefix in [
        "校对结果：",
        "校对结果:",
        "润色结果：",
        "润色结果:",
        "修改后的文本：",
        "修改后的文本:",
        "修改后：",
        "修改后:",
        "输出：",
        "输出:",
        "Revised text:",
        "Polished text:",
        "Output:",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim();
            break;
        }
    }
    s.to_string()
}

/// Validates LLM output against hallucination, chatbot hijacking, over-compression/truncation,
/// and unintended language switching in `Dictate` mode; falls back safely to the raw ASR text.
pub fn finalize_llm_output(req: &PolishRequest, raw_decoded: &str) -> (String, bool) {
    let cleaned = strip_think_blocks(raw_decoded);
    let raw_baseline = req.raw_text.trim().to_string();
    if cleaned.is_empty() {
        return (raw_baseline, true);
    }

    if resolve_intent(req) == EffectiveIntent::Dictate
        && looks_hallucinated(
            &raw_baseline,
            &cleaned,
            req.options.self_correction,
            req.options.remove_fillers,
        )
    {
        tracing::warn!(
            "local LLM output drifted, over-compressed, or acted as chatbot; falling back to raw ASR text"
        );
        return (raw_baseline, true);
    }

    (cleaned, false)
}

fn looks_hallucinated(raw: &str, out: &str, self_correction: bool, remove_fillers: bool) -> bool {
    let raw_units = count_text_units(raw);
    let out_units = count_text_units(out);
    if raw_units == 0 || out_units == 0 {
        return out_units == 0;
    }

    let lower_out = out.to_ascii_lowercase();
    let lower_raw = raw.to_ascii_lowercase();
    for marker in [
        "作为一个ai", "作为ai", "抱歉，我无法", "抱歉,我无法", "当然可以",
        "好的，我来", "好的，以下是", "as an ai", "i'm sorry, i", "sure, here",
        "here is the", "i can help you",
    ] {
        if lower_out.contains(marker) && !lower_raw.contains(marker) {
            return true;
        }
    }

    if out_units > raw_units.saturating_mul(2) + 10 {
        return true;
    }

    let effective_raw_units = if remove_fillers {
        let mut stripped = raw.to_string();
        for f in [
            "嗯那个就是说", "呃怎么说呢", "嗯那个", "呃那个", "就是说",
            "然后那个", "那个啥", "那个", "嗯", "呃",
        ] {
            stripped = stripped.replace(f, "");
        }
        count_text_units(&stripped).max(1)
    } else {
        raw_units.max(1)
    };
    let has_correction = self_correction
        && [
            "不对", "说错了", "口误", "重新说", "改成", "改到", "换成", "改用", "不是",
            "actually no", "scratch that", "i mean",
        ]
        .iter()
        .any(|m| lower_raw.contains(m));

    let new_ascii_bonus: usize = if !has_correction {
        let raw_ascii = extract_tokens(&lower_raw, false);
        extract_tokens(&lower_out, false)
            .iter()
            .filter(|t| t.chars().any(|c| c.is_ascii_alphabetic()) && !raw_ascii.contains(t))
            .map(|t| t.len().div_ceil(2))
            .sum()
    } else {
        0
    };
    let adjusted_out_units = out_units.saturating_add(new_ascii_bonus);
    let over_compressed = if has_correction {
        effective_raw_units >= 8 && out_units.saturating_mul(100) < effective_raw_units.saturating_mul(40)
    } else {
        (effective_raw_units >= 8 && adjusted_out_units.saturating_mul(100) < effective_raw_units.saturating_mul(72))
            || (effective_raw_units >= 4 && adjusted_out_units.saturating_mul(2) < effective_raw_units)
    };
    if over_compressed {
        return true;
    }

    // Preserve numeric tokens strictly and existing ASCII terms (sub-multiset / merged form)
    // unless self-correction is active, while permitting new alphabetic CS transliterations.
    if !has_correction {
        let raw_nums = extract_tokens(&lower_raw, true);
        if !raw_nums.is_empty() && raw_nums != extract_tokens(&lower_out, true) {
            return true;
        }
        let raw_ascii = extract_tokens(&lower_raw, false);
        if !raw_ascii.is_empty() && !preserves_ascii_tokens(&raw_ascii, &lower_out) {
            return true;
        }
    }

    let raw_cjk = count_cjk(raw);
    let out_cjk = count_cjk(out);
    raw_cjk >= 4 && out_cjk == 0
}

fn preserves_ascii_tokens(raw_ascii: &[String], lower_out: &str) -> bool {
    let mut remaining = extract_tokens(lower_out, false);
    let compact: String = lower_out.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    for tok in raw_ascii {
        if let Ok(idx) = remaining.binary_search(tok) {
            remaining.remove(idx);
        } else if !compact.contains(tok.as_str()) {
            return false;
        }
    }
    true
}

fn extract_tokens(text: &str, digits_only: bool) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        let keep = if digits_only {
            ch.is_ascii_digit() || (ch == '.' && !cur.is_empty())
        } else {
            ch.is_ascii_alphanumeric() || ch == '_' || (ch == '.' && !cur.is_empty())
        };
        if keep {
            cur.push(ch);
        } else if !cur.is_empty() {
            let trimmed = cur.trim_end_matches('.');
            if !trimmed.is_empty() {
                tokens.push(trimmed.to_string());
            }
            cur.clear();
        }
    }
    let trimmed = cur.trim_end_matches('.');
    if !trimmed.is_empty() {
        tokens.push(trimmed.to_string());
    }
    tokens.sort();
    tokens
}

fn is_cjk(c: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&c) || ('\u{3400}'..='\u{4DBF}').contains(&c)
}

fn count_cjk(text: &str) -> usize {
    text.chars().filter(|&c| is_cjk(c)).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::PolishOptions;

    fn make_req(raw: &str, workflow: VoiceWorkflowMode, selected: Option<&str>) -> PolishRequest {
        PolishRequest {
            model_id: "voxdock-polish-qwen3-0.6b".into(),
            raw_text: raw.into(),
            selected_text: selected.map(str::to_string),
            options: PolishOptions {
                workflow,
                ..PolishOptions::default()
            },
            hotwords: vec!["VoxDock".into()],
            app_context: None,
        }
    }

    #[test]
    fn prompt_wires_toggles_tones_and_hard_disables_qwen3_thinking() {
        let mut req = make_req("为什么外层还有透明边框？", VoiceWorkflowMode::EditSelection, None);
        req.options.tone = PolishTone::CodePrompt;
        req.options.remove_fillers = false;
        req.options.self_correction = false;
        req.options.auto_format = false;

        assert_eq!(resolve_intent(&req), EffectiveIntent::Dictate);
        let prompt = build_app_prompt(&req);
        assert!(prompt.contains("你是中文语音识别后处理助手。"));
        assert!(prompt.contains("不得改写、总结、扩写或补充信息"));
        assert!(prompt.contains("保留原有口语语气词"));
        assert!(prompt.contains("不做中途撤回裁剪"));
        assert!(prompt.contains("保持单段连贯文本"));
        assert!(prompt.contains("输出风格（编程指令）"));
        assert!(prompt.contains("<|im_start|>user\n为什么外层还有透明边框？<|im_end|>"));
        assert!(prompt.ends_with("<|im_start|>assistant\n<think>\n\n</think>\n\n"));

        let edit_req = make_req("翻译成更简洁的表达", VoiceWorkflowMode::EditSelection, Some("原句内容"));
        assert_eq!(resolve_intent(&edit_req), EffectiveIntent::EditSelection);
        let edit_prompt = build_app_prompt(&edit_req);
        assert!(edit_prompt.contains("原文：\n原句内容"));
        assert!(edit_prompt.contains("要求：\n翻译成更简洁的表达"));
        assert!(edit_prompt.ends_with("<|im_start|>assistant\n<think>\n\n</think>\n\n"));
    }

    #[test]
    fn prompt_reflects_all_five_polish_tones() {
        let default_req = make_req("测试文本", VoiceWorkflowMode::Dictate, None);
        assert!(build_app_prompt(&default_req).contains("你是中文语音识别后处理助手。"));

        let expected = [
            (PolishTone::Formal, "输出风格（正式公文）"),
            (PolishTone::Casual, "输出风格（自然聊天）"),
            (PolishTone::Structured, "输出风格（结构排版）"),
            (PolishTone::CodePrompt, "输出风格（编程指令）"),
        ];
        for (tone, marker) in expected {
            let mut req = make_req("测试文本", VoiceWorkflowMode::Dictate, None);
            req.options.tone = tone;
            let prompt = build_app_prompt(&req);
            assert!(prompt.contains(marker), "missing {marker} for {tone:?}");
        }
    }

    #[test]
    fn guardrail_rejects_chatbot_answers_over_compression_and_preserves_faithful_edits() {
        let req = make_req("嗯，帮我查一下今天天气怎么样？", VoiceWorkflowMode::Dictate, None);

        let (safe, fell_back) = finalize_llm_output(
            &req,
            "当然可以！作为一个AI，我无法获取实时天气，但你可以查看手机天气应用。",
        );
        assert!(fell_back);
        assert_eq!(safe, "嗯，帮我查一下今天天气怎么样？");

        let (_, fell_back_en) = finalize_llm_output(&req, "Help me check how the weather is today?");
        assert!(fell_back_en);

        let (clean, fell_back_ok) = finalize_llm_output(
            &req,
            "<think>remove filler</think>\n校对结果：帮我查一下今天天气怎么样？",
        );
        assert!(!fell_back_ok);
        assert_eq!(clean, "帮我查一下今天天气怎么样？");

        // Over-compression guardrail: if LLM summarizes away >35% of meaningful content, fall back.
        let long_req = make_req(
            "明天上午十点我们需要和后端团队一起评审音频流式识别的延迟指标和内存占用方案，顺便确认一下上线时间",
            VoiceWorkflowMode::Dictate,
            None,
        );
        let (safe_long, fell_back_short) = finalize_llm_output(&long_req, "明天十点开会评审方案。");
        assert!(fell_back_short);
        assert!(safe_long.contains("音频流式识别的延迟指标"));
    }

    #[test]
    fn guardrail_allows_cs_transliteration_while_blocking_hallucinations() {
        let docker = make_req("帮我把多克容器的端口从8080映射到3000", VoiceWorkflowMode::Dictate, None);
        let (out, fb) = finalize_llm_output(&docker, "帮我把 Docker 容器的端口从 8080 映射到 3000。");
        assert!(!fb && out == "帮我把 Docker 容器的端口从 8080 映射到 3000。");
        assert!(finalize_llm_output(&docker, "帮我把 Docker 容器的端口从 8443 映射到 3000。").1);

        let py = make_req("帮我用派森写个脚本把罗拉权重合并导出成GGUF", VoiceWorkflowMode::Dictate, None);
        let (py_out, py_fb) = finalize_llm_output(&py, "帮我用 Python 写个脚本把 LoRA 权重合并导出成 GGUF。");
        assert!(!py_fb && py_out == "帮我用 Python 写个脚本把 LoRA 权重合并导出成 GGUF。");
        assert!(finalize_llm_output(&py, "帮我用 Python 写个脚本把 LoRA 权重合并导出成 ONNX。").1);

        let ops = make_req("重启一下恩金克斯再看一下普罗米修斯的监控面板", VoiceWorkflowMode::Dictate, None);
        assert!(!finalize_llm_output(&ops, "重启一下 Nginx，再看一下 Prometheus 的监控面板。").1);
    }

    #[test]
    fn strips_unclosed_think_blocks_and_echoed_tags() {
        assert_eq!(strip_think_blocks("<think>still thinking without end"), "");
        assert_eq!(strip_think_blocks("<transcript>今天下午三点开会。</transcript>"), "今天下午三点开会。");
    }
}

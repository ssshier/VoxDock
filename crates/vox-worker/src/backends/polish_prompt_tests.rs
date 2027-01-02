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

    let ai = make_req("我们在本地用欧拉玛和迪普希克搭了个拉格知识库", VoiceWorkflowMode::Dictate, None);
    assert!(!finalize_llm_output(&ai, "我们在本地用 Ollama 和 DeepSeek 搭了个 RAG 知识库。").1);
    let mcp = make_req("用克劳德代码配合艾姆西皮工具查日志效率太高了", VoiceWorkflowMode::Dictate, None);
    assert!(!finalize_llm_output(&mcp, "用 Claude Code 配合 MCP 工具查日志效率太高了。").1);

    // Chinese numeral -> Arabic digit normalization (e.g. 沪深三百 -> 沪深300) is allowed, hallucinations blocked.
    let fin = make_req("今天沪深三百涨了+1.85%北向自金净流入挺明显", VoiceWorkflowMode::Dictate, None);
    assert!(!finalize_llm_output(&fin, "今天沪深300涨了 +1.85%，北向资金净流入挺明显。").1);
    assert!(finalize_llm_output(&fin, "今天沪深500涨了 +1.85%，北向资金净流入挺明显。").1);

    // Self-correction may drop digits from the retracted clause, but must still block fabricated numbers.
    let sc = make_req("今晚开黑玩赛博朋克2077不对改成英雄联盟", VoiceWorkflowMode::Dictate, None);
    let (sc_out, sc_fb) = finalize_llm_output(&sc, "今晚开黑玩英雄联盟。");
    assert!(!sc_fb && sc_out == "今晚开黑玩英雄联盟。");
    assert!(finalize_llm_output(&sc, "今晚开黑玩英雄联盟 9999。").1);
}

#[test]
fn strips_unclosed_think_blocks_and_echoed_tags() {
    assert_eq!(strip_think_blocks("<think>still thinking without end"), "");
    assert_eq!(strip_think_blocks("<transcript>今天下午三点开会。</transcript>"), "今天下午三点开会。");
}

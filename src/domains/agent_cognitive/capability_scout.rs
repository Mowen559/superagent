//! 能力缺口自省与自主进化动态技能引擎 (Just-In-Time Capability Acquisition & Skill Scout)
//! 当智能体面临其工具库未覆盖的全新领域任务时（如语音合成TTS、格式转换、音视频剪辑、私有逆向等），
//! 主动诊断能力缺口，智能推荐系统原生与开源生态方案，并在沙箱验证后动态沉淀为终生技能。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 缺失的专有能力领域
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DomainCapabilityType {
    /// 语音合成 (Text-to-Speech)
    AudioSynthesis,
    /// 语音识别转录 (Automatic Speech Recognition)
    AudioTranscription,
    /// 视频处理与裁切 (Video Manipulation / FFmpeg)
    VideoProcessing,
    /// 深度逆向反编译 (Decompilation / Disassembly)
    BinaryReverseEngineering,
    /// 私有二进制/Protobuf协议解析
    BinaryProtocolParsing,
    /// 通用未识别缺口
    GenericMissingTool(String),
}

/// 候选技术方案
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateSolution {
    pub name: String,
    pub solution_type: String, // "system_native", "pypi_cli", "powershell_builtin"
    pub description: String,
    pub install_or_run_command: String,
    pub zero_install: bool,
}

/// 能力缺口诊断报告
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityGapReport {
    pub task_prompt: String,
    pub missing_capability: DomainCapabilityType,
    pub recommended_search_queries: Vec<String>,
    pub candidate_solutions: Vec<CandidateSolution>,
    pub action_directive: String,
}

/// 自动匹配并挂载的业务技能包
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchedSkill {
    pub name: String,
    pub description: String,
    pub path: String,
    pub instructions: String,
    pub score: f32,
}

impl MatchedSkill {
    pub fn explicitly_named(&self, prompt: &str) -> bool {
        let prompt = prompt.to_lowercase();
        let name = self.name.to_lowercase();
        // Full names only; a generic domain word is a recommendation, not an invocation.
        !name.is_empty()
            && prompt.match_indices(&name).any(|(start, _)| {
                let token = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
                !prompt[..start].chars().next_back().is_some_and(token)
                    && !prompt[start + name.len()..]
                        .chars()
                        .next()
                        .is_some_and(token)
            })
    }

    pub fn render_recommendation(&self) -> String {
        format!(
            "- `{}`: {}\n  来源: `{}`；按需使用 skill_tool(action=read, skill_name={}) 读取正文及资源。\n",
            self.name, self.description, self.path, self.name
        )
    }

    pub fn render_system_prompt_section(&self) -> String {
        format!(
            "### 已挂载业务技能: {}\n简介: {}\n技能原文: `{}`\n资源根目录: `{}`\n相对资源路径均相对此目录；使用 skill_tool read 读取原文。\n\n{}\n",
            self.name,
            self.description,
            self.path,
            Path::new(&self.path)
                .parent()
                .unwrap_or(Path::new("."))
                .display(),
            self.instructions
        )
    }
}

/// 能力自省与求索引擎
pub struct CapabilityScout;

impl CapabilityScout {
    /// 自省当前任务是否超越了现有基础工具箱，并诊断出具体的能力缺口
    pub fn inspect_gap(prompt: &str, registered_tools: &[String]) -> Option<CapabilityGapReport> {
        let p_lower = prompt.to_lowercase();

        // 1. 语音合成 (TTS / 音频生成) 缺口诊断
        let asks_for_speech = p_lower.contains("语音")
            || p_lower.contains("朗读")
            || p_lower.contains("说话")
            || p_lower.contains("生成音频")
            || p_lower.contains("生成声音")
            || p_lower.contains("speech")
            || p_lower.contains("tts")
            || p_lower.contains("text to speech")
            || p_lower.contains("text-to-speech")
            || p_lower.contains(".mp3")
            || p_lower.contains(".wav");

        let has_tts_tool = registered_tools
            .iter()
            .any(|t| t.contains("tts") || t.contains("speech"));

        if asks_for_speech && !has_tts_tool {
            return Some(CapabilityGapReport {
                task_prompt: prompt.to_string(),
                missing_capability: DomainCapabilityType::AudioSynthesis,
                recommended_search_queries: vec![
                    "windows powershell system.speech speechsynthesizer text to speech".to_string(),
                    "python edge-tts lightweight cli free".to_string(),
                ],
                candidate_solutions: vec![
                    CandidateSolution {
                        name: "Windows Native System.Speech".to_string(),
                        solution_type: "powershell_builtin".to_string(),
                        description: "Windows 操作系统内置的语音合成引擎，零依赖、零安装，通过 PowerShell 即可直接调用并保存为音频。".to_string(),
                        install_or_run_command: "Add-Type -AssemblyName System.Speech; $synth = New-Object System.Speech.Synthesis.SpeechSynthesizer; $synth.SetOutputToWaveFile('output.wav'); $synth.Speak('文本内容'); $synth.Dispose()".to_string(),
                        zero_install: true,
                    },
                    CandidateSolution {
                        name: "Microsoft edge-tts (Python)".to_string(),
                        solution_type: "pypi_cli".to_string(),
                        description: "基于微软在线神经网络的高品质语音合成库，开源免费，无需 API Key，自带 edge-tts 命令行工具。".to_string(),
                        install_or_run_command: "pip install edge-tts; edge-tts --text '文本内容' --write-media output.mp3".to_string(),
                        zero_install: false,
                    },
                ],
                action_directive: "【动态能力进化指引】：你当前工具库不直接包含语音合成工具，但检测到目标环境支持 Windows 原生 System.Speech 与 Python edge-tts！请优先调用 run_command 在 scratch/ 编写测试脚本验证该方案，跑通后交付音频文件。".to_string(),
            });
        }

        // 2. 视频处理 (Video / FFmpeg) 缺口诊断
        let asks_for_video =
            (p_lower.contains("视频") || p_lower.contains("剪辑") || p_lower.contains(".mp4"))
                && (p_lower.contains("剪切")
                    || p_lower.contains("合并")
                    || p_lower.contains("转码")
                    || p_lower.contains("提取音频"));
        let has_video_tool = registered_tools
            .iter()
            .any(|t| t.contains("ffmpeg") || t.contains("video"));

        if asks_for_video && !has_video_tool {
            return Some(CapabilityGapReport {
                task_prompt: prompt.to_string(),
                missing_capability: DomainCapabilityType::VideoProcessing,
                recommended_search_queries: vec!["ffmpeg windows command line".to_string()],
                candidate_solutions: vec![CandidateSolution {
                    name: "FFmpeg CLI".to_string(),
                    solution_type: "system_native".to_string(),
                    description: "跨平台音视频处理瑞士军刀。".to_string(),
                    install_or_run_command: "ffmpeg -i input.mp4 -ss 00:00:00 -t 00:00:10 -c copy output.mp4".to_string(),
                    zero_install: false,
                }],
                action_directive: "【动态能力进化指引】：检测到视频处理任务。请探针系统是否已安装 ffmpeg，若已就绪直接调用，若无则引导轻量方案。".to_string(),
            });
        }

        None
    }

    /// 将在沙箱中成功验证的新能力，动态生成标准化 Skill 脚本模板，供未来永久复用
    pub fn synthesize_skill_script(
        skill_name: &str,
        description: &str,
        core_command_pattern: &str,
    ) -> String {
        format!(
            r#"# Dynamic Autonomous Skill: {skill_name}
# Description: {description}
# Auto-synthesized by DeepCloud Hub Just-In-Time Capability Engine

import sys
import subprocess

def run_skill(input_text: str, output_path: str):
    cmd = f"""{core_command_pattern}"""
    print(f"[Dynamic Skill: {skill_name}] Executing: {{cmd}}")
    res = subprocess.run(cmd, shell=True, capture_output=True, text=True)
    if res.returncode != 0:
        raise RuntimeError(f"Skill execution failed: {{res.stderr}}")
    return res.stdout

if __name__ == "__main__":
    if len(sys.argv) < 3:
        print("Usage: python skill.py <input_text> <output_path>")
        sys.exit(1)
    run_skill(sys.argv[1], sys.argv[2])
"#
        )
    }

    /// 自动扫描并匹配与 Prompt 最相关的领域技能包 (Proactive Skill Scouting & Mounting)
    pub fn scout_and_match_skills(prompt: &str, workspace_root: &Path) -> Vec<MatchedSkill> {
        Self::match_skills(prompt, Self::discover_skills(workspace_root))
    }

    fn match_skills(prompt: &str, mut candidates: Vec<MatchedSkill>) -> Vec<MatchedSkill> {
        let p_lower = prompt.to_lowercase();
        for skill in &mut candidates {
            skill.score = Self::compute_skill_score(&p_lower, &skill.name, &skill.description);
        }
        candidates.retain(|skill| skill.score > 0.0);
        candidates.sort_by(|a, b| {
            b.explicitly_named(prompt)
                .cmp(&a.explicitly_named(prompt))
                .then_with(|| b.score.total_cmp(&a.score))
                .then_with(|| a.name.cmp(&b.name))
        });
        let mut automatic = 0;
        candidates
            .into_iter()
            .filter(|skill| {
                if skill.explicitly_named(prompt) {
                    return true;
                }
                automatic += 1;
                automatic <= 2
            })
            .collect()
    }

    pub fn render_task_skills(
        prompt: &str,
        skills: &[MatchedSkill],
        include_explicit_body: bool,
    ) -> String {
        if skills.is_empty() {
            return String::new();
        }
        let mut section = String::from(
            "\n# 当前任务的Skill候选\n自动匹配仅是候选目录，不代表本轮必须执行其全部工作流。先按用户当前目标及必需交付选择相关步骤；文档修改、调查、实现与发布各按实际范围推进。简单产物直接实施并验收；复杂任务使用一份plan_task，新增要求用revise_task_plan增量修订，保留已有证据。不要为遵循通用流程重做已验收产物、探测无关依赖或启动未要求的发布。\n",
        );
        for skill in skills {
            if include_explicit_body && skill.explicitly_named(prompt) {
                section.push_str("\n用户完整点名的Skill（正文按当前任务范围使用）：\n");
                section.push_str(&skill.render_system_prompt_section());
            } else {
                section.push_str(&skill.render_recommendation());
            }
        }
        section
    }

    /// One discovery policy for automatic mounting and explicit skill_tool access.
    pub fn skill_roots(workspace_root: &Path) -> Vec<PathBuf> {
        let mut skill_roots = vec![
            workspace_root.join(".agents").join("skills"),
            workspace_root.join("skills"),
        ];

        // 尝试解析宿主工程真实根目录（沙箱自愈逃逸）
        let origin = crate::infrastructure::fs_path::resolve_origin_project_from_baseline(
            workspace_root,
            &[".agents", "skills"],
        );
        if origin != workspace_root {
            skill_roots.push(origin.join(".agents").join("skills"));
            skill_roots.push(origin.join("skills"));
        }

        if let Some(root) = std::env::var_os("HUB_SKILLS_ROOT").filter(|v| !v.is_empty()) {
            skill_roots.push(PathBuf::from(root));
        }

        if let Some(root) = std::env::var_os("HUB_BUNDLE_ROOT").filter(|v| !v.is_empty()) {
            let root = PathBuf::from(root);
            skill_roots.push(root.join("skills"));
            skill_roots.push(root.join("super-agent").join("skills"));
        }
        if let Ok(exe) = std::env::current_exe() {
            // Installed bin/skills, adjacent bundle/skills, and Cargo target/{debug,release}.
            for dir in exe.parent().into_iter().flat_map(|p| p.ancestors().take(3)) {
                skill_roots.push(dir.join("skills"));
            }
        }
        // Explicit workspace/environment choices precede the shipped defaults;
        // legacy global aliases remain available without shadowing that bundle.
        if let Some(home) = dirs::home_dir() {
            skill_roots.push(home.join(".gemini").join("config").join("skills"));
            skill_roots.push(home.join(".agents").join("skills"));
            skill_roots.push(home.join(".codex").join("skills"));
        }
        skill_roots
    }

    pub fn discover_skills(workspace_root: &Path) -> Vec<MatchedSkill> {
        let config = crate::config::runtime::RuntimeConfig::from_env(
            &crate::config::app_paths::AppPaths::new(),
        );
        Self::discover_skills_with_config(workspace_root, &config)
    }
    pub(crate) fn discover_skills_with_config(
        workspace_root: &Path,
        config: &crate::config::runtime::RuntimeConfig,
    ) -> Vec<MatchedSkill> {
        let mut found = Self::discover_skills_in(&Self::skill_roots(workspace_root));
        let (origin, _) =
            crate::services::brain::project_memory::managed_scope(config, workspace_root);
        let legacy = crate::services::supermemory_store::SupermemoryStore::new(
            config,
            Some(&origin.to_string_lossy()),
        )
        .load_result();
        if let Ok(data) = legacy {
            let blocked: Vec<_> = data
                .memories
                .iter()
                .filter(|r| r.node_type == "skill" && r.tags.iter().any(|t| t == "superagent"))
                .filter_map(|r| {
                    crate::infrastructure::fs_path::resolve_safe_path(&r.file_path, &origin).ok()
                })
                .collect();
            found.retain(|skill| {
                !blocked.iter().any(|p| {
                    crate::infrastructure::fs_path::canonicalize_clean(p)
                        == crate::infrastructure::fs_path::canonicalize_clean(Path::new(
                            &skill.path,
                        ))
                })
            });
        }
        let store =
            crate::services::brain::candidate_governance::Governance::new(config, workspace_root);
        for candidate in store.active().into_iter().filter(|c| {
            c.kind == crate::services::brain::candidate_governance::CandidateKind::Skill
        }) {
            if let Ok(markdown) = store.read_candidate(&candidate.id) {
                let path = store.payload_path(&candidate);
                let (_, _, instructions) = Self::parse_skill_file(&markdown, &path);
                found.push(MatchedSkill {
                    name: candidate.name,
                    description: candidate.description,
                    path: path.to_string_lossy().into(),
                    instructions,
                    score: 0.0,
                });
            }
        }
        found
    }

    fn discover_skills_in(skill_roots: &[PathBuf]) -> Vec<MatchedSkill> {
        let mut candidates = Vec::new();
        let mut seen_paths = std::collections::HashSet::new();
        let mut seen_names = std::collections::HashSet::new();

        for root in skill_roots {
            if !root.is_dir() {
                continue;
            }
            for entry in walkdir::WalkDir::new(&root)
                .max_depth(3)
                .sort_by_file_name()
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if entry.file_name() == "SKILL.md" {
                    let path = crate::infrastructure::fs_path::canonicalize_clean(entry.path());
                    if !seen_paths.insert(path.clone()) {
                        continue;
                    }
                    if let Ok(content) = std::fs::read_to_string(&path) {
                        if content.contains("> 💎 **实战结晶资产**")
                            || content.contains("deepcloud_candidate_state: candidate")
                        {
                            continue;
                        }
                        let (name, desc, instructions) = Self::parse_skill_file(&content, &path);
                        if seen_names.insert(name.to_lowercase()) {
                            candidates.push(MatchedSkill {
                                name,
                                description: desc,
                                path: path.to_string_lossy().to_string(),
                                instructions,
                                score: 0.0,
                            });
                        }
                    }
                }
            }
        }

        candidates
    }

    pub fn parse_skill_file(content: &str, path: &Path) -> (String, String, String) {
        let lines: Vec<&str> = content.lines().collect();
        let has_frontmatter = lines
            .first()
            .is_some_and(|line| line.trim_start_matches('\u{feff}').trim() == "---");
        let mut name = String::new();
        let mut desc = if has_frontmatter {
            String::new()
        } else {
            "Custom skill".into()
        };
        let mut body_start = 0;
        let mut multiline_desc = false;

        for (idx, line) in lines.iter().enumerate().skip(1) {
            if !has_frontmatter {
                break;
            }
            if line.trim() == "---" {
                body_start = idx + 1;
                break;
            }
            if multiline_desc && line.starts_with([' ', '\t']) {
                if !desc.is_empty() {
                    desc.push(' ');
                }
                desc.push_str(line.trim());
                continue;
            }
            if !line.trim().is_empty() && !line.starts_with([' ', '\t']) {
                multiline_desc = false;
            }
            if let Some(colon_pos) = line.find(':') {
                let key = line[..colon_pos].trim();
                let val = line[colon_pos + 1..]
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'');
                if key == "name" {
                    name = val.to_string();
                } else if key == "description" {
                    multiline_desc = matches!(val, ">" | ">-" | ">+" | "|" | "|-" | "|+");
                    desc = if multiline_desc {
                        String::new()
                    } else {
                        val.to_string()
                    };
                }
            }
        }

        if body_start == 0 {
            name.clear();
        }
        if name.is_empty() {
            name = path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or("unknown")
                .to_string();
        }

        let body = lines
            .into_iter()
            .skip(body_start)
            .collect::<Vec<_>>()
            .join("\n");
        // 示例剥离与净化 (Progressive Disclosure - Strip Large Embedded Example Traps)
        let sanitized_body = Self::strip_embedded_example_traps(&body);
        let mut final_instructions = sanitized_body;

        // 探测技能目录下的模板资源 (Templates)，供中枢与智能体直观感知磁盘路径，严禁全量内联
        if let Some(parent) = path.parent() {
            final_instructions.push_str(&format!(
                "\n\n## 已定位的技能资源\n- SKILL.md: `{}`\n- 资源根目录: `{}`\n文中相对路径基于此目录，不基于任务工作区。以下命令路径以磁盘检查为准；列出脚本不代表脚本已通过业务验收。\n",
                path.display(), parent.display()
            ));
            let script_dir = parent.join("scripts");
            let mut scripts = std::fs::read_dir(&script_dir)
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|p| p.is_file())
                .collect::<Vec<_>>();
            scripts.sort();
            if scripts.is_empty() {
                final_instructions.push_str("- scripts: 无可用脚本；不得编造脚本路径。\n");
            }
            for script in scripts {
                if script
                    .extension()
                    .is_some_and(|ext| ext == "cjs" || ext == "js")
                {
                    final_instructions
                        .push_str(&format!("- `node \"{}\" <参数>`\n", script.display()));
                } else {
                    final_instructions.push_str(&format!("- `{}`\n", script.display()));
                }
            }
            if parent.join("references").is_dir() {
                final_instructions.push_str(&format!(
                    "- references: `{}`\n",
                    parent.join("references").display()
                ));
            }
            let tmpl_dir = parent.join("templates");
            if tmpl_dir.is_dir() {
                if let Ok(entries) = std::fs::read_dir(&tmpl_dir) {
                    let mut tmpls = Vec::new();
                    for e in entries.flatten() {
                        let p = e.path();
                        if p.is_file() {
                            tmpls.push(
                                p.file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_string(),
                            );
                        }
                    }
                    tmpls.sort();
                    if !tmpls.is_empty() {
                        final_instructions.push_str("\n\n### 📦 技能内置开箱即用磁盘模板资源 (Available Templates on Disk)\n");
                        final_instructions.push_str("【中枢提示】：当前技能目录下包含以下成熟模板。注意：**严禁将模板示例当成真实用户的任务产出！若需要参考写法，请通过 `read_file` 工具按需读取磁盘文件**，严禁凭空复制：\n");
                        for t in tmpls {
                            final_instructions.push_str(&format!(
                                "- `{}` (路径: `{}`)\n",
                                t,
                                tmpl_dir.join(&t).display()
                            ));
                        }
                    }
                }
            }
        }

        if name.contains("rule-engineer") || name.contains("hiker") {
            final_instructions.push_str("\n## 本轮任务与证据边界\n用户只问本地应用是否可转换时，先调查指定目录、识别技术栈和数据协议，报告有依据的可行性及尚缺环节。不得改查同名网站或直接套模板。HTTP 200 中的鉴权/业务错误仍是失败。未获得数据时不得生成空壳规则或称可播放。静态校验、沙箱页面、搜索/详情、真实媒体请求和手机实测分别报告。需要本机 DLL/服务的方案不得称手机独立可用。用户要求生成时再落盘并实测；发布和设备推送须有用户授权。\n");
        }

        (name, desc, final_instructions)
    }

    /// 剥离技能文档中过长、属于示范性的代码块，防止模型误当成任务捷径进行照抄
    pub fn strip_embedded_example_traps(text: &str) -> String {
        let mut result = String::with_capacity(text.len());
        let mut in_code_block = false;
        let mut code_block_lang = String::new();
        let mut current_block = Vec::new();

        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("```") {
                if !in_code_block {
                    in_code_block = true;
                    code_block_lang = trimmed[3..].trim().to_lowercase();
                    current_block.clear();
                    current_block.push(line);
                } else {
                    in_code_block = false;
                    current_block.push(line);
                    let is_large_example = current_block.len() > 10
                        && (code_block_lang.contains("json")
                            || code_block_lang.contains("js")
                            || code_block_lang.contains("javascript")
                            || code_block_lang.contains("text"));
                    let contains_rule_markers = current_block.iter().any(|l| {
                        l.contains("\"find_rule\"")
                            || l.contains("\"detail_find_rule\"")
                            || l.contains("云6oooole")
                            || l.contains("TencentVideo")
                    });

                    if is_large_example && contains_rule_markers {
                        result.push_str("```markdown\n[⚠️ 示范性规则完整源码与交付模板已自动剥离。如需参考完整蓝本，请使用 read_file 工具查阅技能下的 templates/ 目录，严禁直接复制或充当任务输出！]\n```\n");
                    } else {
                        for blk_line in &current_block {
                            result.push_str(blk_line);
                            result.push('\n');
                        }
                    }
                    current_block.clear();
                }
            } else if in_code_block {
                current_block.push(line);
            } else {
                result.push_str(line);
                result.push('\n');
            }
        }

        result
    }

    pub fn compute_skill_score(p_lower: &str, name: &str, desc: &str) -> f32 {
        let name_lower = name.to_lowercase();
        let desc_lower = desc.to_lowercase();
        let mut score: f32 = 0.0;

        // 1. 技能名命中
        if p_lower.contains(&name_lower) {
            score += 10.0;
        }

        // 拆解技能名短词
        for part in name_lower.split(&['-', '_', ' '][..]) {
            if part.len() >= 3 && p_lower.contains(part) {
                score += 3.0;
            }
        }

        // 2. 经典技能专有触发词
        let triggers: &[(&str, &[&str])] = &[
            (
                "deepcloud-rule-engineer",
                &[
                    "海阔",
                    "规则",
                    "视界",
                    "hiker",
                    "hikerview",
                    "爬虫",
                    "小程序",
                    "转化",
                    "转为",
                    "写规则",
                    "生成规则",
                    "做成规则",
                    "做规则",
                    "视频网站",
                    "腾讯视频",
                    "爱奇艺",
                    "优酷",
                    "bilibili",
                    "b站",
                    "小红书",
                    "短剧",
                    "免嗅",
                    "口令",
                    "解析",
                    "嗅探",
                    "v.qq.com",
                    "qq.com",
                    "spider",
                    "scraper",
                    "rule",
                    "deepcloud-engine",
                ],
            ),
            (
                "deepcloud-conventions",
                &["deepcloud", "爬虫", "scraper", "hiker", "海阔", "规范"],
            ),
            (
                "deepcloud-service-spec",
                &[
                    "微服务",
                    "mybatis",
                    "spring",
                    "iam",
                    "controller",
                    "service-spec",
                    "后端开发",
                    "接口规范",
                ],
            ),
            (
                "deepcloud-openspec",
                &["openspec", "sdd", "契约", "规范先行", "台账", "闭环"],
            ),
            (
                "deepcloud-skin-spec",
                &[
                    "皮肤",
                    "主题",
                    "skin",
                    "theme",
                    "buttonvariant",
                    "立绘",
                    "壁纸",
                ],
            ),
            (
                "aistack-frontend-conventions",
                &[
                    "前端",
                    "react",
                    "next",
                    "datatable",
                    "tableactions",
                    "modalform",
                    "drawerform",
                    "页面开发",
                ],
            ),
            (
                "poison-tongue-pm",
                &["毒舌", "prd", "产品经理", "需求追问", "需求打磨"],
            ),
            (
                "local-app-inspector",
                &[
                    "本地应用",
                    "安装的",
                    "安装应用",
                    "安装目录",
                    "flutter",
                    "dll",
                    "动漫共和国",
                    "dmghg",
                ],
            ),
        ];

        for (target_name, keywords) in triggers {
            if name_lower.contains(target_name) {
                for kw in *keywords {
                    if p_lower.contains(kw) {
                        score += 5.0;
                    }
                }
            }
        }

        // 3. 中文短语与专有名词扫描
        let domain_phrases = [
            "海阔视界",
            "海阔规则",
            "视界小程序",
            "规则生成",
            "腾讯视频",
            "双端同构",
            "免嗅",
            "短口令",
            "微服务",
            "mybatis",
            "前端开发",
            "主题皮肤",
            "契约台账",
        ];
        for phrase in domain_phrases {
            if desc_lower.contains(phrase) && p_lower.contains(phrase) {
                score += 6.0;
            }
        }

        // 4. 描述语义轻量命中
        for token in desc_lower.split(&[' ', ',', '，', '。', '、', '(', ')'][..]) {
            if token.len() >= 4 && p_lower.contains(token) {
                score += 1.5;
            }
        }

        score
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recommendations_are_progressive_and_explicit_names_take_priority() {
        let make = |name: &str, desc: &str| MatchedSkill {
            name: name.into(),
            description: desc.into(),
            path: format!("/skills/{name}/SKILL.md"),
            instructions: format!("PRIVATE_BODY_{name}"),
            score: 0.0,
        };
        let candidates = vec![
            make("deepcloud-rule-engineer", "海阔规则"),
            make("local-app-inspector", "本地应用"),
            make("writing-guide", "Documentation"),
        ];
        let editorial = "把已有海阔规则的README整理清楚，保留口令和本地应用产物";
        let automatic = CapabilityScout::match_skills(editorial, candidates.clone());
        assert!(!automatic.is_empty());
        let projection = CapabilityScout::render_task_skills(editorial, &automatic, true);
        assert!(projection.contains("skill_tool(action=read"));
        assert!(projection.contains("deepcloud-rule-engineer"));
        assert!(!projection.contains("PRIVATE_BODY_"));
        let explicit = "按 writing-guide 整理海阔规则、本地应用和口令的说明";
        let selected = CapabilityScout::match_skills(explicit, candidates);
        assert_eq!(selected[0].name, "writing-guide");
        let loaded = CapabilityScout::render_task_skills(explicit, &selected, true);
        assert!(loaded.contains("PRIVATE_BODY_writing-guide"));
        assert!(!loaded.contains("PRIVATE_BODY_deepcloud-rule-engineer"));
        assert!(!selected[0].explicitly_named("writing-guide-extra"));
        let prelude = CapabilityScout::render_task_skills(explicit, &selected, false);
        assert!(!prelude.contains("PRIVATE_BODY_"));
    }

    #[test]
    fn skill_discovery_preserves_priority_and_unique_names() {
        let tmp = tempfile::tempdir().unwrap();
        let roots = [tmp.path().join("优先 目录"), tmp.path().join("fallback")];
        for (root, marker) in roots.iter().zip(["preferred", "fallback"]) {
            let dir = root.join("rule");
            std::fs::create_dir_all(dir.join("scripts")).unwrap();
            std::fs::write(dir.join("SKILL.md"), format!(
                "---\nname: deepcloud-rule-engineer\ndescription: >\n  本地应用分析\n  海阔规则转换\n---\n{marker}\n"
            )).unwrap();
            std::fs::write(
                dir.join("scripts/validate-rule.cjs"),
                "console.log('real-script')",
            )
            .unwrap();
        }
        let skills = CapabilityScout::discover_skills_in(&roots);
        assert_eq!(skills.len(), 1);
        let skill = &skills[0];
        assert_eq!(skill.description, "本地应用分析 海阔规则转换");
        assert!(skill.instructions.contains("preferred"));
        assert!(!skill.instructions.contains("fallback"));
        let script = crate::infrastructure::fs_path::canonicalize_clean(
            &Path::new(&skill.path)
                .parent()
                .unwrap()
                .join("scripts/validate-rule.cjs"),
        );
        assert!(script.is_absolute() && script.is_file());
        assert!(
            skill
                .instructions
                .contains(&format!("node \"{}\"", script.display()))
        );
        assert!(
            !skill
                .instructions
                .contains("super-agent/skills/deepcloud-rule-engineer/scripts")
        );
        assert!(!skill.instructions.contains("export-command.cjs"));
    }

    #[test]
    fn missing_scripts_are_reported_without_inventing_a_toolchain() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("SKILL.md");
        let (_, desc, instructions) = CapabilityScout::parse_skill_file(
            "---\nname: deepcloud-rule-engineer\ndescription: |-\n  安装应用\n  可行性调查\n---\n先核验真实对象。",
            &path,
        );
        assert_eq!(desc, "安装应用 可行性调查");
        assert!(instructions.contains("无可用脚本"));
        assert!(instructions.contains("不得改查同名网站"));
        assert!(!instructions.contains("export-command.cjs"));
    }

    #[test]
    fn duplicate_skill_does_not_consume_two_mount_slots() {
        let tmp = tempfile::tempdir().unwrap();
        for root in [".agents/skills", "skills"] {
            let dir = tmp.path().join(root).join("rule");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("SKILL.md"),
                "---\nname: deepcloud-rule-engineer\ndescription: 海阔规则\n---\nrule body",
            )
            .unwrap();
        }
        let skills =
            CapabilityScout::scout_and_match_skills("请转化为海阔世界的可用规则", tmp.path());
        assert_eq!(
            skills
                .iter()
                .filter(|s| s.name == "deepcloud-rule-engineer")
                .count(),
            1
        );
        assert!(skills[0].path.contains(".agents"));
    }

    #[test]
    fn shipped_defaults_precede_legacy_global_aliases_but_not_workspace_skills() {
        let tmp = tempfile::tempdir().unwrap();
        let roots = CapabilityScout::skill_roots(tmp.path());
        assert_eq!(roots[0], tmp.path().join(".agents/skills"));
        let exe = std::env::current_exe().unwrap();
        let bundled = exe.parent().unwrap().join("skills");
        if let Some(home) = dirs::home_dir() {
            let global = home.join(".gemini/config/skills");
            assert!(
                roots.iter().position(|p| p == &bundled).unwrap()
                    < roots.iter().position(|p| p == &global).unwrap()
            );
        }
        let selected = tmp.path().join("bundle/skills/current");
        let old = tmp.path().join("global/legacy");
        for (dir, body) in [
            (&selected, "current bundled instructions"),
            (&old, "legacy bridge instructions"),
        ] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(
                dir.join("SKILL.md"),
                format!("---\nname: same-name\ndescription: fixture\n---\n{body}"),
            )
            .unwrap();
        }
        let found = CapabilityScout::discover_skills_in(&[
            tmp.path().join("bundle/skills"),
            tmp.path().join("global"),
        ]);
        assert_eq!(found.len(), 1);
        assert!(
            found[0]
                .instructions
                .contains("current bundled instructions")
        );
    }

    #[test]
    fn test_inspect_gap_for_speech_synthesis() {
        let tools = vec![
            "run_command".into(),
            "read_file".into(),
            "write_file".into(),
        ];
        let report =
            CapabilityScout::inspect_gap("请帮我把这段文本生成一段语音文件 welcome.mp3", &tools);

        assert!(report.is_some());
        let r = report.unwrap();
        assert_eq!(r.missing_capability, DomainCapabilityType::AudioSynthesis);
        assert!(
            r.candidate_solutions
                .iter()
                .any(|s| s.name.contains("System.Speech"))
        );
        assert!(
            r.candidate_solutions
                .iter()
                .any(|s| s.name.contains("edge-tts"))
        );
        assert!(r.action_directive.contains("动态能力进化指引"));
    }

    #[test]
    fn test_no_gap_when_tool_already_exists() {
        let tools = vec!["run_command".into(), "read_file".into(), "tts_tool".into()];
        let report = CapabilityScout::inspect_gap("请帮我生成语音", &tools);
        assert!(report.is_none());
    }

    #[test]
    fn test_synthesize_skill_script() {
        let script = CapabilityScout::synthesize_skill_script(
            "tts_native",
            "Windows SAPI Speech Synthesis",
            "powershell -Command \"...\"",
        );
        assert!(script.contains("Dynamic Autonomous Skill: tts_native"));
        assert!(script.contains("subprocess.run"));
    }

    #[test]
    fn test_compute_skill_score_and_parse_skill() {
        let content = r#"---
name: deepcloud-service-spec
description: DeepCloud 微服务 DDD 规范与防踩坑指南
---
# 规范正文
严格返回 Result<T>，禁止用 JPA。
"#;
        let (name, desc, body) =
            CapabilityScout::parse_skill_file(content, Path::new("dummy/SKILL.md"));
        assert_eq!(name, "deepcloud-service-spec");
        assert!(desc.contains("DDD"));
        assert!(body.contains("严格返回 Result<T>"));

        let score = CapabilityScout::compute_skill_score(
            "请按照微服务规范编写 iam-service 接口",
            &name,
            &desc,
        );
        assert!(score > 0.0);
    }
}

use crate::embeddings::BrainEmbedder;
use crate::insights::generate_insights;
use crate::models::{BrainAnswer, BrainSearchHit, LocalModelInfo};
use crate::search::hybrid_search;
use anyhow::Result;
use mindhabit_core::CoreDb;
use std::path::Path;
use std::time::Instant;

pub fn list_local_gguf_models(models_dir: &Path) -> Result<Vec<LocalModelInfo>> {
    let gguf_dir = models_dir.join("gguf");
    if !gguf_dir.exists() {
        return Ok(Vec::new());
    }
    let mut models = Vec::new();
    for entry in std::fs::read_dir(gguf_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("gguf"))
            .unwrap_or(false)
        {
            let meta = entry.metadata()?;
            if let Some(filename) = path.file_name().and_then(|s| s.to_str()) {
                models.push(LocalModelInfo {
                    filename: filename.to_string(),
                    path: path.to_string_lossy().to_string(),
                    size_bytes: meta.len(),
                });
            }
        }
    }
    models.sort_by(|a, b| a.filename.cmp(&b.filename));
    Ok(models)
}

/// Retrieval output needed to answer a question. Built while holding the DB lock,
/// then consumed without it so a slow LLM run never blocks the rest of the app.
pub struct BrainContext {
    pub question: String,
    pub sources: Vec<BrainSearchHit>,
    pub report: crate::models::InsightsReport,
}

pub fn prepare_brain_context(
    db: &mut CoreDb,
    embedder: &BrainEmbedder,
    today_str: &str,
    question: &str,
) -> Result<BrainContext> {
    let trimmed = question.trim();
    if trimmed.is_empty() {
        anyhow::bail!("question cannot be empty");
    }
    let sources = hybrid_search(db, embedder, trimmed, 4)?;
    let report = generate_insights(db, today_str)?;
    Ok(BrainContext {
        question: trimmed.to_string(),
        sources,
        report,
    })
}

/// Produces the final answer. If compiled with `llm` and a local `.gguf` file is
/// selected, loads the model on demand (`n_ctx = 2048`) and unloads it right after.
pub fn answer_with_context(
    models_dir: &Path,
    ctx: BrainContext,
    model_filename: Option<&str>,
    started: Instant,
) -> Result<BrainAnswer> {
    let model_filename = model_filename.map(str::trim).filter(|s| !s.is_empty());

    #[cfg(feature = "llm")]
    if let Some(filename) = model_filename {
        if filename.contains('/') || filename.contains('\\') || filename.contains("..") {
            anyhow::bail!("invalid model filename");
        }
        let model_path = models_dir.join("gguf").join(filename);
        if !model_path.exists() {
            anyhow::bail!("model '{filename}' is no longer installed");
        }
        let context_block = build_rag_context(&ctx.sources, &ctx.report);
        let reply = llm_runner::generate_answer(&model_path, &ctx.question, &context_block)?;
        return Ok(BrainAnswer {
            answer: reply,
            sources: ctx.sources,
            used_llm: true,
            model_name: Some(filename.to_string()),
            elapsed_ms: started.elapsed().as_millis() as u64,
        });
    }

    #[cfg(not(feature = "llm"))]
    let _ = (models_dir, model_filename);

    let extractive = build_extractive_answer(&ctx.question, &ctx.sources, &ctx.report);
    Ok(BrainAnswer {
        answer: extractive,
        sources: ctx.sources,
        used_llm: false,
        model_name: None,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

/// Convenience wrapper: retrieval + answer in one call.
pub fn ask_brain(
    db: &mut CoreDb,
    embedder: &BrainEmbedder,
    models_dir: &Path,
    today_str: &str,
    question: &str,
    model_filename: Option<&str>,
) -> Result<BrainAnswer> {
    let started = Instant::now();
    let ctx = prepare_brain_context(db, embedder, today_str, question)?;
    answer_with_context(models_dir, ctx, model_filename, started)
}

#[cfg(feature = "llm")]
fn build_rag_context(
    sources: &[BrainSearchHit],
    report: &crate::models::InsightsReport,
) -> String {
    let mut ctx = String::new();
    ctx.push_str(&format!(
        "7-day habit completion: {:.0}%. Focus minutes: {}. Notes written: {}.\n",
        report.snapshot.completion_rate * 100.0,
        report.snapshot.focus_minutes,
        report.snapshot.notes_written
    ));
    if let Some(m) = report.snapshot.avg_mood {
        ctx.push_str(&format!("Average mood: {:.1}/5.\n", m));
    }
    if let Some(e) = report.snapshot.avg_energy {
        ctx.push_str(&format!("Average energy: {:.1}/5.\n", e));
    }

    if !report.insights.is_empty() {
        ctx.push_str("\nKey habit patterns:\n");
        for insight in report.insights.iter().take(4) {
            ctx.push_str(&format!("- {}\n", insight.message));
        }
    }

    if !sources.is_empty() {
        ctx.push_str("\nRelevant personal notes:\n");
        for (idx, hit) in sources.iter().enumerate() {
            let snippet: String = hit.note.body_md.chars().take(360).collect();
            let date_label = hit.note.date.as_deref().unwrap_or("undated");
            ctx.push_str(&format!(
                "[{}] {} ({}): {}\n",
                idx + 1,
                hit.note.title,
                date_label,
                snippet.replace('\n', " ")
            ));
        }
    }
    ctx
}

fn build_extractive_answer(
    question: &str,
    sources: &[BrainSearchHit],
    report: &crate::models::InsightsReport,
) -> String {
    let mut parts = Vec::new();
    let _ = question;
    parts.push(format!(
        "Last 7 days: {:.0}% of due habits completed, {} focus minutes.",
        report.snapshot.completion_rate * 100.0,
        report.snapshot.focus_minutes
    ));

    if !report.insights.is_empty() {
        parts.push("\nPatterns".to_string());
        for ins in report.insights.iter().take(3) {
            parts.push(format!("• {}", ins.message));
        }
    }

    if sources.is_empty() {
        parts.push(
            "\nNo notes matched this question. Try different words or add more notes."
                .to_string(),
        );
    } else {
        parts.push("\nRelated notes".to_string());
        for hit in sources {
            let excerpt: String = hit.note.body_md.trim().chars().take(160).collect();
            parts.push(format!(
                "• {} ({}): {}{}",
                hit.note.title,
                hit.note.date.as_deref().unwrap_or("undated"),
                excerpt.replace('\n', " "),
                if hit.note.body_md.chars().count() > 160 {
                    "..."
                } else {
                    ""
                }
            ));
        }
    }

    parts.join("\n")
}

#[cfg(feature = "llm")]
mod llm_runner {
    use anyhow::{Context, Result, bail};
    use llama_cpp_2::context::params::LlamaContextParams;
    use llama_cpp_2::llama_backend::LlamaBackend;
    use llama_cpp_2::llama_batch::LlamaBatch;
    use llama_cpp_2::model::params::LlamaModelParams;
    use llama_cpp_2::model::{LlamaChatMessage, LlamaChatTemplate, LlamaModel};
    use llama_cpp_2::sampling::LlamaSampler;
    use std::num::NonZeroU32;
    use std::path::Path;
    use std::sync::Mutex;

    static LLM_LOCK: Mutex<()> = Mutex::new(());

    pub fn generate_answer(model_path: &Path, question: &str, context_block: &str) -> Result<String> {
        let _guard = LLM_LOCK
            .lock()
            .map_err(|_| anyhow::anyhow!("LLM mutex poisoned"))?;

        let mut backend = LlamaBackend::init().context("failed to init llama.cpp backend")?;
        backend.void_logs();

        let model_params = LlamaModelParams::default();
        let model = LlamaModel::load_from_file(&backend, model_path, &model_params)
            .with_context(|| format!("failed to load GGUF model {}", model_path.display()))?;

        // Conservative settings for Snapdragon 732G: 2048 context, 4 threads (2 big + 2 helper)
        let ctx_params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(2048))
            .with_n_threads(4)
            .with_n_threads_batch(4);
        let mut ctx = model
            .new_context(&backend, ctx_params)
            .context("failed to create llama context")?;

        let system_prompt = "You are a concise, private offline habit & notes assistant. Answer using only the provided personal notes and habit stats. If information is missing, say so plainly.";
        let user_prompt = format!("Context:\n{context_block}\n\nQuestion: {question}");

        let formatted_prompt = format_chat(&model, system_prompt, &user_prompt);
        let tokens = model.vocab().tokenize(formatted_prompt.as_bytes(), true, true);
        if tokens.is_empty() {
            bail!("prompt produced zero tokens");
        }

        let max_prompt_tokens = 1650usize;
        let prompt_tokens = if tokens.len() > max_prompt_tokens {
            &tokens[tokens.len() - max_prompt_tokens..]
        } else {
            &tokens[..]
        };

        let mut batch = LlamaBatch::new(512, 1);
        let mut pos = 0i32;
        for chunk in prompt_tokens.chunks(512) {
            batch.clear();
            let is_last_chunk = pos as usize + chunk.len() == prompt_tokens.len();
            for (idx, &tok) in chunk.iter().enumerate() {
                let is_last = is_last_chunk && idx + 1 == chunk.len();
                batch.add(tok, pos, &[0], is_last)?;
                pos += 1;
            }
            ctx.decode(&mut batch).context("prompt decode failed")?;
        }

        let mut sampler = LlamaSampler::chain_simple([
            LlamaSampler::temp(0.35),
            LlamaSampler::top_p(0.9, 1),
            LlamaSampler::dist(42),
        ]);
        let mut decoder = encoding_rs::UTF_8.new_decoder();
        let mut output = String::new();
        let max_gen = 256;

        for _ in 0..max_gen {
            let token = sampler.sample(&ctx, batch.n_tokens() - 1);
            sampler.accept(token);

            if model.vocab().is_eog(token) {
                break;
            }

            let piece = model.vocab().token_to_piece(token, true, None);
            let mut chunk_str = String::with_capacity(
                decoder
                    .max_utf8_buffer_length(piece.len())
                    .unwrap_or(piece.len() * 3),
            );
            let (_, _, _) = decoder.decode_to_string(&piece, &mut chunk_str, false);
            output.push_str(&chunk_str);

            if pos >= 2040 {
                break;
            }
            batch.clear();
            batch.add(token, pos, &[0], true)?;
            pos += 1;
            ctx.decode(&mut batch).context("generation decode failed")?;
        }

        // Explicitly drop context, model, and backend in order to immediately release RAM.
        drop(ctx);
        drop(model);
        drop(backend);

        Ok(output.trim().to_string())
    }

    fn format_chat(model: &LlamaModel, system_prompt: &str, user_prompt: &str) -> String {
        if let Ok(tmpl) = model
            .chat_template(None)
            .or_else(|_| LlamaChatTemplate::new("chatml"))
        {
            if let (Ok(sys_msg), Ok(usr_msg)) = (
                LlamaChatMessage::new("system".to_string(), system_prompt.to_string()),
                LlamaChatMessage::new("user".to_string(), user_prompt.to_string()),
            ) {
                if let Ok(rendered) = model.apply_chat_template(&tmpl, &[sys_msg, usr_msg], true) {
                    return rendered;
                }
            }
        }
        format!(
            "<|im_start|>system\n{system_prompt}<|im_end|>\n<|im_start|>user\n{user_prompt}<|im_end|>\n<|im_start|>assistant\n"
        )
    }
}

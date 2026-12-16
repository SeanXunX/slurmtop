use anyhow::{Context, Result, ensure};
use std::time::Instant;

pub struct GpuDetail {
    pub job: String,
    pub sample: String,
    pub updated: Option<Instant>,
    pub error: Option<String>,
    pub refresh: bool,
}

impl GpuDetail {
    pub fn new(job: String) -> Self {
        Self {
            job,
            sample: String::new(),
            updated: None,
            error: None,
            refresh: true,
        }
    }

    pub fn finish(&mut self, result: Result<String>) {
        match result.and_then(|raw| format_sample(&raw)) {
            Ok(sample) => {
                self.sample = sample;
                self.updated = Some(Instant::now());
                self.error = None;
            }
            Err(error) => self.error = Some(format!("{error:#}")),
        }
    }
}

pub fn script(job: &str) -> Result<String> {
    // squeue can return an array element as job_task. Never interpolate arbitrary text.
    let numeric = |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    let valid = match job.split_once('_') {
        Some((base, task)) => numeric(base) && numeric(task),
        None => numeric(job),
    };
    ensure!(
        valid,
        "GPU inspection requires a numeric job or array task ID"
    );
    Ok(format!(
        "{}job={job}\n{}",
        include_str!("slurm-env.sh"),
        include_str!("gpu.sh")
    ))
}

fn format_sample(raw: &str) -> Result<String> {
    let (_, records) = raw
        .split_once("@dashboard:gpus\n")
        .context("Missing GPU data")?;
    if records.trim() == "No GPUs allocated" {
        return Ok(records.trim().into());
    }
    let mut cards = Vec::new();
    for row in records.lines().filter(|line| !line.trim().is_empty()) {
        let fields: Vec<_> = row.splitn(8, '\t').collect();
        let [node, device, model, util, used, total, temp, processes] = fields.as_slice() else {
            anyhow::bail!("Incomplete GPU record");
        };
        cards.push(format!("{node}  ·  GPU {device}  {model}  ·  {util} util  ·  {used} / {total}  ·  {temp}\n  {processes}"));
    }
    ensure!(!cards.is_empty(), "No GPU readings returned");
    cards.sort();
    Ok(cards.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numeric_job_and_task_ids_reach_the_shell() {
        assert!(script("42_3").unwrap().contains("\njob=42_3\n"));
        for invalid in ["", "1_", "2_[3-5]", "1_2_3", "1\necho hi", "$(id)"] {
            assert!(script(invalid).is_err());
        }
    }

    #[test]
    fn per_node_samples_and_failed_refresh() {
        let mut gpu = GpuDetail::new("42".into());
        gpu.finish(Ok("banner\n@dashboard:gpus\nb\t3\tH200\t97 %\t21 MiB\t80 MiB\t52 C\tpython (PID 42)\na\t3\tH200\t0 %\t0 MiB\t80 MiB\t38 C\tNo visible job processes\n".into()));
        assert!(gpu.sample.starts_with("a  ·  GPU 3"));
        assert!(gpu.sample.contains("97 % util"));
        gpu.finish(Ok("@dashboard:gpus\npartial".into()));
        assert!(gpu.error.is_some() && gpu.sample.contains("PID 42"));
    }
}

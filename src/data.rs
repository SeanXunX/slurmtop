use anyhow::{Context, Result, anyhow, ensure};
use std::collections::{HashMap, HashSet};

#[derive(Debug)]
pub struct Partition {
    pub name: String,
    pub state: String,
    pub nodes: String,
    pub cpu: (u64, u64),
    pub gpu: (u64, u64),
}
#[derive(Debug)]
pub struct Job {
    pub id: String,
    pub name: String,
    pub partition: String,
    pub state: String,
    pub elapsed: String,
    pub limit: String,
    pub location: String,
    pub estimated_start: Option<String>,
    pub directory: String,
}
#[derive(Default)]
pub struct Snapshot {
    pub identity: String,
    pub partitions: Vec<Partition>,
    pub jobs: Vec<Job>,
}

fn gpu(tres: &str) -> Result<u64> {
    let mut typed = 0;
    for entry in tres.split(',') {
        if let Some((key, value)) = entry.split_once('=') {
            if key == "gres/gpu" {
                return Ok(value.parse()?);
            }
            if key.starts_with("gres/gpu:") {
                typed += value.parse::<u64>()?;
            }
        }
    }
    Ok(typed)
}

pub fn parse(raw: &str) -> Result<Snapshot> {
    let (_, raw) = raw
        .split_once("@dashboard:identity\n")
        .context("Missing Slurm identity")?;
    let (identity, raw) = raw
        .split_once("\n@dashboard:partitions\n")
        .context("Missing partitions")?;
    let (partition_rows, raw) = raw
        .split_once("@dashboard:nodes\n")
        .context("Missing nodes")?;
    let (nodes, raw) = raw
        .split_once("@dashboard:jobs\n")
        .context("Missing jobs")?;
    let (jobs, _) = raw
        .split_once("@dashboard:end\n")
        .context("Incomplete refresh")?;
    let mut totals = HashMap::<&str, (u64, u64)>::new();
    let mut seen = HashSet::new();
    for line in nodes.lines().filter(|s| !s.trim().is_empty()) {
        let fields: HashMap<_, _> = line
            .split_whitespace()
            .filter_map(|s| s.split_once('='))
            .collect();
        let node = fields.get("NodeName").context("Missing node name")?;
        let capacity = gpu(fields.get("CfgTRES").context("Missing CfgTRES")?)?;
        let used = gpu(fields.get("AllocTRES").copied().unwrap_or(""))?;
        for name in fields.get("Partitions").unwrap_or(&"").split(',') {
            if seen.insert((node.to_string(), name)) {
                let t = totals.entry(name).or_default();
                t.0 += used;
                t.1 += capacity;
            }
        }
    }
    let mut partitions = Vec::new();
    for row in partition_rows.lines() {
        let fields: Vec<_> = row.trim().split('|').collect();
        ensure!(fields.len() == 4, "Unexpected sinfo row");
        let name = fields[0].trim_end_matches('*');
        let cpu: Vec<u64> = fields[3]
            .split('/')
            .map(str::parse)
            .collect::<Result<_, _>>()?;
        ensure!(cpu.len() == 4, "Unexpected CPU summary");
        let (nodes, _) = fields[2]
            .rsplit_once('/')
            .context("Unexpected node summary")?;
        partitions.push(Partition {
            name: name.into(),
            state: fields[1].into(),
            nodes: nodes.into(),
            cpu: (cpu[0], cpu[3]),
            gpu: totals.get(name).copied().unwrap_or_default(),
        });
    }
    let jobs = jobs
        .lines()
        .map(|row| {
            let fields: Vec<_> = row.splitn(9, '\x1f').collect();
            let [
                id,
                name,
                partition,
                state,
                elapsed,
                limit,
                location,
                start,
                directory,
            ] = fields.as_slice()
            else {
                return Err(anyhow!("Unexpected squeue row"));
            };
            Ok(Job {
                id: id.to_string(),
                name: name.to_string(),
                partition: partition.to_string(),
                state: state.to_string(),
                elapsed: elapsed.to_string(),
                limit: limit.to_string(),
                location: location.to_string(),
                estimated_start: match start.trim() {
                    "" | "N/A" | "Unknown" | "NONE" => None,
                    time if *state == "PENDING" => Some(time.to_owned()),
                    _ => None,
                },
                directory: directory.to_string(),
            })
        })
        .collect::<Result<_>>()?;
    Ok(Snapshot {
        identity: identity.into(),
        partitions,
        jobs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const RAW: &str = include_str!("../tests/fixtures/snapshot.txt");
    #[test]
    fn shared_nodes_and_typed_gpu_counts() {
        let data = parse(RAW).unwrap();
        assert_eq!(data.partitions[0].gpu, (2, 6));
        assert_eq!(data.partitions[1].gpu, (2, 4));
        assert_eq!(data.partitions[0].cpu, (4, 16));
        assert_eq!(data.jobs[0].id, "1_[2-4]");
    }
    #[test]
    fn empty_queue_and_interrupted_snapshot() {
        let prefix = RAW.split_once("@dashboard:jobs\n").unwrap().0;
        assert!(
            parse(&format!("{prefix}@dashboard:jobs\n@dashboard:end\n"))
                .unwrap()
                .jobs
                .is_empty()
        );
        assert!(parse(prefix).is_err());
    }
}

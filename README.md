# slurmtop

A read-only terminal dashboard for Slurm. See which partitions have idle resources, why your jobs are pending, and where your running jobs landed. Run it on a login node or keep the interface on your laptop and query the cluster through Tunnel Bridge or SSH. The interface is built with [Ratatui](https://github.com/ratatui/ratatui).

## Quick start

Install on macOS or Linux with a current stable Rust toolchain and Cargo.

```sh
cargo install --git https://github.com/SeanXunX/slurmtop --locked --bin slurmtop
```

On a login node, run:

```sh
slurmtop --local
```

### Tunnel Bridge

With Tunnel Bridge (`tb`) installed locally, keep the trusted VS Code Remote Tunnels window open. Find its host name and connect with:

```sh
tb list --json
slurmtop --tb my-tunnel
```

To use that tunnel whenever you run `slurmtop` on this machine, put the host name on a single line in `${XDG_CONFIG_HOME:-$HOME/.config}/slurmtop/tb-host`. If several windows share a host name, set `TB_WINDOW` to the window ID from `tb list --json`. The ID can change after a window reload.

Each refresh runs one non-interactive `tb` command. If the connection drops, slurmtop retries the same tunnel. After reconnecting VS Code, press **r** to refresh immediately. Explicit `--local`, `--tb`, and `--ssh` flags override the saved default.

### SSH

From your laptop, pass the same destination you normally give to SSH. For example, if you use `ssh my-cluster`, run:

```sh
slurmtop --ssh my-cluster
```

Only the machine displaying the dashboard needs the binary. The target login environment needs Bash and the Slurm commands `sinfo`, `scontrol`, and `squeue`, with permission to query partitions, nodes, and your jobs. On clusters using environment modules, make the Slurm tools available in your Bash login environment. SSH mode uses system OpenSSH in batch mode, so configure your key or agent and verify the host with `ssh my-cluster` first.

To use the same command on your laptop and login node, set your preferred SSH fallback once in your shell profile:

```sh
export SLURMTOP_HOST=my-cluster
slurmtop
```

With no flags or saved tunnel, slurmtop tries local Slurm first. If the commands are unavailable, it uses `SLURMTOP_HOST` (default `orion`). The earlier `slurm-dashboard` command is also available when installing with `--bin slurm-dashboard`.

## Reading the dashboard

| Panel | What it shows |
| --- | --- |
| Partitions | Allocated and total CPUs and GPUs. Node counts are allocated / idle / other. Partitions can share nodes, so summing rows can double-count capacity. |
| Pending | Your queued jobs, their pending reasons, and the scheduler’s estimated start in cluster time. Estimates can change. **No estimate** means Slurm has not supplied one. |
| Running & other | Your other active jobs, including jobs that are completing. Open a row for its full name, time limit, nodes or reason, and working directory. |

CPU and GPU percentages measure scheduler allocations. Job counts follow the records returned by `squeue --me`, including its grouped array display. The dashboard refreshes every 30 seconds. If a query fails, the last successful snapshot stays visible with a **STALE** indicator.

## Inspect a running job

Select a **RUNNING** job and press **Enter**. For each assigned NVIDIA device, the detail view shows the node, physical GPU number, model, utilization, memory usage, temperature, and visible job processes with PIDs and GPU memory. Press **r** to sample again or **c** to return. While the view is open, each successful dashboard refresh requests another sample.

On GPU jobs, each sample creates a short overlapping `srun` step within the existing allocation, one task per node. The probe needs Python 3 and `nvidia-smi` on the compute nodes. CPU-only jobs skip the step. If the cluster blocks overlapping steps or device mapping fails, the details show an error.

Utilization and memory totals describe the device at sampling time. The process list includes only PIDs whose Linux cgroup matches the job. If process information is restricted, a busy GPU can have an empty list.

## Controls

| Key | Action |
| --- | --- |
| ← / → or h / l | Switch panels. Tab and Shift-Tab also cycle through them. |
| ↑ / ↓ or k / j | Select a row or scroll through details. |
| Enter | Open details or return to the list. |
| c or Esc in details | Return to the selected row. |
| p | Pick a partition. Move with ↑ / ↓ or k / j, then press Enter. Choose **All partitions** to reset. |
| Space in Partitions | Filter jobs by the highlighted partition. Press again to clear it. |
| / | Search job working directories by substring. Enter applies the filter and Esc clears it. |
| r | Refresh immediately. |
| q or Ctrl-C | Quit. Use Ctrl-C while typing a search. |

For example, press **p** and pick a GPU partition, then press **/** and type part of a project directory. Both job lists show the intersection of those filters, and the partition table still shows cluster capacity.

## Development

```sh
git clone https://github.com/SeanXunX/slurmtop.git
cd slurmtop
cargo run --locked -- --ssh my-cluster
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Tests use a synthetic Slurm snapshot and Ratatui’s in-memory terminal backend. They run without cluster access.

## License

[MIT](LICENSE)

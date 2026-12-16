# The caller supplies a validated Slurm job ID and the same login setup as collect.sh.
job_info=$(scontrol show job "$job")
allocation=$(awk '/^[[:space:]]*AllocTRES=/{print $1; exit}' <<<"$job_info")
job_id=$(awk -F'[ =]+' '/^JobId=/{print $2; exit}' <<<"$job_info")
nodes=$(awk '/^[[:space:]]*NumNodes=/{split($1,a,"="); print a[2]; exit}' <<<"$job_info")
if ! grep -q '^[[:space:]]*JobState=RUNNING ' <<<"$job_info"; then
    echo 'Job is no longer running' >&2
    exit 1
fi
if [[ ! $job_id =~ ^[0-9]+$ || ! $nodes =~ ^[1-9][0-9]*$ || -z $allocation ]]; then
    echo 'Cannot verify the Slurm allocation' >&2
    exit 1
fi
printf '\n@dashboard:gpus\n'
if [[ $allocation != *gres/gpu=* && $allocation != *gres/gpu:* ]]; then
    echo 'No GPUs allocated'
    exit 0
fi
srun --jobid="$job_id" --overlap --immediate=5 --chdir=/tmp \
    --nodes="$nodes" --ntasks="$nodes" --ntasks-per-node=1 --cpus-per-task=1 \
    --input=all python3 -I - <<'SLURMTOP_PY'
"""Report only devices assigned to this Slurm step, one record per device."""
import os
import socket
import subprocess
import sys
import xml.etree.ElementTree as ET


def process_summary(gpu, job_id):
    processes = gpu.find("processes")
    if processes is None or (processes.text or "").strip() == "N/A":
        return "Process list unavailable"
    rows = []
    for process in processes.findall("process_info"):
        pid = process.findtext("pid", "")
        if not pid.isdigit():
            continue
        try:
            with open("/proc/{}/cgroup".format(pid)) as stream:
                groups = stream.read().splitlines()
        except OSError:
            continue
        if not any("job_" + job_id in group.split("/") for group in groups):
            continue
        name = os.path.basename(process.findtext("process_name") or "unknown")
        if name.startswith("python"):
            # Show the entry point only. Other arguments may contain credentials.
            try:
                with open("/proc/{}/cmdline".format(pid), "rb") as stream:
                    argv = stream.read(4096).decode(errors="replace").split("\0")
                if len(argv) > 1 and argv[1].endswith(".py"):
                    name += " " + os.path.basename(argv[1])
                elif len(argv) > 2 and argv[1] == "-m":
                    name += " -m " + argv[2]
            except OSError:
                pass
        memory = process.findtext("used_memory", "N/A")
        rows.append("{} (PID {}, {})".format(name, pid, memory))
    return " · ".join(rows) or "No visible job processes"


def main():
    assigned = os.getenv("SLURM_STEP_GPUS") or os.getenv("SLURM_JOB_GPUS", "")
    ids = assigned.split(",")
    if not all(device.isdigit() for device in ids):
        sys.exit("Cannot identify the GPU devices assigned to this step")
    result = subprocess.run(["nvidia-smi", "-q", "-x"], stdout=subprocess.PIPE, timeout=10)
    if result.returncode:
        sys.exit("nvidia-smi failed on " + socket.gethostname())
    devices = {g.findtext("minor_number"): g for g in ET.fromstring(result.stdout).findall("gpu")}
    for device in ids:
        gpu = devices.get(device)
        if gpu is None:
            sys.exit("Assigned GPU {} is unavailable on {}".format(device, socket.gethostname()))
        fields = [
            socket.gethostname().split(".")[0], device, gpu.findtext("product_name"),
            gpu.findtext("utilization/gpu_util"), gpu.findtext("fb_memory_usage/used"),
            gpu.findtext("fb_memory_usage/total"), gpu.findtext("temperature/gpu_temp"),
            process_summary(gpu, os.environ["SLURM_JOB_ID"]),
        ]
        print("\t".join(" ".join((value or "N/A").split()) for value in fields))


try:
    main()
except (OSError, subprocess.TimeoutExpired, ET.ParseError) as error:
    sys.exit("GPU query failed on {}: {}".format(socket.gethostname(), error))
SLURMTOP_PY

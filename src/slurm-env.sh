set -e
export LC_ALL=C SLURM_BITSTR_LEN=0
ready() { command -v sinfo >/dev/null && command -v squeue >/dev/null && command -v scontrol >/dev/null; }
if ! ready; then
    if type module >/dev/null 2>&1; then
        module load slurm/slurm/23.02.8 2>/dev/null || module load slurm 2>/dev/null || true
    fi
    ready || { echo 'Slurm commands unavailable in login environment' >&2; exit 78; }
fi

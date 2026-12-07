set -e
export LC_ALL=C SLURM_BITSTR_LEN=0
ready() { command -v sinfo >/dev/null && command -v squeue >/dev/null && command -v scontrol >/dev/null; }
if ! ready; then
    if type module >/dev/null 2>&1; then
        module load slurm/slurm/23.02.8 2>/dev/null || module load slurm 2>/dev/null || true
    fi
    ready || { echo 'Slurm commands unavailable in login environment' >&2; exit 78; }
fi
printf '\n@dashboard:identity\n%s@%s\n' "$(id -un)" "$(hostname -s)"
printf '@dashboard:partitions\n'
sinfo --summarize --noheader --format='%P|%a|%F|%C'
printf '@dashboard:nodes\n'
scontrol show nodes -o
printf '@dashboard:jobs\n'
SLURM_TIME_FORMAT='%Y-%m-%d %H:%M' squeue --me --noheader --format=$'%i\037%j\037%P\037%T\037%M\037%l\037%R\037%S\037%Z'
printf '@dashboard:end\n'

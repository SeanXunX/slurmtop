printf '\n@dashboard:identity\n%s@%s\n' "$(id -un)" "$(hostname -s)"
printf '@dashboard:partitions\n'
sinfo --summarize --noheader --format='%P|%a|%F|%C'
printf '@dashboard:nodes\n'
scontrol show nodes -o
printf '@dashboard:jobs\n'
SLURM_TIME_FORMAT='%Y-%m-%d %H:%M' squeue --me --noheader --format=$'%i\037%j\037%P\037%T\037%M\037%l\037%R\037%S\037%Z'
printf '@dashboard:end\n'

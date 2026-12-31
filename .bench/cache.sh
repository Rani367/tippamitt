#!/bin/zsh
# usage: cache.sh LABEL MAX_MEMORY FLAGS...   One run of cache.py with the model of the installed app, about 45 seconds.
cd "$(dirname "$0")"; A="$HOME/Library/Application Support/app.tippamitt.mac/models"; M=$(echo "$A"/bartowski__*Holo4*/*); D=$(echo "$A"/incoai__*/*); L=$1 MEM=$2; shift 2
exec ./arm.sh cache-$L 48911 ready "${TEST:-python3 cache.py 48911 local/agent $L 6 60 ${FIRST:-420}}" -- ./splash193 serve --model local/agent --model-dir "$M/Hcompany_Holo4-35B-A3B-IQ3_M.gguf" --mmproj "$M/mmproj-Hcompany_Holo4-35B-A3B-f16.gguf" --draft-model "$D" --offline --no-webui --port 48911 --max-memory $MEM --max-context 32K --max-image-pixels 1433600 --max-concurrent-requests 2 --max-cache-disk 0 --verify-rows all --activations bf16 "$@"

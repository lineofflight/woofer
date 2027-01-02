#!/bin/sh
# Fetch dictation's models, pinned by revision: the Core ML exports
# (FluidInference) of Parakeet Ultra, which hears every language, and
# Parakeet TDT v3, kept for its own tests and the speech round trips, which
# hear through it. The files are the ones crates/listen/src/models.rs
# pins, each encoder last, or pinned there before Ultra. `woofer models
# dictation --fetch` fetches Ultra, Smart Turn and Silero; the tests hear
# through v3 too.
# speech's models come with `woofer models speech --fetch`.
#   scripts/fetch-models.sh [directory]
set -eu
# Where woofer looks: the directory given, else its cache.
DEST="${1:-$HOME/Library/Caches/woofer}"
CM_REV=7dd20fe6b1797d35f5e3307e8b1732d9a178edfe
UR_REV=95eaa59a39d4394f047a4dc5cce480388a60d1b6
get() { # repo rev path outdir
  out="$4/$3"; mkdir -p "$(dirname "$out")"
  [ -s "$out" ] && { echo "have $3"; return; }
  curl -fL --retry 3 -sS -o "$out.part" "https://huggingface.co/$1/resolve/$2/$3" && mv "$out.part" "$out" && echo "got $3"
}
CM="$DEST/parakeet-tdt-0.6b-v3-coreml"
mlmodelc() { # name
  for p in analytics/coremldata.bin coremldata.bin metadata.json model.mil weights/weight.bin; do
    get FluidInference/parakeet-tdt-0.6b-v3-coreml $CM_REV "$1.mlmodelc/$p" "$CM"
  done
}
for m in Preprocessor Decoder JointDecision; do mlmodelc $m; done
get FluidInference/parakeet-tdt-0.6b-v3-coreml $CM_REV parakeet_v3_vocab.json "$CM"
mlmodelc Encoder
UR="$DEST/parakeet-ultra-coreml"
get FluidInference/parakeet-ultra-coreml $UR_REV Preprocessor.mlmodelc/metadata.json "$UR"
for m in Preprocessor Decoder JointDecisionv3; do
  for p in analytics/coremldata.bin coremldata.bin model.mil weights/weight.bin; do
    get FluidInference/parakeet-ultra-coreml $UR_REV "$m.mlmodelc/$p" "$UR"
  done
done
get FluidInference/parakeet-ultra-coreml $UR_REV parakeet_v3_vocab.json "$UR"
for p in analytics/coremldata.bin coremldata.bin model.mil weights/weight.bin; do
  get FluidInference/parakeet-ultra-coreml $UR_REV "Encoder.mlmodelc/$p" "$UR"
done
du -sh "$CM" "$UR"
